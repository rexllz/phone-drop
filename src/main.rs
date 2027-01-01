//! Move files and text between this computer and a phone on the same network. Prints a QR code,
//! serves one web page behind it, and exits when the transfer is finished, so an AI agent can run it
//! in the background and continue when it ends. `open` keeps the page for both directions instead.
//! The phone needs no app.
mod cards;
mod files;
mod net;
mod open;
mod setup;
mod web;

use files::Place;
use open::{Item, Offers};
use std::{
    env,
    error::Error,
    io::{IsTerminal, Write},
    path::PathBuf,
    process::exit,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

type Res<T> = Result<T, Box<dyn Error>>;

const HELP: &str = "\
Move files and text between this computer and a phone on the same network.

  phone-drop [receive] [--dir DIR | --temp | --keep] [--minutes N]    get files and text from the phone
  phone-drop send [--text TEXT] [--minutes N] [FILE...]    give them to the phone
  phone-drop open [--dir DIR | --temp | --keep] [--minutes N]    keep one page open for both directions
  phone-drop mode [temporary | keep]    show or choose where received files go
  phone-drop discard FOLDER    delete the files of one temporary transfer
  phone-drop setup    add the skill for the AI agents on this computer

Mode keep saves received files in Downloads. Mode temporary puts them in a private folder that
the system also clears by itself later. --keep, --temp and --dir choose for one transfer. The command
ends when the transfer is finished, or after 10 minutes without activity. An open page stays until
then or until you stop it, and send uses it instead of showing a new code.
Exit code: 0 finished, 1 error, 2 nothing was transferred in time.";

/// After the last download, how long the phone can still ask for a file again.
const AFTER_DOWNLOAD: Duration = Duration::from_secs(30);

pub enum Mode {
    Receive(PathBuf),
    Send {
        files: Vec<PathBuf>,
        text: Option<String>,
    },
    /// Receives into the folder, and offers what `send` hands over.
    Open(PathBuf, Arc<Offers>),
}

/// What the web page reports to the main thread.
pub enum Event {
    Opened,
    Active,
    File(PathBuf, u64),
    Text(String),
    /// Every offered file was downloaded once.
    AllSent,
    /// On an open page: `send` handed this over, and the phone downloaded that file.
    Offered(Item),
    Fetched(String),
    Done,
}

struct Args {
    mode: Mode,
    temporary: bool,
    idle: Duration,
}

fn main() {
    match run() {
        Ok(true) => {}
        Ok(false) => exit(2),
        Err(e) => {
            eprintln!("phone-drop: {e}");
            exit(1);
        }
    }
}

fn run() -> Res<bool> {
    let words: Vec<String> = env::args().skip(1).collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--version"] => println!("phone-drop {}", env!("CARGO_PKG_VERSION")),
        ["setup"] => setup::setup()?,
        ["mode"] => println!("{}", files::mode().map_or("not chosen", Place::name)),
        ["mode", name] => {
            files::choose(Place::named(name).ok_or("the mode is temporary or keep")?)?;
            println!("{name}");
        }
        ["discard", folder] => {
            files::discard(folder.as_ref())?;
            println!("Deleted {folder}");
        }
        _ => {
            let Some(args) = parse(words.into_iter())? else {
                println!("{HELP}");
                return Ok(true);
            };
            return transfer(args);
        }
    }
    Ok(true)
}

fn transfer(args: Args) -> Res<bool> {
    if let Mode::Send { files, text } = &args.mode
        && let Some(shown) = hand_over(files, text.as_deref())?
    {
        println!("{}", if shown { SHOWN } else { WAITING });
        return Ok(true);
    }
    let place = match &args.mode {
        Mode::Receive(dir) | Mode::Open(dir, _) if args.temporary => Some(dir.clone()),
        _ => None,
    };
    let result = serve(args);
    // Only an empty folder can be removed like this, so received files are safe.
    if let Some(dir) = place.filter(|dir| std::fs::remove_dir(dir).is_err()) {
        println!(
            "These files are temporary. After use: phone-drop discard {}",
            dir.display()
        );
    }
    result
}

/// Give everything to a page that is already open. The page shows the newest item first.
fn hand_over(files: &[PathBuf], text: Option<&str>) -> Res<Option<bool>> {
    let mut items = Vec::new();
    for path in files.iter().rev() {
        items.push(Item::File(std::path::absolute(path)?));
    }
    items.extend(text.map(|t| Item::Text(t.to_owned())));
    open::hand_over(&open::socket()?, &items)
}

fn serve(args: Args) -> Res<bool> {
    let (server, address) = net::listen()?;
    let token = net::token()?;
    let sending = matches!(args.mode, Mode::Send { .. });
    let (events, inbox) = mpsc::channel();
    let offers = match &args.mode {
        Mode::Open(_, offers) => Some(offers.clone()),
        _ => None,
    };
    if let Some(offers) = &offers {
        let events = events.clone();
        open::listen(&open::socket()?, offers.clone(), move |event| {
            let _ = events.send(event);
        })?;
    }
    // Capital letters use the compact QR alphabet, which keeps the code small enough for a chat.
    show(&format!("HTTP://{address}/{token}"), args.idle, offers.is_some())?;

    let page = Arc::new(web::Page::new(args.mode, token, events));
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            let page = page.clone();
            std::thread::spawn(move || page.answer(request));
        }
    });

    let (mut opened, mut moved) = (false, false);
    let mut deadline = Instant::now() + args.idle;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(event) = inbox.recv_timeout(left) else { break };
        deadline = Instant::now() + args.idle;
        match event {
            Event::Opened => opened = true,
            Event::Active => {}
            Event::File(path, size) => {
                moved = true;
                println!("Received file: {} ({})", path.display(), files::human(size));
            }
            Event::Text(text) => {
                moved = true;
                println!("Received text:\n{}\n(end of text)", files::printable(&text));
            }
            Event::Offered(Item::File(path)) => {
                println!("For the phone: {}", files::printable(&path.to_string_lossy()))
            }
            Event::Offered(Item::Text(text)) => println!("For the phone:\n{}\n(end of text)", files::printable(&text)),
            Event::Fetched(name) => {
                moved = true;
                println!("Downloaded on the phone: {}", files::printable(&name));
            }
            Event::AllSent => {
                moved = true;
                deadline = Instant::now() + args.idle.min(AFTER_DOWNLOAD);
            }
            Event::Done => {
                moved |= sending;
                break;
            }
        }
        std::io::stdout().flush()?;
    }
    println!(
        "{}",
        match (moved, opened, sending) {
            (true, _, true) => "Sent to the phone.",
            (true, _, false) => "Finished.",
            (false, true, _) => "The phone opened the page, but nothing was transferred.",
            (false, false, _) => net::UNREACHED,
        }
    );
    Ok(moved)
}

const SHOWN: &str = "The phone shows it now, on the page that was already open.";
const WAITING: &str = "Handed to the page that is already open. The phone shows it as soon as that page is in front. If the \
phone has not opened it yet, scan the code in its window.";

fn parse(args: impl Iterator<Item = String>) -> Res<Option<Args>> {
    let mut args = args.peekable();
    let command = args.next_if(|a| ["send", "receive", "open"].contains(&a.as_str()));
    let (sending, open) = (command.as_deref() == Some("send"), command.as_deref() == Some("open"));
    let (mut dir, mut place, mut text, mut paths, mut minutes) = (None, None, None, Vec::new(), 10u64);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--minutes" => {
                minutes = value()?
                    .parse()
                    .ok()
                    .filter(|m| (1..=1440).contains(m))
                    .ok_or("--minutes takes 1 to 1440")?
            }
            "--dir" if !sending => dir = Some(PathBuf::from(value()?)),
            "--temp" if !sending => place = Some(Place::Temporary),
            "--keep" if !sending => place = Some(Place::Downloads),
            "--text" if sending => text = Some(value()?),
            "--" if sending => paths.extend(args.by_ref().map(PathBuf::from)),
            _ if sending && !arg.starts_with('-') => paths.push(PathBuf::from(arg)),
            _ => return Err(format!("unknown argument {arg}; see phone-drop --help").into()),
        }
    }
    if dir.is_some() && place.is_some() {
        return Err("--dir cannot be combined with --temp or --keep".into());
    }
    let temporary = !sending && dir.is_none() && place.or_else(files::mode) == Some(Place::Temporary);
    let mode = if sending {
        if paths.is_empty() && text.is_none() {
            return Err("nothing to send: name a file or use --text".into());
        }
        for path in &paths {
            if !std::fs::metadata(path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .is_file()
            {
                return Err(format!("{} is not a file; pack a folder into an archive first", path.display()).into());
            }
            std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Mode::Send { files: paths, text }
    } else {
        let dir = if temporary {
            files::temporary()?
        } else {
            let dir = dir.map_or_else(files::downloads, Ok)?;
            std::fs::create_dir_all(&dir)?;
            dir.canonicalize()?
        };
        if open {
            Mode::Open(dir, Arc::default())
        } else {
            Mode::Receive(dir)
        }
    };
    Ok(Some(Args {
        mode,
        temporary,
        idle: Duration::from_secs(minutes * 60),
    }))
}

fn show(url: &str, idle: Duration, open: bool) -> Res<()> {
    let mut out = std::io::stdout().lock();
    // A terminal gets black and white from the 256-color table, because themes change the 16 basic colors.
    // Elsewhere the blocks are the light parts, for dark themes.
    let color = out.is_terminal();
    for line in net::qr(url)?.lines() {
        if color {
            writeln!(out, "\x1b[38;5;231;48;5;16m{line}\x1b[0m")?;
        } else {
            writeln!(out, "{line}")?;
        }
    }
    writeln!(out, "{url}")?;
    writeln!(
        out,
        "Scan with a phone on the same network. {} {} minutes.\n",
        if open {
            "The page works in both directions\nuntil you close this, or until nothing happens for"
        } else {
            "Waiting up to"
        },
        idle.as_secs() / 60
    )?;
    Ok(out.flush()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Res<Option<Args>> {
        parse(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn receives_by_default() {
        let dir = env::temp_dir();
        let dir = dir.to_str().unwrap();
        for list in [&["--dir", dir][..], &["receive", "--dir", dir]] {
            assert!(matches!(args(list).unwrap().unwrap().mode, Mode::Receive(_)));
        }
    }

    #[test]
    fn opens_a_page_for_both_directions() {
        let dir = env::temp_dir();
        let parsed = args(&["open", "--dir", dir.to_str().unwrap()]).unwrap().unwrap();
        assert!(matches!(parsed.mode, Mode::Open(..)) && !parsed.temporary);
    }

    #[test]
    fn sends_files_and_text() {
        let parsed = args(&["send", "Cargo.toml", "--text", "hi", "--minutes", "3"])
            .unwrap()
            .unwrap();
        assert_eq!(parsed.idle.as_secs(), 180);
        let Mode::Send { files, text } = parsed.mode else {
            panic!("not sending")
        };
        assert_eq!((files.len(), text.as_deref()), (1, Some("hi")));
    }

    #[test]
    fn refuses_what_it_cannot_do() {
        for list in [
            &["send"][..],
            &["send", "/"],
            &["send", "no such file"],
            &["--minutes", "0"],
            &["--dir"],
            &["--dir", "x", "--temp"],
            &["--text", "x"],
            &["open", "--text", "x"],
            &["open", "Cargo.toml"],
        ] {
            assert!(args(list).is_err(), "{list:?}");
        }
    }
}
