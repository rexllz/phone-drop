#!/bin/sh
# Install phone-drop for the current user, without root: the program to ~/.local/bin, and its skill for
# the AI agents on this computer. Set PHONE_DROP_BIN_DIR to use another folder for the program.
set -eu

repo=https://github.com/rexllz/phone-drop

fail() {
  echo "install.sh: $1" >&2
  exit 1
}

# In a function, so that a download that breaks off runs nothing.
main() {
  bin=${PHONE_DROP_BIN_DIR:-$HOME/.local/bin}
  case "$(uname -s)" in
    Linux) system=unknown-linux-musl ;;
    Darwin) system=apple-darwin ;;
    *) fail "phone-drop runs on Linux and macOS" ;;
  esac
  case "$(uname -m)" in
    x86_64 | amd64) cpu=x86_64 ;;
    aarch64 | arm64) cpu=aarch64 ;;
    *) cpu=other ;;
  esac
  archive="phone-drop-$cpu-$system.tar.gz"
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  mkdir -p "$bin"

  if curl -fsSL -o "$tmp/SHA256SUMS" "$repo/releases/latest/download/SHA256SUMS" &&
    grep "  $archive\$" "$tmp/SHA256SUMS" >"$tmp/sum"; then
    curl -fsSL -o "$tmp/$archive" "$repo/releases/latest/download/$archive"
    if command -v sha256sum >/dev/null; then check="sha256sum -c"; else check="shasum -a 256 -c"; fi
    (cd "$tmp" && $check sum >/dev/null) || fail "the download is damaged"
    tar -xzf "$tmp/$archive" -C "$tmp" phone-drop
    install -m 755 "$tmp/phone-drop" "$bin/phone-drop"
  elif command -v cargo >/dev/null; then
    echo "There is no ready-made program for this computer yet. Building it with Rust."
    cargo install --locked --git "$repo" --root "$tmp/cargo"
    install -m 755 "$tmp/cargo/bin/phone-drop" "$bin/phone-drop"
  else
    fail "there is no ready-made program for this computer yet. Install Rust from https://rustup.rs and run this again"
  fi

  echo "Installed $("$bin/phone-drop" --version) in $bin"
  "$bin/phone-drop" setup
  case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "Add $bin to your PATH, so that you and your agents can run phone-drop." ;;
  esac
}

main
