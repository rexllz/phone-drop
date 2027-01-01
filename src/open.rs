//! A page that stays open: what the computer offers on it, and how `phone-drop send` reaches it.
use crate::{Event, Res, files};
use std::{
    env, fs,
    io::{Read, Write},
    net::Shutdown,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::Duration,
};

/// How long `send` waits for the phone to show something. A page in the background does not answer.
const SHOWN: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    File(PathBuf),
    Text(String),
}

/// Everything offered so far. The phone names how many it has, and gets the rest.
#[derive(Default)]
pub struct Offers {
    list: Mutex<List>,
    changed: Condvar,
}

#[derive(Default)]
struct List {
    items: Vec<Item>,
    seen: usize,
}

impl Offers {
    fn add(&self, new: Vec<Item>) -> usize {
        let mut list = self.list.lock().unwrap();
        list.items.extend(new);
        self.changed.notify_all();
        list.items.len()
    }

    /// Whether the phone has the first `count` items, waiting for it up to `limit`.
    fn seen(&self, count: usize, limit: Duration) -> bool {
        let list = self.list.lock().unwrap();
        let wait = self.changed.wait_timeout_while(list, limit, |l| l.seen < count);
        !wait.unwrap().1.timed_out()
    }

    /// The items after the first `start`, each with its number. Waits up to `limit` for a new one.
    /// Asking is also the receipt for the ones before: a reply alone may never have reached the phone.
    pub fn after(&self, start: usize, limit: Duration) -> Vec<(usize, Item)> {
        let mut list = self.list.lock().unwrap();
        let start = start.min(list.items.len());
        list.seen = list.seen.max(start);
        self.changed.notify_all();
        let (list, _) = self
            .changed
            .wait_timeout_while(list, limit, |l| l.items.len() <= start)
            .unwrap();
        list.items.iter().cloned().enumerate().skip(start).collect()
    }

    pub fn file(&self, number: usize) -> Option<PathBuf> {
        match self.list.lock().unwrap().items.get(number)? {
            Item::File(path) => Some(path.clone()),
            Item::Text(_) => None,
        }
    }
}

/// Where `send` finds the open page. Only this user can reach it.
pub fn socket() -> Res<PathBuf> {
    Ok(match env::var("XDG_RUNTIME_DIR") {
        Ok(dir) if !dir.is_empty() => Path::new(&dir).join("phone-drop.sock"),
        _ => files::config()?.join("phone-drop/open.sock"),
    })
}

/// Take what `send` hands over. The newest page gets it. A closed page leaves its socket behind, which
/// refuses connections until the next page replaces it.
pub fn listen(socket: &Path, offers: Arc<Offers>, tell: impl Fn(Event) + Clone + Send + 'static) -> Res<()> {
    if let Some(dir) = socket.parent() {
        fs::create_dir_all(dir)?;
    }
    let _ = fs::remove_file(socket);
    let listener = UnixListener::bind(socket).map_err(|e| format!("{}: {e}", socket.display()))?;
    fs::set_permissions(socket, fs::Permissions::from_mode(0o600))?;
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (offers, tell) = (offers.clone(), tell.clone());
            thread::spawn(move || take(stream, &offers, tell));
        }
    });
    Ok(())
}

fn take(mut stream: UnixStream, offers: &Offers, tell: impl Fn(Event)) -> std::io::Result<()> {
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes)?;
    let items = unpack(&bytes);
    if items.is_empty() {
        return Ok(());
    }
    for item in &items {
        tell(Event::Offered(item.clone()));
    }
    let shown = offers.seen(offers.add(items), SHOWN);
    stream.write_all(if shown { b"shown" } else { b"waiting" })
}

/// Give the items to an open page. `None` when there is none, otherwise whether the phone shows them.
pub fn hand_over(socket: &Path, items: &[Item]) -> Res<Option<bool>> {
    let Ok(mut stream) = UnixStream::connect(socket) else {
        return Ok(None);
    };
    stream.set_read_timeout(Some(SHOWN * 3))?;
    stream.write_all(&pack(items))?;
    stream.shutdown(Shutdown::Write)?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    match answer.as_str() {
        "shown" => Ok(Some(true)),
        "waiting" => Ok(Some(false)),
        _ => Err("the open page did not answer; close its window and try again".into()),
    }
}

/// A letter for the kind, the content and a zero byte, which neither a path nor an argument can contain.
pub fn pack(items: &[Item]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for item in items {
        let (kind, content) = match item {
            Item::File(path) => (b'F', path.as_os_str().as_bytes()),
            Item::Text(text) => (b'T', text.as_bytes()),
        };
        bytes.push(kind);
        bytes.extend(content);
        bytes.push(0);
    }
    bytes
}

pub fn unpack(bytes: &[u8]) -> Vec<Item> {
    bytes
        .split(|b| *b == 0)
        .filter_map(|part| match part.split_first()? {
            (b'F', path) => Some(Item::File(std::ffi::OsString::from_vec(path.to_vec()).into())),
            (b'T', text) => Some(Item::Text(String::from_utf8_lossy(text).into_owned())),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn items() -> Vec<Item> {
        vec![Item::File("/tmp/a b\n.txt".into()), Item::Text("hi €\n".into())]
    }

    #[test]
    fn items_survive_the_way_to_the_page() {
        assert_eq!(unpack(&pack(&items())), items());
        assert!(unpack(b"").is_empty() && unpack(b"X?\0").is_empty());
    }

    #[test]
    fn hands_over_to_the_newest_open_page() {
        let socket = env::temp_dir().join(format!("phone-drop-test-{}.sock", std::process::id()));
        assert_eq!(hand_over(&socket, &items()).unwrap(), None);
        let (sender, events) = mpsc::channel();
        let open = || {
            let (offers, sender) = (Arc::new(Offers::default()), sender.clone());
            listen(&socket, offers.clone(), move |e| sender.send(e).unwrap()).unwrap();
            offers
        };
        let (old, new) = (open(), open());
        assert_eq!(fs::metadata(&socket).unwrap().permissions().mode() & 0o777, 0o600);
        // No phone is looking.
        assert_eq!(hand_over(&socket, &items()).unwrap(), Some(false));
        assert!(matches!(events.recv().unwrap(), Event::Offered(Item::File(_))));
        assert!(old.after(0, Duration::ZERO).is_empty());
        let got = new.after(0, Duration::ZERO);
        assert_eq!(got.len(), 2);
        assert!(new.file(0).is_some() && new.file(1).is_none() && new.file(2).is_none());
        // A phone that waits for more gets it, and its next question is the receipt.
        let phone = thread::spawn(move || {
            let got = new.after(2, Duration::from_secs(5));
            new.after(2 + got.len(), Duration::ZERO);
            got
        });
        assert_eq!(hand_over(&socket, &items()[1..]).unwrap(), Some(true));
        assert_eq!(phone.join().unwrap(), [(2, items()[1].clone())]);
        fs::remove_file(&socket).unwrap();
    }
}
