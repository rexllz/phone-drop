<h1 align="center"><img src="docs/banner.svg" alt="phone-drop. Scan a QR code to move files between your phone and computer." width="100%"></h1>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-0b76b8" alt="License: MIT"></a>
  <a href="https://github.com/rexllz/phone-drop/releases/latest"><img src="https://img.shields.io/github/v/release/rexllz/phone-drop?label=release&amp;color=2f8f5b" alt="Latest release"></a>
  <a href="#install"><img src="https://img.shields.io/badge/platform-Linux%20%C2%B7%20macOS-3d6f86" alt="Platform: Linux and macOS"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/language-Rust-c2562d" alt="Written in Rust"></a>
  <a href="https://github.com/rexllz/phone-drop/actions/workflows/checks.yml"><img src="https://img.shields.io/github/actions/workflow/status/rexllz/phone-drop/checks.yml?branch=main&amp;label=checks" alt="Automated checks"></a>
</p>

<p align="center">
  <a href="#install">Install</a> ·
  <a href="#use-it-without-an-agent">Terminal</a> ·
  <a href="#keep-one-page-open">Both directions</a> ·
  <a href="#open-it-with-one-key">Shortcut</a> ·
  <a href="#use-it-with-an-agent">Agent setup</a> ·
  <a href="SECURITY.md">Security</a>
</p>

## What is phone-drop?

Scan a QR code to send files, photos or text between a computer and a phone
on the same local network. The phone only needs a browser. You can start a
transfer from a terminal or an agent.

<p align="center">
  <img src="docs/upload-page.png" width="300" align="top" alt="Upload page on the phone with reorderable photo thumbnails, a file, a text field and a Send button">
  <img src="docs/open-page.png" width="300" align="top" alt="Open page on the phone with a text to copy, a picture and a PDF from the computer, and below them the form for sending to the computer">
</p>

- **Nothing to install on the phone.** Scan the code and the browser opens the
  page. There is no account, and files go directly from one device to the other.
- **One page for both directions.** Scan once and [keep the page
  open](#keep-one-page-open). What you send from the computer appears on the
  phone at once, without another code.
- **Your agent can use it.** [Say "I want to upload a file"](#use-it-with-an-agent),
  scan, and the agent continues with what arrives. It also gets what you send to
  a [page that is already open](#keep-one-page-open), and several agent sessions
  can share that page.
- **One key away.** [A keyboard shortcut](#open-it-with-one-key) shows the code
  at once.
- **Photos arrive in your order.** Drag the thumbnails before you send them.

It also keeps existing files when names repeat, sends only what is missing after
a lost connection, can put files in a [temporary folder](#use-it-with-an-agent)
instead of Downloads, and stops by itself after 10 minutes without activity.

## Install

Works on Linux and macOS.

With a recent stable Rust toolchain, install the command for your user.

```sh
cargo install --locked --git https://github.com/rexllz/phone-drop
phone-drop --help
```

The help screen lists the send and receive commands without starting a
transfer. To add the optional agent integration, run `phone-drop setup`
and start a new session.

### Prebuilt installer

The [installer](install.sh) adds both the command and the skill. It installs
to `~/.local/bin` and falls back to a Rust build when a binary is unavailable.
Download it in an empty directory, review it and run it as your own user.

```sh
curl -fsSLO https://raw.githubusercontent.com/rexllz/phone-drop/main/install.sh
less install.sh
sh install.sh
```

## Use it without an agent

**Use a trusted network.** Transfers use unencrypted HTTP. Keep the QR code
and address private. Anyone who can reach the link can use it until the
transfer ends.

```sh
phone-drop receive --dir ./incoming
```

Scan the code, choose a file on your phone and tap **Send**. The command
prints the new file path under `./incoming` and exits. To send in the other
direction, run `phone-drop send photo.jpg --text "Hi"` with a file you own.
Press **Ctrl+C** to stop waiting.

### Keep one page open

To send back and forth, scan once and keep the page open:

```sh
phone-drop open --keep
```

The phone can now send as often as you like, and files go to your Downloads
folder. In the other direction, run `phone-drop send` in any other terminal
or agent session. It finds the open page and puts the files or text there at
once, without a new code:

```sh
phone-drop send photo.jpg --text "Hi"
```

It prints `The phone shows it now` when they are on the page. If the phone was
locked, they appear when you return to the page. Several senders do
not replace each other: the newest item is on top. With more than one page
open, the newest page gets them. Leave offered files in place until the phone
has downloaded them. The page ends with **Ctrl+C**, or after 10 minutes without
activity.

What you send from the phone also reaches an agent that waits with
`phone-drop receive`, or that starts it within two minutes. To see it again
later, even after you closed the page:

```sh
phone-drop last
```

It prints how long ago that was, and the file paths or the text.

### Open it with one key

Starting the command yourself shows the code at once, while an agent needs
several seconds to answer. To have it one key away, add a keyboard shortcut in
your desktop settings that opens a terminal window with the command. For
[Alacritty](https://alacritty.org) that is:

```sh
alacritty --hold -e phone-drop open --keep
```

`--hold` keeps the window open afterwards, so you can still read and copy the
text you received. Close the window to end the page. If the desktop does not
find `phone-drop`, use its full path, which `command -v phone-drop` prints.

### Firewall

If the phone cannot connect, allow TCP ports 28780 to 28787 from your trusted
local network. The program listens on one of them, and only while a transfer
is active.

| Firewall | What to do |
| --- | --- |
| ufw | `sudo ufw allow 28780:28787/tcp` |
| firewalld | `sudo firewall-cmd --permanent --add-port=28780-28787/tcp && sudo firewall-cmd --reload` |
| macOS | Choose **Allow** when it asks about incoming connections |

To undo this, run `sudo ufw delete allow 28780:28787/tcp`, or use
`--remove-port` in place of `--add-port`.

## Use it with an agent

Run `phone-drop setup` if you installed with Cargo. Restart the session so
your agent discovers the skill. It can use the paths printed when a transfer
finishes. **Your provider may receive the text or files you share with the agent.**

| Say something like | What happens |
| --- | --- |
| "I want to upload a file" | You scan, choose files or type text, and the agent continues with them. With a page already open, send them there instead |
| "Look at what I just sent from my phone" | The agent finds the last transfer without a new code |
| "Send this report to my phone" | You scan, then download the file. With a [page already open](#keep-one-page-open), it appears there |

On first use, choose where received files go. This setting applies across
agents. Run `phone-drop mode` to check your choice.

| Command | Where uploads go |
| --- | --- |
| `phone-drop mode temporary` | A private temporary folder that the agent cleans up after use |
| `phone-drop mode keep` | Your Downloads folder |

## Security

Use a trusted network. Transfers use **unencrypted HTTP**. Keep the QR code
and address private until the transfer ends. The terminal and your agent
may retain output, including text and local paths. See [SECURITY.md](SECURITY.md)
for storage details and a private reporting channel.

## If it does not work

| Problem | Try this |
| --- | --- |
| The page does not open | Turn off mobile data and any VPN on the phone, and check that both devices are on the same network. Then check the [firewall](#firewall) |
| It still does not open | Guest, office and hotel networks often keep devices apart. Connect the computer to your phone's hotspot instead |
| The camera does not read the code | Type the address below the code, or run `phone-drop` in a terminal of its own |
| The agent does not know phone-drop | Run `phone-drop setup` and start a new session |
| The agent cannot accept connections | Run the [terminal example](#use-it-without-an-agent) and select the received files yourself |

## Remove it

For a Cargo installation, run `cargo uninstall phone-drop`. For the
prebuilt installer, remove the installed `~/.local/bin/phone-drop` binary.
If you used `setup`, review the `phone-drop` skill folders under
`~/.claude/skills`, `~/.codex/skills` or `~/.agents/skills` and remove only
the copies you installed. The transfer preference lives in
`$XDG_CONFIG_HOME/phone-drop`, usually `~/.config/phone-drop`.

## Develop

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
```

| File | Purpose |
| --- | --- |
| `src/main.rs` | Commands, and the life of one transfer |
| `src/net.rs`, `src/cards.rs` | The address the phone can reach, for each system, and the QR code |
| `src/web.rs`, `src/*.html`, `src/page.css` | The page and its requests. Plain JavaScript, no libraries |
| `src/open.rs` | The page that stays open, and how `send` reaches it |
| `src/last.rs` | What arrived last, for agents that did not receive it themselves |
| `src/files.rs` | Safe names, storage, temporary folders |
| `src/setup.rs` | Adds the skill for agents |
| `skills/phone-drop/SKILL.md` | What agents read |

See [Contributing](CONTRIBUTING.md) for test data, release checks and safe bug reports.

## License

[MIT](LICENSE). The licenses of the libraries inside the program are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).

Copyright (c) 2026 rexllz. Keep the license notice when you redistribute the code.
If you build on it, please credit it with a link:

```md
Based on [phone-drop](https://github.com/rexllz/phone-drop) by rexllz
```
