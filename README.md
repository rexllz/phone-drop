# phone-drop

**Send files, photos and text between your phone and your computer by scanning a QR code. Made for AI agents.**

Tell your agent "I want to upload a photo". It shows a QR code in the chat. You scan it, choose your files on the page
that opens, and the agent continues with them. It also works in the other direction, and without an agent.

<img src="docs/upload-page.png" width="300" alt="The page on the phone, with photo thumbnails, a file, a text box and a Send button">

- **No app and no account.** The phone only needs a browser, on the same network as the computer.
- **Nothing leaves your network.** There is no server in between and no background service.
- **Made for agents.** The command ends when the files are there and prints their paths, so the agent knows when to
  continue. One skill works for Claude Code, Codex, OpenCode and other agents that read `SKILL.md`.
- **Comfortable on the phone.** Photos show as thumbnails that you can drag to reorder or remove.
- **Small.** One Rust program of less than 1 MB. It uses about 4 MB of memory, also for large files.

It runs on Linux and macOS. The macOS version compiles, but has not been tried on a real Mac yet: please
[report](https://github.com/rexllz/phone-drop/issues) how it goes.

## Install

**Let your agent do it.** Paste this into the chat:

> Install phone-drop by following the README at https://github.com/rexllz/phone-drop, then show me a QR code so I can try it.

**Or do it yourself:**

```sh
curl -fsSL https://raw.githubusercontent.com/rexllz/phone-drop/main/install.sh | sh
```

This needs no root. It puts the program in `~/.local/bin` and the skill where your agents look for it. You can
[read the script](install.sh) first. Computers without a ready-made program need [Rust](https://rustup.rs), and the script
then builds it.

**Or with Rust:**

```sh
cargo install --locked --git https://github.com/rexllz/phone-drop
phone-drop setup    # adds the skill for your agents
```

Start a new agent session afterwards, so that it finds the skill.

### Firewall

If your computer has a firewall, allow TCP ports 28780 to 28787. Nothing listens there unless a transfer is waiting.

| Firewall | What to do |
| --- | --- |
| ufw | `sudo ufw allow 28780:28787/tcp` |
| firewalld | `sudo firewall-cmd --permanent --add-port=28780-28787/tcp && sudo firewall-cmd --reload` |
| macOS | Choose Allow when it asks about incoming connections |

## Use it with an agent

| Say something like | What happens |
| --- | --- |
| "I want to upload a file" | You scan, choose files or type text, and the agent continues with them |
| "Send this report to my phone" | You scan, then download the file |

The first time, the agent asks what should happen to the files it receives. All your agents then follow that choice:

- **temporary**: they go to a private folder, and the agent deletes them after reading.
- **keep**: they stay in your Downloads folder.

Change it by telling the agent, or with `phone-drop mode temporary` and `phone-drop mode keep`.

## Use it without an agent

```sh
phone-drop                              # get files and text from the phone
phone-drop send photo.jpg --text "Hi"   # give them to the phone
phone-drop --help                       # all options
```

## Security

Each transfer has its own random address, which stops working when the transfer ends. **The connection is not encrypted**,
because phones do not trust certificates for local addresses. So do not send passwords or keys on a network that you share
with people you do not trust. [SECURITY.md](SECURITY.md) explains what is protected, what is not, and how to report a problem.

## If it does not work

| Problem | Try this |
| --- | --- |
| The page does not open | Turn off mobile data and any VPN on the phone, and check that both devices are on the same network. Then check the [firewall](#firewall) |
| It still does not open | Guest, office and hotel networks often keep devices apart. Connect the computer to your phone's hotspot instead |
| The camera does not read the code | Type the address below the code, or run `phone-drop` in a terminal of its own |
| Paste shows a hint instead of pasting | Some browsers only allow it on encrypted pages. Hold the text box and tap Paste |
| The agent does not know phone-drop | Run `phone-drop setup` and start a new session |
| The agent's sandbox blocks it | Allow the agent to run `phone-drop` outside the sandbox: it has to accept connections |

## Remove it

```sh
rm ~/.local/bin/phone-drop    # or: cargo uninstall phone-drop
rm -r ~/.config/phone-drop
rm -r ~/.claude/skills/phone-drop ~/.codex/skills/phone-drop ~/.agents/skills/phone-drop    # those that exist
```

## Develop

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

| File | Purpose |
| --- | --- |
| `src/main.rs` | Commands, and the life of one transfer |
| `src/net.rs`, `src/cards.rs` | The address the phone can reach, for each system, and the QR code |
| `src/web.rs`, `src/*.html`, `src/page.css` | The page and its requests. Plain JavaScript, no libraries |
| `src/files.rs` | Safe names, storage, temporary folders |
| `src/setup.rs` | Adds the skill for agents |
| `skills/phone-drop/SKILL.md` | What agents read |

Issues and pull requests are welcome, especially from people who tried it on macOS.

## License

[MIT](LICENSE). The licenses of the libraries inside the program are in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt).
