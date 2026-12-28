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
  # These talk to a bucket, which needs a curl that signs requests (7.75);
  # that system has 7.61. Everywhere else CI runs them.
  skip=""
  for name in \
    a_bucket_stores_once_reads_lists_by_pages_and_deletes_and_the_secret_never_travels \
    a_check_notices_a_store_that_replaces_instead_of_refusing_a_second_write \
    a_check_passes_on_a_bucket_and_leaves_nothing_in_it \
    a_folder_with_non_ascii_letters_in_its_path_is_no_trouble_for_curl \
    a_prefix_keeps_a_space_to_its_own_part_of_the_bucket \
    each_way_a_bucket_says_no_is_its_own_trouble_and_its_own_line_of_the_check \
    a_bucket_is_connected_from_the_page_and_a_second_machine_joins_with_one_string \
    a_cycle_that_fails_leaves_a_note_of_which_kind_and_the_next_good_one_takes_it_away \
    keys_checked_against_one_bucket_are_not_kept_for_another \
    nothing_changes_while_a_sync_runs_and_two_changes_at_once_leave_one_whole_answer; do
    skip="$skip --skip $name"
  done
  what="cargo test --release --locked -- $skip && $what"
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
    dnf install -y -q gcc git openssl-libs procps-ng >/dev/null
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
