# Dependencies

Quipu has **no crates**. `[dependencies]` in `Cargo.toml` stays empty, and so do `[dev-dependencies]` and `[build-dependencies]`.

| Need | How |
|---|---|
| Storage, indexes, full-text search | Written here, on `std::fs` |
| JSON, MCP (JSON-RPC over stdio), hook input | Written here |
| Hashing, IDs, time | Written here, or `std` |
| Secret redaction | Written here |
| HTTPS (model calls, sync between machines) | The system `curl` binary, started as a child process: shipped with macOS and with Windows 10 1803+; on Linux a package that most systems have (sync through a bucket needs 7.75 or newer) |
| Encryption of synced memory | The OS's own libraries through `extern` declarations in `std`: CommonCrypto on macOS, BCrypt (CNG) on Windows, OpenSSL's `libcrypto` on Linux (below). Never cryptography written here. The key is a private file, `sync.key` (docs/DESIGN.md §7.3) |

Why `curl` and not a TLS crate: TLS and cryptography are the code most dangerous to write ourselves, and a TLS crate pulls a tree of others. The system `curl` is maintained and patched by the OS vendor, and no foreign code is compiled into our binary.

Why `libcrypto` on Linux (owner's yes: 2026-12-28): Linux has no encryption library of its own that every program can call, and OpenSSL's is the one that distributions install and patch. It is not a build dependency and nothing of it is compiled into our binary: `libcrypto.so.3`, or `libcrypto.so.1.1` on an older system, is looked up when encryption is first needed. Without it Quipu still captures and searches; sync alone says that it is unavailable. Rejected: the kernel's own interface (`AF_ALG`), which is not there on every system (container runtimes may block it); starting the `openssl` program, whose `enc` command does not support GCM.

## Foreign data

No foreign code, but one foreign data file:

| File | What | Why |
|---|---|---|
| `src/data/bip39-english.txt` | The BIP-39 English word list, 2,048 words, from `bitcoin/bips` (`bip-0039/english.txt`), SHA-256 `2f5eed53a4727b4bf8880d8f3f199efc90e58503646d9ff8eff3a2ed3b24dbda` | The redactor recognises a wallet seed phrase as 12 or more consecutive words of this list. The list is the standard itself; it cannot be written here. Owner's yes: 2026-11-23 |

## The interface is a crate of its own, with crates

`ui/` is a separate package (`quipu-ui`, its own `Cargo.toml` and lock file, not a member of the memory's package). It is the page that `quipu ui` serves: Rust compiled to WebAssembly. The memory binary does not link it and does not depend on it; it only hands out the built files and answers JSON, with code written here on `std::net`.

| Crate | For |
|---|---|
| `leptos` (feature `csr`) | The page: reactive rendering in the browser |
| `serde`, `serde_json` | Reading the JSON answers into types |
| `gloo-net` | The browser's `fetch` |
| `web-sys`, `js-sys`, `wasm-bindgen` | The browser's own interfaces (canvas, clipboard, dates) |

Build tools, not linked: `trunk` and the `wasm32-unknown-unknown` target.

Fonts, files and not code: `ui/fonts/` holds Geist and Geist Mono (the variable `woff2` of each, 69 KB and 71 KB) from the official release `v1.9.2` of `vercel/geist-font` (2026-11-06), with the SIL Open Font License it comes with (`ui/fonts/OFL.txt`). The page serves them itself and loads nothing from outside; the design is drawn in them.

Why: an interface written without a framework would be a second hand-written framework. The rule that the memory has no crates is about what runs on every tool call, reads secrets before redaction and holds the store; none of that is in the page. The page runs in the browser's sandbox, is given only what the read requests return, and is served under a policy that lets it load nothing from anywhere else. Owner's yes: 2026-11-24 (Leptos chosen over Dioxus and Tauri + TypeScript).

What stays true: `[dependencies]`, `[dev-dependencies]` and `[build-dependencies]` of the root `Cargo.toml` are empty, and the memory builds and passes its tests without `ui/` ever being built.

Changing this policy is a decision written down here first, with the reason, before `Cargo.toml` changes.
