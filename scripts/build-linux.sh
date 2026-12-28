#!/bin/sh
# Build the Linux program of a release: target/linux/release/quipu.
#
# A program linked on a new system does not start on one with an older glibc,
# so it is linked in AlmaLinux 8 (glibc 2.28, 2018), with the compiler that
# rust-toolchain.toml names, taken from this machine. Needs Linux, docker, rustup
# and binutils.
# --test also runs the tests there, with that system's OpenSSL 1.1.
set -eu
cd "$(dirname "$0")/.."

toolchain="$(rustc --print sysroot)"
what="cargo build --release --locked"
if [ "${1:-}" = --test ]; then
  what="cargo test --release --locked && $what"
fi

command -v objdump >/dev/null || { echo "objdump is missing (binutils)" >&2; exit 1; }
# Made here, or docker makes them and they belong to root.
mkdir -p target/linux

docker run --rm \
  -v "$PWD:/src" -w /src \
  -v "$toolchain:/rust:ro" \
  -e CARGO_HOME=/tmp/cargo -e CARGO_TARGET_DIR=/src/target/linux \
  -e OWNER="$(id -u):$(id -g)" \
  almalinux:8 sh -euc "
    # The image's own curl is the minimal one, which cannot sign requests to a
    # bucket; an installed system has the full one.
    dnf install -y -q --allowerasing gcc git openssl-libs procps-ng curl libcurl >/dev/null
    curl --version | head -1
    useradd -m builder
    chown -R builder /src/target/linux
    su builder -c 'export PATH=/rust/bin:\$PATH CARGO_HOME=/tmp/cargo CARGO_TARGET_DIR=/src/target/linux; $what'
    chown -R \$OWNER /src/target/linux
  "

target/linux/release/quipu --version
needs="$(objdump -T target/linux/release/quipu | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)"
echo "needs ${needs:-nothing that could be read}"
if [ -z "$needs" ] || [ "$(printf '%s\n' GLIBC_2.28 "$needs" | sort -V | tail -1)" != GLIBC_2.28 ]; then
  echo "The program needs a newer glibc than 2.28." >&2
  exit 1
fi
