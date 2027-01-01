//! The page the phone opens, and the requests it makes. Everything is below the secret path.
use crate::{
    Event, Mode,
    files::{human, save},
    open::{Item, Offers},
};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Mutex, mpsc::Sender},
    time::Duration,
};
use tiny_http::{Header, Method, Request, Response};

/// A message, not a file: more than this is refused.
const TEXT_LIMIT: u64 = 1 << 20;
/// How long an open page's question for news may stay unanswered. Shorter than what phones and
/// networks allow a silent connection.
const NEWS: Duration = Duration::from_secs(25);
/// The page may only use itself and this server. `blob:` is for the thumbnails.
const POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src 'self' blob:; \
connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";
const STYLE: &str = include_str!("page.css");
const RECEIVE: &str = include_str!("receive.html");
const SEND: &str = include_str!("send.html");

pub struct Page {
    mode: Mode,
    token: String,
    events: Mutex<Sender<Event>>,
    downloaded: Mutex<HashSet<usize>>,
}

type Reply = (u16, String);

impl Page {
    pub fn new(mode: Mode, token: String, events: Sender<Event>) -> Self {
        Self {
            mode,
            token,
            events: Mutex::new(events),
            downloaded: Mutex::default(),
        }
    }

    fn tell(&self, event: Event) {
        let _ = self.events.lock().unwrap().send(event);
    }

    pub fn answer(&self, mut request: Request) {
        let url = request.url().to_owned();
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let Some(action) = path.strip_prefix('/').and_then(|p| p.strip_prefix(self.token.as_str())) else {
            return reply(request, (404, "Not found".into()));
        };
        let get = matches!(request.method(), Method::Get | Method::Head);
        match (&self.mode, get, action) {
            (_, true, "" | "/") => {
                self.tell(Event::Opened);
                let html = self.html();
                let _ = request.respond(
                    Response::from_string(html)
                        .with_header(header("Content-Type", "text/html; charset=utf-8"))
                        .with_header(header("Cache-Control", "no-store"))
                        .with_header(header("Referrer-Policy", "no-referrer"))
                        .with_header(header("Content-Security-Policy", POLICY)),
                );
            }
            (Mode::Open(_, offers), true, "/items") => items(request, offers, query),
            (Mode::Receive(dir) | Mode::Open(dir, _), false, "/file") => {
                let result = self.receive(dir, query, &mut request);
                self.finish(request, result, query);
            }
            (Mode::Receive(_) | Mode::Open(..), false, "/text") => {
                let result = self.text(&mut request);
                self.finish(request, result, query);
            }
            (Mode::Receive(_) | Mode::Send { .. }, false, "/done") => {
                reply(request, (200, "ok".into()));
                self.tell(Event::Done);
            }
            (_, true, _) => {
                let number = action.strip_prefix('/').and_then(|n| n.parse().ok());
                match number.and_then(|n: usize| Some((n, self.offered(n)?))) {
                    Some((n, path)) => self.send(request, n, &path, query == "view"),
                    None => reply(request, (404, "Not found".into())),
                }
            }
            _ => reply(request, (404, "Not found".into())),
        }
    }

    fn offered(&self, number: usize) -> Option<PathBuf> {
        match &self.mode {
            Mode::Receive(_) => None,
            Mode::Send { files, .. } => files.get(number).cloned(),
            Mode::Open(_, offers) => offers.file(number),
        }
    }

    /// The last upload carries `done`. A separate request could get lost after everything arrived.
    /// An open page stays.
    fn finish(&self, request: Request, result: Reply, query: &str) {
        let once = !matches!(self.mode, Mode::Open(..));
        let done = once && result.0 == 200 && query.split('&').any(|part| part == "done");
        reply(request, result);
        if done {
            self.tell(Event::Done);
        }
    }

    fn receive(&self, dir: &Path, query: &str, request: &mut Request) -> Reply {
        let name = query.split('&').find_map(|part| part.strip_prefix("name="));
        let name = decode(name.unwrap_or_default());
        let Some(size) = request.body_length() else {
            return (411, "The size is missing".into());
        };
        match save(dir, &name, request.as_reader(), size as u64, || {
            self.tell(Event::Active)
        }) {
            Ok(path) => {
                self.tell(Event::File(path, size as u64));
                (200, "ok".into())
            }
            Err(e) => (500, e.to_string()),
        }
    }

    fn text(&self, request: &mut Request) -> Reply {
        let mut bytes = Vec::new();
        if let Err(e) = request.as_reader().take(TEXT_LIMIT + 1).read_to_end(&mut bytes) {
            return (500, e.to_string());
        }
        if bytes.len() as u64 > TEXT_LIMIT {
            return (413, "The text is too long. Send it as a file.".into());
        }
        self.tell(Event::Text(String::from_utf8_lossy(&bytes).into_owned()));
        (200, "ok".into())
    }

    fn send(&self, request: Request, number: usize, path: &Path, view: bool) {
        let opened = File::open(path).and_then(|f| Ok((f.metadata()?.len(), f)));
        let (size, file) = match opened {
            Ok(opened) => opened,
            Err(e) => return reply(request, (500, e.to_string())),
        };
        let kind = image_type(path).filter(|_| view).unwrap_or("application/octet-stream");
        let place = if view { "inline" } else { "attachment" };
        let place = format!("{place}; filename*=UTF-8''{}", encode(&name(path)));
        let head = *request.method() == Method::Head;
        let mut left = size;
        // A file that grows meanwhile must not exceed the promised length.
        let body = Watched(file.take(size), |n| {
            left -= n;
            self.tell(Event::Active);
            if left == 0 && !view {
                self.sent(number, path);
            }
        });
        let headers = vec![
            header("Content-Type", kind),
            header("Content-Disposition", &place),
            header("X-Content-Type-Options", "nosniff"),
        ];
        // Without the threshold a large file would lose its length, and the phone its progress bar.
        let length = usize::try_from(size).ok();
        let _ =
            request.respond(Response::new(200.into(), headers, body, length, None).with_chunked_threshold(usize::MAX));
        if size == 0 && !head && !view {
            self.sent(number, path);
        }
    }

    fn sent(&self, number: usize, path: &Path) {
        let Mode::Send { files, .. } = &self.mode else {
            return self.tell(Event::Fetched(name(path)));
        };
        let mut downloaded = self.downloaded.lock().unwrap();
        downloaded.insert(number);
        if downloaded.len() == files.len() {
            self.tell(Event::AllSent);
        }
    }

    fn html(&self) -> String {
        let Mode::Send { files, text } = &self.mode else {
            let open = matches!(self.mode, Mode::Open(..));
            return RECEIVE
                .replace("{style}", STYLE)
                .replace("{open}", if open { "true" } else { "false" });
        };
        let mut items = String::new();
        if let Some(text) = text {
            items += &format!(
                "<section><textarea id=text readonly rows=6>\n{}</textarea><button id=copy>Copy text</button></section>",
                escape(text)
            );
        }
        for (i, path) in files.iter().enumerate() {
            let size = path.metadata().map(|m| human(m.len())).unwrap_or_default();
            let link = format!("/{}/{i}", self.token);
            items += "<section>";
            if image_type(path).is_some() {
                items += &format!(
                    "<img src=\"{link}?view\" alt=\"\"><p class=hint>To save it to your photos, press and hold the image.</p>"
                );
            }
            items += &format!(
                "<a class=button href=\"{link}\" download>Download <b>{}</b> <small>{size}</small></a></section>",
                escape(&name(path))
            );
        }
        SEND.replace("{style}", STYLE).replace("{items}", &items)
    }
}

/// Answer with what the phone does not have yet, as soon as there is something.
fn items(request: Request, offers: &Offers, query: &str) {
    let start = query.split('&').find_map(|part| part.strip_prefix("after="));
    let wait = query.split('&').any(|part| part == "wait");
    let start = start.and_then(|n| n.parse().ok()).unwrap_or(0);
    let news = offers.after(start, if wait { NEWS } else { Duration::ZERO });
    let list: Vec<String> = news.iter().map(|(n, item)| describe(*n, item)).collect();
    let _ = request.respond(
        Response::from_string(format!("[{}]", list.join(",")))
            .with_header(header("Content-Type", "application/json"))
            .with_header(header("Cache-Control", "no-store")),
    );
}

fn describe(number: usize, item: &Item) -> String {
    match item {
        Item::Text(text) => format!("{{\"text\":{}}}", json(text)),
        Item::File(path) => format!(
            "{{\"number\":{number},\"name\":{},\"size\":{},\"image\":{}}}",
            json(&name(path)),
            json(&path.metadata().map(|m| human(m.len())).unwrap_or_default()),
            image_type(path).is_some()
        ),
    }
}

/// Reports how much was read.
struct Watched<R, F>(R, F);

impl<R: Read, F: FnMut(u64)> Read for Watched<R, F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let n = self.0.read(buffer)?;
        if n > 0 {
            (self.1)(n as u64);
        }
        Ok(n)
    }
}

fn reply(request: Request, (status, text): Reply) {
    let _ = request.respond(Response::from_string(text).with_status_code(status));
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("headers are plain ASCII")
}

fn name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Images phones can show, so that they can go to the photo library instead of the file list.
fn image_type(path: &Path) -> Option<&'static str> {
    Some(match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "avif" => "image/avif",
        _ => return None,
    })
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn json(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\0'..='\x1f' => out += &format!("\\u{:04x}", u32::from(c)),
            _ => out.push(c),
        }
    }
    out + "\""
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn decode(text: &str) -> String {
    let (bytes, mut out, mut i) = (text.as_bytes(), Vec::new(), 0);
    while i < bytes.len() {
        let hex = |k: usize| bytes.get(i + k).and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(1), hex(2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (byte, ..) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_survive_the_web() {
        for name in ["Café €1.jpg", "100%.txt", "a+b&c=d?.txt", "%4"] {
            assert_eq!(decode(&encode(name)), name);
        }
        assert_eq!(decode("%zz%"), "%zz%");
    }

    #[test]
    fn items_are_valid_json() {
        assert_eq!(
            describe(0, &Item::Text("a\"\\\n€".into())),
            r#"{"text":"a\"\\\u000a€"}"#
        );
        assert_eq!(
            describe(3, &Item::File("/no/x.PNG".into())),
            r#"{"number":3,"name":"x.PNG","size":"","image":true}"#
        );
    }

    #[test]
    fn text_cannot_leave_its_box() {
        assert_eq!(
            escape("</textarea><b a=\"&\">"),
            "&lt;/textarea&gt;&lt;b a=&quot;&amp;&quot;&gt;"
        );
    }
}
