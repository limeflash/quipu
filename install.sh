#!/bin/sh
# Install Quipu on macOS or Linux:
#   curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
# Downloads the latest release, checks it against SHA256SUMS.txt, puts the
# program and its page in ~/.local/bin and creates the space `personal`.
# QUIPU_VERSION=v0.2.0 picks a release; QUIPU_BIN_DIR another folder.
set -eu

repo="limeflash/quipu"
bin_dir="${QUIPU_BIN_DIR:-$HOME/.local/bin}"
version="${QUIPU_VERSION:-latest}"

case "$(uname -s)" in
  Darwin) asset="quipu-macos-universal.tar.gz" ;;
  Linux)
    case "$(uname -m)" in
      x86_64 | amd64) asset="quipu-linux-x64.tar.gz" ;;
      aarch64 | arm64) asset="quipu-linux-arm64.tar.gz" ;;
      *) echo "Quipu has no Linux build for $(uname -m); build it from source (see README)." >&2; exit 1 ;;
    esac
    # The program is linked against glibc 2.28: an older system or one with musl
    # (Alpine) cannot start it, nor can a 32-bit system on a 64-bit kernel.
    glibc="$(getconf GNU_LIBC_VERSION 2>/dev/null | cut -d' ' -f2)" || glibc=""
    oldest="$(printf '%s\n' 2.28 "$glibc" | sort -V | head -n 1)"
    if [ "$oldest" != 2.28 ] || [ "$(getconf LONG_BIT)" != 64 ]; then
      echo "The Linux build needs a 64-bit system with glibc 2.28 or newer; on this one build Quipu from source (see README)." >&2
      exit 1
    fi
    ;;
  *) echo "Quipu ships for macOS, Linux and Windows; on $(uname -s) build it from source (see README)." >&2; exit 1 ;;
esac

if [ "$version" = latest ]; then
  base="https://github.com/$repo/releases/latest/download"
else
  base="https://github.com/$repo/releases/download/$version"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
echo "Downloading $asset ($version)"
curl -fsSL "$base/$asset" -o "$tmp/$asset"
curl -fsSL "$base/SHA256SUMS.txt" -o "$tmp/SHA256SUMS.txt"

expected="$(grep " $asset\$" "$tmp/SHA256SUMS.txt" | cut -d' ' -f1)"
# macOS has shasum, Linux has sha256sum.
if command -v sha256sum >/dev/null 2>&1; then
  actual="$(sha256sum "$tmp/$asset" | cut -d' ' -f1)"
else
  actual="$(shasum -a 256 "$tmp/$asset" | cut -d' ' -f1)"
fi
if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
  echo "The download does not match SHA256SUMS.txt; nothing was installed." >&2
  exit 1
fi
echo "SHA-256 matches: $actual"

tar -xzf "$tmp/$asset" -C "$tmp"
mkdir -p "$bin_dir"
# Tried under another name first, so that a program that does not start here
# leaves the installed one as it was.
new="$bin_dir/quipu.new"
rm -f "$new"
cp "$tmp/quipu/quipu" "$new"
if [ "$(uname -s)" = Darwin ]; then
  codesign --force --sign - "$new" 2>/dev/null || true
fi
if ! "$new" --version >/dev/null; then
  rm -f "$new"
  echo "The downloaded program does not start on this system; nothing was installed." >&2
  exit 1
fi
# A running copy must be replaced, not overwritten: macOS kills a binary whose
# file changed under it.
mv -f "$new" "$bin_dir/quipu"
rm -rf "$bin_dir/ui"
cp -R "$tmp/quipu/ui" "$bin_dir/ui"
echo "Installed $bin_dir/quipu"

"$bin_dir/quipu" init --space personal >/dev/null 2>&1 || true

case "${SHELL:-}" in
  */zsh) profile="~/.zshrc" ;;
  */bash) profile="~/.bashrc" ;;
  *) profile="~/.profile" ;;
esac
case ":$PATH:" in
  *":$bin_dir:"*) ;;
  *) echo "Add $bin_dir to your PATH, e.g.: echo 'export PATH=\"$bin_dir:\$PATH\"' >> $profile" ;;
esac
cat <<EOF

Next:
  quipu ui --space personal              open the page; press Install for your agents
  quipu install claude-code --space personal   or connect an agent from the terminal
EOF
