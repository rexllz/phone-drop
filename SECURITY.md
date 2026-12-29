# Security

## Report a problem

Please use [private vulnerability reporting](https://github.com/rexllz/phone-drop/security/advisories/new), not a public
issue. Only the latest release gets fixes.

## What phone-drop protects against

- **Other people on the network cannot use a transfer.** Its address contains 40 random bits, is only shown as a QR code
  and text on your computer, and stops working when the transfer ends. Every other address answers 404.
- **Nothing stays open.** There is no background service. The program listens on one address of one network card, only
  while a transfer waits, and by default for at most 10 minutes without activity.
- **A phone cannot write outside the chosen folder**, replace an existing file, or hide what a file is with control
  characters. Interrupted uploads are removed.
- **A phone cannot read other files.** It only gets the files named on the command line.
- **Received text cannot control the terminal.** Escape sequences are removed.
- **`discard` deletes only** the files directly inside a temporary folder that phone-drop made.

## What it does not protect against

- **The connection is plain HTTP.** Someone who can watch the traffic of your network can read what you send, and see
  the secret address. Someone who can change the traffic can change the page. Phones do not trust certificates for local
  addresses, so HTTPS would only show a warning. Do not send passwords or keys on a network you share with people you do
  not trust.
- **Anyone who sees the QR code can use it** until the transfer ends.
- **Files are not checked for malware**, and there is no size limit other than the free disk space.
- **A device on your network can keep the program busy** with many connections while it waits.
- **An AI agent reads what you send.** A file can contain text that tries to give the agent instructions. The skill tells
  agents not to follow it, but that is not a guarantee.
