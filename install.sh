#!/bin/sh
# Install Brevaron: https://github.com/sahme209/brevaron
#
#   curl -fsSL https://raw.githubusercontent.com/sahme209/brevaron/main/install.sh | sh
#
# What this script does, and nothing else:
#   1. Picks the ready-made program for your Mac or Linux computer.
#   2. Downloads it, and its list of checksums, from this repository's GitHub releases.
#   3. Stops if the checksum doesn't match.
#   4. Copies one file, `brevaron`, to ~/.local/bin.
#   5. If this tool is there under its old name, `distill`, makes that a link to it.
#
# It never asks for sudo, never edits your shell files, and doesn't connect
# Brevaron to an AI tool. You do that yourself with `brevaron init`.
#
# Options (environment variables):
#   BREVARON_VERSION   a version such as v0.3.0 (default: the latest release)
#   BREVARON_BIN_DIR   where to put the program (default: ~/.local/bin)
#   BREVARON_BASE_URL  download from a mirror instead of GitHub
#
# DISTILL_VERSION, DISTILL_BIN_DIR and DISTILL_BASE_URL still work.
#
# To remove Brevaron: `brevaron init <agent> --uninstall`, then delete the file.

set -eu

say() { printf '%s\n' "$*"; }
fail() { printf 'brevaron: %s\n' "$*" >&2; exit 1; }
has() { command -v "$1" >/dev/null 2>&1; }

target() {
  os=$(uname -s)
  cpu=$(uname -m)
  case "$os" in
    Darwin)
      # A terminal running under Rosetta reports x86_64 on an Apple chip.
      if [ "$cpu" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = 1 ]; then cpu=arm64; fi
      os=apple-darwin ;;
    Linux) os=unknown-linux-musl ;;
    *) fail "there is no ready-made program for $os. On Windows, use it inside WSL." ;;
  esac
  case "$cpu" in
    x86_64 | amd64) cpu=x86_64 ;;
    arm64 | aarch64) cpu=aarch64 ;;
    *) fail "there is no ready-made program for a $cpu processor. Build it with Rust: cargo install --git https://github.com/sahme209/brevaron" ;;
  esac
  printf '%s-%s' "$cpu" "$os"
}

download() {
  if has curl; then
    curl -fsSL --retry 2 -o "$2" "$1"
  elif has wget; then
    wget -q -O "$2" "$1"
  else
    fail "curl or wget is needed to download Brevaron."
  fi || fail "could not download $1"
}

checksum() {
  if has sha256sum; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif has shasum; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    fail "sha256sum or shasum is needed to check the download. Nothing was installed."
  fi
}

main() {
  repo=https://github.com/sahme209/brevaron/releases
  version=${BREVARON_VERSION:-${DISTILL_VERSION:-latest}}
  case "$version" in
    latest) base=$repo/latest/download ;;
    v0.[012].*) fail "versions before v0.3.0 were called Distill. Download them from $repo" ;;
    v[0-9]*) base=$repo/download/$version ;;
    *) fail "BREVARON_VERSION should look like v0.3.0" ;;
  esac
  base=${BREVARON_BASE_URL:-${DISTILL_BASE_URL:-$base}}
  bin=${BREVARON_BIN_DIR:-${DISTILL_BIN_DIR:-$HOME/.local/bin}}
  # On its own line, so that a computer we don't support stops the script here.
  name=$(target)
  file=brevaron-$name.tar.gz

  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  trap 'exit 1' HUP INT TERM

  say "Downloading $file"
  download "$base/$file" "$tmp/$file"
  download "$base/SHA256SUMS" "$tmp/SHA256SUMS"

  want=$(awk -v f="$file" '$2 == f { print $1 }' "$tmp/SHA256SUMS")
  [ -n "$want" ] || fail "the list of checksums doesn't name $file. Nothing was installed."
  got=$(checksum "$tmp/$file")
  [ "$want" = "$got" ] || fail "the download doesn't match its checksum. Nothing was installed."

  tar -xzf "$tmp/$file" -C "$tmp" brevaron
  "$tmp/brevaron" --version >/dev/null || fail "the program doesn't run on this computer. Nothing was installed."

  mkdir -p "$bin"
  # Copy beside the old one, then swap, so a running Brevaron is never half written.
  cp "$tmp/brevaron" "$bin/.brevaron.new"
  chmod 755 "$bin/.brevaron.new"
  mv -f "$bin/.brevaron.new" "$bin/brevaron"

  say "Installed $("$bin/brevaron" --version) in $bin"
  # Older hooks call this tool `distill`. Keep that working, but only where the
  # file is ours: another program has the same name.
  if [ -f "$bin/distill" ] && "$bin/distill" --help 2>/dev/null </dev/null | grep -q 'error-safe output compression for AI coding agents'; then
    ln -sf brevaron "$bin/.distill.new"
    mv -f "$bin/.distill.new" "$bin/distill"
    say "Distill is now called Brevaron. \`distill\` still works: it is a link to \`brevaron\`."
  fi
  say ""
  case ":$PATH:" in
    *":$bin:"*) ;;
    *)
      case "${SHELL:-}" in
        */zsh) rc=.zshrc ;;
        */bash) rc=.bashrc ;;
        *) rc=.profile ;;
      esac
      say "Your terminal doesn't look in that folder yet. Run this once, then open a new terminal:"
      say "  echo 'export PATH=\"$bin:\$PATH\"' >> ~/$rc"
      say "" ;;
  esac
  say "Next, connect it to your AI tool. For Claude Code:"
  say "  brevaron init claude"
  say "It keeps a backup of the settings it changes. Undo it with --uninstall."
}

# Everything runs from here, so a download cut off half way does nothing.
main "$@"
