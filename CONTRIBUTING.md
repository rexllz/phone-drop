# Contributing to phone-drop

For a bug report, include the program version, operating system, browser
and whether you were sending or receiving. Replace the original upload
with a blank image and a short made-up sentence. Describe what happened
after you pressed Send. Use [private reporting](SECURITY.md) for security
issues. Never attach a transfer link, a QR code or a real chat transcript.

## Check a change

Use stable Rust on Linux or macOS. Run these checks from the repository root.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
sh -n install.sh
```

For page or transfer changes, use a trusted network and a fresh test
directory outside the checkout. Try sending text, reordering multiple
photos and receiving two files with the same name. Confirm the command
exits after the final upload. With `phone-drop open`, send from both sides,
lock the phone in between, and confirm that the page catches up. Start
`phone-drop receive` before and after sending to that page, and confirm that
it ends with the files. Mention
which browser you tried.

Keep the README, [security policy](SECURITY.md) and
[agent skill](skills/phone-drop/SKILL.md) consistent with behavior changes.
Use English for code, documentation and the interface.

## Preparing a release

Build the tagged source with `--release --locked`. Map local source paths
to neutral paths with Rust's [path remapping](https://doc.rust-lang.org/rustc/remap-source-paths.html).
Inspect the binary and tar headers for build paths, usernames and file
ownership. Include the applicable licenses, verify the checksums and try
the installer with a temporary home directory before announcing a release.
