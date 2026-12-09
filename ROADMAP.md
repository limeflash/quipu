# Roadmap

Short and honest. Nothing here is a promise or a date; the order can change with what the measurements say. The reasons behind each item are in [docs/DESIGN.md](docs/DESIGN.md).

## Done

- **Capture** for Claude Code, Codex, OpenCode and Mistral Vibe, with secrets redacted before disk and a hook that takes a few milliseconds on macOS and Windows.
- **Records written by a model**: a background drain, a model chain with fallback, validation, merging into existing records instead of duplicating them.
- **Storage and search on `std`**: an append-only log, an index, lexical search with a fallback ladder.
- **Recall**: the session-start block and an MCP server with five read tools.
- **History**: versions, `restore`, `forget`.
- **Sync between machines**, end-to-end encrypted with the OS's cryptography, through a shared folder or an S3-compatible bucket; pairing and key rotation.
- **Spaces and deny lists** that keep work and personal apart.
- **A local web page** (`quipu ui`): records, sessions, projects, machines, models, storage, and install for each agent.
- **Import** from an engram export.
- **The eval harness**: hook and search latency, redaction, record quality, recall, cost.
- Running daily on macOS and Windows in place of the memory it replaced.

## Next

- **Prebuilt releases** for macOS and Windows, built by CI, so nobody needs `cargo` and `trunk` to try it.
- **CI on both operating systems** for every change.
- **Less noise in records.** About a quarter of audited records are still noise; the target is under a fifth.
- **Stale facts.** Most wrong answers come from an older state of a fact being found after a newer one was recorded.
- **Three runs per measurement** instead of one, and recall measured with stronger agent models.
- **A head-to-head on a public benchmark** against engram, Honcho and mem0, with cost reported beside quality. The plan is in [docs/benchmarks.md](docs/benchmarks.md); nothing has been run.

## Later, or only if a measurement asks for it

- **Linux.** Not started. It needs an answer for encryption and key storage that keeps both rules: no crates, and no cryptography written here.
- **Background consolidation** of records and richer project cards.
- **Log compaction** and rotation of the files that only grow today.

## Known limits

- A crash between writing records and archiving their events replays those events; the result can be a duplicate record.
- An index file damaged by a power cut makes searches that touch it fail until `quipu reindex`.
- Log segments are never compacted, and a few state files grow without rotation.
