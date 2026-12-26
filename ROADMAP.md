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
- **Prebuilt releases** for macOS and Windows, built by CI from a tag, and CI on both operating systems for every change.

## Next

- **Less noise in records.** About a quarter of audited records are still noise; the target is under a fifth.
- **Facts that were never recorded.** In the latest run (276 questions) 68 answers were not correct; for 43 of them the answer is not in the store at all, and 25 are search misses. Questions about a changed state score like the rest (17 of 23 correct): an older state winning over a newer record is no longer the main cause, as it was in the first measurement.
- **Three runs per measurement** instead of one, and recall measured with stronger agent models.
- **A head-to-head on a public benchmark** against engram, Honcho and mem0, with cost reported beside quality. The plan is in [docs/benchmarks.md](docs/benchmarks.md); nothing has been run.

## Later, or only if a measurement asks for it

- **Linux.** Not started. It needs an answer for encryption and key storage that keeps both rules: no crates, and no cryptography written here.
- **Background consolidation** of records and richer project cards.
- **Log compaction** and rotation of the files that only grow today.

## Known limits

- A crash between writing records and archiving their events replays those events; the result can be a duplicate record.
- An index file has no checksum: one that cannot be read is rebuilt from the log by the next search or drain, but damage that still reads as valid data goes unnoticed until `quipu reindex`.
- Log segments are never compacted, and a few state files grow without rotation.
