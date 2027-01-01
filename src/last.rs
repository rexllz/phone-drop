//! What arrived last, whichever window received it. An agent often asks for something that the phone is
//! sending to a page the user opened, so `receive` looks here too. The files lie beside the socket of
//! the open page, where only this user can read them.
use crate::{
    Res, files,
    open::{self, Item},
};
use std::{
    fs,
    io::{ErrorKind, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process,
    time::{Duration, SystemTime},
};

/// Something that arrived this recently, before an agent asked, is most likely what the user means.
const FRESH: Duration = Duration::from_secs(120);
/// With several agents waiting, the newest gets it. If that one is gone, another takes it after this time.
const PATIENCE: Duration = Duration::from_secs(3);

/// Remember one transfer. `waited_for` is for the open page: nobody has told an agent about it yet.
pub fn note(socket: &Path, items: &[Item], waited_for: bool) -> Res<()> {
    let bytes = open::pack(items);
    write(&last(socket), &bytes)?;
    if waited_for {
        write(&new(socket), &bytes)?;
    }
    Ok(())
}

/// The last transfer and its age, also when an agent already has it.
pub fn look(socket: &Path) -> Res<Option<(Duration, Vec<Item>)>> {
    let path = last(socket);
    let Some(age) = age(&path) else { return Ok(None) };
    let _ = fs::remove_file(new(socket));
    Ok(Some((age, open::unpack(&fs::read(path)?))))
}

/// An agent that waits for the phone.
pub struct Waiting {
    socket: PathBuf,
    id: String,
}

impl Waiting {
    pub fn start(socket: PathBuf) -> Res<Self> {
        let id = process::id().to_string();
        Self::named(socket, id)
    }

    fn named(socket: PathBuf, id: String) -> Res<Self> {
        write(&waiting(&socket), id.as_bytes())?;
        Ok(Self { socket, id })
    }

    fn newest(&self) -> bool {
        fs::read_to_string(waiting(&self.socket)).map_or(true, |id| id == self.id)
    }

    /// What arrived on an open page, once, and how long ago.
    pub fn take(&self) -> Option<(Duration, Vec<Item>)> {
        let path = new(&self.socket);
        let age = age(&path).filter(|age| *age < FRESH)?;
        if age < PATIENCE && !self.newest() {
            return None;
        }
        // Only one process can move it away.
        let mine = path.with_extension(format!("new-{}", self.id));
        fs::rename(&path, &mine).ok()?;
        let items = fs::read(&mine).map(|bytes| open::unpack(&bytes));
        let _ = fs::remove_file(&mine);
        Some((age, items.ok()?))
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if self.newest() {
            let _ = fs::remove_file(waiting(&self.socket));
        }
    }
}

fn last(socket: &Path) -> PathBuf {
    socket.with_extension("last")
}

fn new(socket: &Path) -> PathBuf {
    socket.with_extension("new")
}

fn waiting(socket: &Path) -> PathBuf {
    socket.with_extension("waiting")
}

fn age(path: &Path) -> Option<Duration> {
    let time = fs::metadata(path).and_then(|m| m.modified()).ok()?;
    // A clock that was set back must not hide it.
    Some(SystemTime::now().duration_since(time).unwrap_or_default())
}

/// Nobody reads a half-written file, because it gets its name when it is complete.
fn write(path: &Path, bytes: &[u8]) -> Res<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let part = path.with_extension(format!("part-{}", files::unique()));
    let result = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&part)
        .and_then(|mut file| file.write_all(bytes))
        .and_then(|()| fs::rename(&part, path));
    if result.as_ref().is_err_and(|e| e.kind() != ErrorKind::AlreadyExists) {
        let _ = fs::remove_file(&part);
    }
    Ok(result?)
}

/// For people: how long ago.
pub fn ago(age: Duration) -> String {
    let (count, unit) = match age.as_secs() {
        s @ 0..60 => (s, "second"),
        s @ 60..3600 => (s / 60, "minute"),
        s @ 3600..86400 => (s / 3600, "hour"),
        s => (s / 86400, "day"),
    };
    format!("{count} {unit}{} ago", if count == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("phone-drop-last-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn age_by(path: &Path, seconds: u64) {
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(seconds))
            .unwrap();
    }

    #[test]
    fn an_agent_gets_what_arrived_before_or_after_it_asked() {
        let dir = folder("order");
        let (socket, items) = (dir.join("x.sock"), [Item::Text("hi €\n".into())]);
        assert!(look(&socket).unwrap().is_none());
        note(&socket, &items, true).unwrap();
        assert_eq!(fs::metadata(last(&socket)).unwrap().permissions().mode() & 0o777, 0o600);
        let agent = Waiting::start(socket.clone()).unwrap();
        assert_eq!(agent.take().unwrap().1, items);
        // Once. It stays the last transfer.
        assert!(agent.take().is_none());
        assert_eq!(look(&socket).unwrap().unwrap().1, items);
        note(&socket, &items, true).unwrap();
        assert!(agent.take().is_some());
        // Whoever looked at it knows it, and an agent already has what came over its own code.
        note(&socket, &items, true).unwrap();
        look(&socket).unwrap();
        assert!(agent.take().is_none());
        note(&socket, &items, false).unwrap();
        assert!(agent.take().is_none());
        // Too old to be meant.
        note(&socket, &items, true).unwrap();
        age_by(&new(&socket), 121);
        assert!(agent.take().is_none());
        drop(agent);
        assert!(!waiting(&socket).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_newest_agent_gets_it_unless_it_is_gone() {
        let dir = folder("newest");
        let (socket, items) = (dir.join("x.sock"), [Item::File("/a b".into())]);
        let old = Waiting::named(socket.clone(), "1".into()).unwrap();
        let young = Waiting::named(socket.clone(), "2".into()).unwrap();
        note(&socket, &items, true).unwrap();
        assert!(old.take().is_none());
        assert_eq!(young.take().unwrap().1, items);
        note(&socket, &items, true).unwrap();
        age_by(&new(&socket), 4);
        assert_eq!(old.take().unwrap().1, items);
        // The older one leaves the newer one in place.
        drop(old);
        assert!(waiting(&socket).exists());
        drop(young);
        note(&socket, &items, true).unwrap();
        assert!(Waiting::named(socket, "3".into()).unwrap().take().is_some());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tells_the_time_in_words() {
        let text = |s| ago(Duration::from_secs(s));
        assert_eq!(
            [text(1), text(59), text(60), text(7200), text(200_000)],
            [
                "1 second ago",
                "59 seconds ago",
                "1 minute ago",
                "2 hours ago",
                "2 days ago"
            ]
        );
    }
}
