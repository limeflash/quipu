#!/bin/sh
# Install Quipu on macOS:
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
  *) echo "Quipu ships for macOS and Windows; on $(uname -s) build it from source (see README)." >&2; exit 1 ;;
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
actual="$(shasum -a 256 "$tmp/$asset" | cut -d' ' -f1)"
if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
  echo "The download does not match SHA256SUMS.txt; nothing was installed." >&2
  exit 1
fi
echo "SHA-256 matches: $actual"

tar -xzf "$tmp/$asset" -C "$tmp"
mkdir -p "$bin_dir"
# A running copy must be removed, not overwritten: macOS kills a binary whose
# file changed under it.
rm -f "$bin_dir/quipu"
cp "$tmp/quipu/quipu" "$bin_dir/quipu"
codesign --force --sign - "$bin_dir/quipu" 2>/dev/null || true
rm -rf "$bin_dir/ui"
cp -R "$tmp/quipu/ui" "$bin_dir/ui"
echo "Installed $bin_dir/quipu"

"$bin_dir/quipu" init --space personal >/dev/null 2>&1 || true

case ":$PATH:" in
  *":$bin_dir:"*) ;;
  *) echo "Add $bin_dir to your PATH, e.g.: echo 'export PATH=\"$bin_dir:\$PATH\"' >> ~/.zshrc" ;;
esac
cat <<EOF

Next:
  quipu ui --space personal              open the page; press Install for your agents
  quipu install claude-code --space personal   or connect an agent from the terminal
EOF
