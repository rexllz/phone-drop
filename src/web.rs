//! The page the phone opens, and the requests it makes. Everything is below the secret path.
use crate::{
    Event, Mode,
    files::{human, save},
};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read},
    path::Path,
    sync::{Mutex, mpsc::Sender},
};
use tiny_http::{Header, Method, Request, Response};

/// A message, not a file: more than this is refused.
const TEXT_LIMIT: u64 = 1 << 20;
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
            (Mode::Receive(dir), false, "/file") => {
                let result = self.receive(dir, query, &mut request);
                self.finish(request, result, query);
            }
            (Mode::Receive(_), false, "/text") => {
                let result = self.text(&mut request);
                self.finish(request, result, query);
            }
            (_, false, "/done") => {
                reply(request, (200, "ok".into()));
                self.tell(Event::Done);
            }
            (Mode::Send { files, .. }, true, _) => {
                let index = action.strip_prefix('/').and_then(|i| i.parse().ok());
                match index.and_then(|i: usize| Some((i, files.get(i)?))) {
                    Some((i, path)) => self.send(request, i, path, query == "view", files.len()),
                    None => reply(request, (404, "Not found".into())),
                }
            }
            _ => reply(request, (404, "Not found".into())),
        }
    }

    /// The last upload carries `done`. A separate request could get lost after everything arrived.
    fn finish(&self, request: Request, result: Reply, query: &str) {
        let done = result.0 == 200 && query.split('&').any(|part| part == "done");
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

    fn send(&self, request: Request, index: usize, path: &Path, view: bool, count: usize) {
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
                self.sent(index, count);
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
            self.sent(index, count);
        }
    }

    fn sent(&self, index: usize, count: usize) {
        let mut downloaded = self.downloaded.lock().unwrap();
        downloaded.insert(index);
        if downloaded.len() == count {
            self.tell(Event::AllSent);
        }
    }

    fn html(&self) -> String {
        let Mode::Send { files, text } = &self.mode else {
            return RECEIVE.replace("{style}", STYLE);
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
    fn text_cannot_leave_its_box() {
        assert_eq!(
            escape("</textarea><b a=\"&\">"),
            "&lt;/textarea&gt;&lt;b a=&quot;&amp;&quot;&gt;"
        );
    }
}
