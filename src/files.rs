//! Names and storage of files.
use crate::{Res, net::token};
use std::{
    env, fs,
    io::{self, Read, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

/// How `discard` recognizes the folders made by `temporary`.
const TEMPORARY: &str = "phone-drop-";

/// Where received files go. The user chooses once, for every agent on this computer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Temporary,
    Downloads,
}

impl Place {
    pub fn name(self) -> &'static str {
        match self {
            Self::Temporary => "temporary",
            Self::Downloads => "keep",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Temporary, Self::Downloads]
            .into_iter()
            .find(|p| p.name() == name)
    }
}

pub fn config() -> Res<PathBuf> {
    Ok(match env::var("XDG_CONFIG_HOME") {
        Ok(dir) if !dir.is_empty() => dir.into(),
        _ => Path::new(&env::var("HOME")?).join(".config"),
    })
}

pub fn mode() -> Option<Place> {
    Place::named(fs::read_to_string(config().ok()?.join("phone-drop/mode")).ok()?.trim())
}

pub fn choose(place: Place) -> Res<()> {
    let dir = config()?.join("phone-drop");
    fs::create_dir_all(&dir)?;
    Ok(fs::write(dir.join("mode"), format!("{}\n", place.name()))?)
}

/// A new folder that only this user can open.
pub fn temporary() -> Res<PathBuf> {
    let path = env::temp_dir().canonicalize()?.join(format!("{TEMPORARY}{}", token()?));
    fs::DirBuilder::new().mode(0o700).create(&path)?;
    Ok(path)
}

/// A different text for every call on this computer.
pub fn unique() -> String {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    format!("{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed))
}

/// Delete the files of one temporary transfer. Refuses other folders, and never goes into subfolders,
/// because a transfer does not make any.
pub fn discard(folder: &Path) -> Res<()> {
    let ours = folder.parent() == Some(&env::temp_dir().canonicalize()?)
        && folder
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with(TEMPORARY))
        && fs::symlink_metadata(folder)?.is_dir();
    if !ours {
        return Err(format!("{} is not a temporary folder of phone-drop", folder.display()).into());
    }
    let files = fs::read_dir(folder)?.collect::<io::Result<Vec<_>>>()?;
    for file in &files {
        if !file.file_type()?.is_file() {
            return Err(format!(
                "{} was not received from the phone; nothing was deleted",
                file.path().display()
            )
            .into());
        }
    }
    for file in &files {
        fs::remove_file(file.path())?;
    }
    Ok(fs::remove_dir(folder)?)
}

/// The user's Downloads folder, also when it was moved or renamed.
pub fn downloads() -> Res<PathBuf> {
    let home = env::var("HOME")?;
    let dirs = fs::read_to_string(config()?.join("user-dirs.dirs")).unwrap_or_default();
    let set = dirs
        .lines()
        .find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))
        .map(|v| v.trim_matches('"').replace("$HOME", &home));
    Ok(set.unwrap_or(format!("{home}/Downloads")).into())
}

/// A name from the phone, reduced to a plain, visible file name.
pub fn safe_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name.chars().filter(|c| !hidden(*c)).collect();
    let name = name.trim().trim_start_matches('.');
    let (stem, ext) = split(name);
    // File systems allow 255 bytes. Leave room for a number and for the unfinished file's suffix.
    let ext = if ext.len() > 20 { "" } else { ext };
    let mut end = stem.len().min(200);
    while !stem.is_char_boundary(end) {
        end -= 1;
    }
    let name = format!("{}{ext}", &stem[..end]);
    if name.is_empty() { "file".into() } else { name }
}

/// Control characters, and the ones that reorder text to disguise a name.
fn hidden(c: char) -> bool {
    c.is_control() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn split(name: &str) -> (&str, &str) {
    name.rfind('.')
        .filter(|&i| i > 0)
        .map_or((name, ""), |i| name.split_at(i))
}

/// Text for the terminal, without escape sequences.
pub fn printable(text: &str) -> String {
    text.replace("\r\n", "\n")
        .chars()
        .filter(|c| matches!(c, '\n' | '\t') || !hidden(*c))
        .collect()
}

/// Save exactly `size` bytes. The file gets its real name only when it is complete, and never
/// replaces another one.
pub fn save(dir: &Path, name: &str, from: &mut dyn Read, size: u64, mut active: impl FnMut()) -> io::Result<PathBuf> {
    let name = safe_name(name);
    let (part, mut file) = create(dir, |n| format!(".{name}.{n}.part"))?;
    let result = (|| {
        let mut buffer = vec![0; 1 << 20];
        let mut left = size;
        while left > 0 {
            let want = buffer.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            let n = from.read(&mut buffer[..want])?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the upload stopped early"));
            }
            file.write_all(&buffer[..n])?;
            left -= n as u64;
            active();
        }
        file.sync_all()?;
        let (stem, ext) = split(&name);
        let (path, _) = create(dir, |n| {
            if n == 0 {
                name.clone()
            } else {
                format!("{stem} ({n}){ext}")
            }
        })?;
        // `path` is our own empty file, so this replaces nothing else.
        fs::rename(&part, &path)?;
        Ok(path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn create(dir: &Path, name: impl Fn(u32) -> String) -> io::Result<(PathBuf, fs::File)> {
    for n in 0..10_000 {
        let path = dir.join(name(n));
        match fs::File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

pub fn human(size: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let (mut value, mut unit) = (size as f64, 0);
    while value >= 1000.0 && unit < units.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{size} B")
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_inside_the_folder() {
        assert_eq!(safe_name("../../.bashrc"), "bashrc");
        assert_eq!(safe_name("C:\\x\\Café €1.jpg"), "Café €1.jpg");
        assert_eq!(safe_name("a\u{1b}[31m\n\u{202e}b.txt"), "a[31mb.txt");
        for empty in ["", "..", "/", " . "] {
            assert_eq!(safe_name(empty), "file");
        }
        let long = safe_name(&format!("{}.jpeg", "€".repeat(300)));
        assert!(long.len() < 230 && long.ends_with("€.jpeg"));
    }

    #[test]
    fn keeps_existing_files_and_removes_partial_ones() {
        let dir = env::temp_dir().join(format!("phone-drop-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let put = |data: &[u8], size| save(&dir, "a.tar", &mut &data[..], size, || ());
        assert_eq!(put(b"one", 3).unwrap(), dir.join("a.tar"));
        assert_eq!(put(b"two", 3).unwrap(), dir.join("a (1).tar"));
        assert!(put(b"cut", 9).is_err());
        assert_eq!(put(b"", 0).unwrap(), dir.join("a (2).tar"));
        assert_eq!(fs::read(dir.join("a.tar")).unwrap(), b"one");
        assert_eq!(fs::read(dir.join("a (1).tar")).unwrap(), b"two");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn discards_only_received_files() {
        use std::os::unix::fs::PermissionsExt;
        let folder = temporary().unwrap();
        assert_eq!(fs::metadata(&folder).unwrap().permissions().mode() & 0o777, 0o700);
        let (file, inner) = (folder.join("a"), folder.join("phone-drop-inner"));
        fs::write(&file, "a").unwrap();
        fs::create_dir(&inner).unwrap();
        // Not a folder, not directly in the temporary directory, and not only received files.
        for wrong in [&file, &inner, &folder] {
            assert!(discard(wrong).is_err() && file.exists() && inner.exists(), "{wrong:?}");
        }
        fs::remove_dir(&inner).unwrap();
        discard(&folder).unwrap();
        assert!(!folder.exists());
    }

    #[test]
    fn text_cannot_control_the_terminal() {
        assert_eq!(printable("é\r\n\tb\u{1b}]0;x\u{7}"), "é\n\tb]0;x");
    }
}
