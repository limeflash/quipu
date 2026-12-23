# Contributing

Thanks for looking. Quipu is small on purpose; these rules keep it that way.

## The rules that are not up for discussion

- **The standard library only.** The memory (`Cargo.toml` at the root) has no crates: not in
  `[dependencies]`, `[dev-dependencies]` or `[build-dependencies]`. HTTPS goes through the system
  `curl` as a child process; cryptography and key storage through the operating system
  (CommonCrypto and the Keychain on macOS, BCrypt/CNG and DPAPI on Windows) via `extern`
  declarations. Nobody writes cryptography here. CI fails a pull request that adds a dependency.
  A new one needs an entry in [DEPENDENCIES.md](DEPENDENCIES.md) with the reason first.
  The web page in `ui/` is a crate of its own and has the few crates listed there.
- **macOS and Windows are both first-class.** A test that passes on one only is a bug. CI runs
  every test on both.
- **Capture never blocks the agent** and never waits on the network. Redaction happens before
  anything touches the disk.
- **Work and personal stay apart by construction**, not by a filter applied later.
- **No copied code** from other memory projects. Ideas are welcome; name their source
  (`path:line` in the upstream repository) in the design notes.
- **Quality claims come with a measured number**, not "should be better".

## Before you open a pull request

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --release -- --include-ignored
cd ui && trunk build --release
```

The compiler is pinned in `rust-toolchain.toml`.

## Style

- Code comments and docs in plain English: say what something does and why, not how clever it is.
- One small check for non-trivial logic: the test that fails if the logic breaks.
- Design changes start in [docs/DESIGN.md](docs/DESIGN.md).

## License

By contributing you agree that your contribution is licensed under either of the
[Apache License 2.0](LICENSE-APACHE) or the [MIT license](LICENSE-MIT), at the licensee's option,
without additional terms.
