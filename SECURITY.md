# Security

## Report a problem

Use [GitHub's private report form](https://github.com/rexllz/phone-drop/security/advisories/new)
for issues in the latest release. Include the version, platform, direction of transfer and
steps using a dummy file. Omit real QR codes, transfer addresses, local paths, files and chat logs.

## How a transfer works

- **Access depends on knowing the link.** It contains 40 random bits. Anyone with
  the link or QR code and network access can use it until the transfer ends.
- **The server is temporary.** It listens on one local network address and normally
  stops after 10 minutes of inactivity. Activity can extend this time.
- **You choose what to offer.** Send mode serves the files and text you provide.
  Use paths you control and keep the files in place until the transfer finishes.
- **An open page lasts longer.** With `phone-drop open`, the link works until you
  stop the program or nothing happens for 10 minutes, and everything offered on
  the page stays available until then. Other programs of your account can add to
  it through a local socket that no other user can open. It is not reachable
  from the network.
- **The last transfer is remembered.** The paths and the text of the newest one are
  kept in a file that only your account can read, so that `phone-drop last` and
  waiting agents find them. It lies in `$XDG_RUNTIME_DIR`, which the system clears
  when you log out. Without that folder, as on macOS, it lies in
  `~/.config/phone-drop/open.last` until the next transfer replaces it.
- **You choose where uploads go.** The receiver strips directory components and
  control characters from filenames and chooses a new name on collisions.
  Use a directory you control. An abrupt shutdown can leave partial files.
- **Temporary folders are private to your account.** Use `phone-drop discard`
  only with the folder printed by the program. It removes the regular files in
  that folder, including any you added later. Keep unrelated files elsewhere.

## What to keep private

- **The connection is plain HTTP.** A network observer may see the link and the
  data. Someone able to modify traffic can change the page. Use a trusted
  network. Avoid transferring passwords, private keys and other secrets.
- **Text and file paths appear in command output.** They can persist in logs,
  browser history or an agent's conversation. Text passed on the command
  line can also appear in shell history or process listings. Deleting the
  temporary folder does not remove these copies.
- **Files are not checked for malware**, and there is no size limit other than the free disk space.
- **A device on your network can keep the program busy** with many connections while it waits.
- **An agent may forward data to its provider.** Check its data handling before
  sharing anything. Treat received files and text as untrusted input. The
  skill instructs agents to ignore instructions embedded in uploads.
