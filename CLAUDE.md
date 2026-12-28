# Quipu memory — project rules

Memory for coding agents (Claude Code, Codex, OpenCode, Mistral Vibe), written from scratch in Rust. Read [README.md](README.md), [DEPENDENCIES.md](DEPENDENCIES.md), [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/PLAN.md](docs/PLAN.md) before proposing anything.

## Hard rules

- **Rust 1.100, `std` only. No crates** — not in `[dependencies]`, `[dev-dependencies]` or `[build-dependencies]`. HTTPS goes through the system `curl` as a child process; cryptography through the OS (CommonCrypto on macOS, BCrypt/CNG on Windows, OpenSSL's `libcrypto` on Linux) via `extern` declarations. The key is a private file, `sync.key`. Never write cryptography here. Changing this needs an entry in DEPENDENCIES.md first, with the reason, and the owner's yes.
- **No copied code** from engram, Honcho, claude-mem or anything else. Take ideas, and name their source in the design notes (`path:line` in the upstream repo).
- **Every quality claim is a measured number** from the eval harness on real sessions, compared with the baseline in docs/PLAN.md §3. No "should be better".
- **macOS, Windows and Linux** are all first-class: paths, process start cost, hooks, private files. A test that passes on only some of them is a bug.
- **Work and personal are separate by construction**, not by filter. Nothing from a work project may leave through a personal provider or reach the personal sync store.
- **Capture never blocks the person** and never waits on the network. Redaction happens before anything touches the disk.

## Workflow

- The design is [docs/DESIGN.md](docs/DESIGN.md); a change to it comes before the code that follows it.
- This repository is public: no personal names, paths, emails, project names or real session text in code, tests, docs or commit messages. Test fixtures use neutral names (`acme`, `/Users/me`).
- Docs and code comments in English.
- A `CLAUDE.local.md` beside this file, if present, holds one machine's private context; it is never committed.
