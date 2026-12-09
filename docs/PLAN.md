# Research plan

Goal: decide what Quipu memory is, from the best of what exists and what was measured on this setup, before writing code.

## 1. Sources

| Source | What to take from it | Notes |
|---|---|---|
| [engram](https://github.com/Gentleman-Programming/engram) | Single binary, local SQLite + FTS5, MCP tools, topic upserts, 3-layer search, dedupe, conflict judging, cloud sync protocol (chunks, mutations, project-scoped enrollment) | [engram.md](engram.md) |
| quipu-archive (a private engram fork) | Capture hooks, secret redaction, batch compression, model chain with fallback, session-start injection, per-event project attribution, project profile, claude-mem import, and its measurements | [engram.md](engram.md) |
| [Honcho](https://github.com/plastic-labs/honcho) | Peer representations, reasoning-first derivation, dialectic queries, background consolidation ("dreams"), session context with summaries, multi-peer perspective | [honcho.md](honcho.md) |
| Our history | What broke in claude-mem, agentmemory and LightRAG on this machine, and why | [lessons.md](lessons.md) |

## 2. Questions to answer

1. **Data model.** What is a record (observation, decision, session summary, profile), what links them, and what is per project, per machine, per account?
2. **Capture.** Which events to record, how to keep the hook under ~50 ms on Windows, where redaction happens.
3. **Compression.** Batch size, prompt, output format, how to avoid retelling code that was only read, how to merge with an existing record instead of duplicating it.
4. **Storage and search, std only.** Append-only log plus indexes? Our own B-tree or LSM? BM25 written here; is a vector stage worth it without an embedding provider (Ollama Cloud has none)?
5. **Recall.** What the session-start block contains, how search falls back, how to rank agent-written over captured records.
6. **Sync between machines, through the cloud.** End-to-end encrypted: the cloud stores and relays ciphertext only, so it can be the simplest possible store (a small relay, an S3/R2 bucket, a private git repository). Which store is easiest to run and to pair a new machine with? Conflict rules for two writers; what crosses the network; how work projects are kept out by construction.
10. **Security.** Threat model (a lost laptop, a breached cloud store, a leaked token, a malicious repository feeding the hooks). Encryption at rest and in transit, key creation, storage and pairing between machines, rotation, recovery when a machine is lost. No cryptography written here: the OS's own (CommonCrypto/CryptoKit on macOS, BCrypt/CNG on Windows) called through `extern` from `std`, keys in the Keychain / Windows Credential Manager (DPAPI). Secret redaction stays before disk.
7. **Reasoning layer.** Which of Honcho's ideas (a model of the user and of each project that changes over time, background consolidation) pay for themselves in coding sessions.
8. **Models.** Which calls need a model at all, fallback chain, quota accounting.
9. **Interfaces.** MCP tools, CLI, hooks for Claude Code and Codex, a Claude Desktop mod.

## 3. Tests before code

A fixed eval set from real sessions on both machines:

- **Recall:** questions written from session dialogue, answered from memory alone: correct / partial / wrong / not found. Baseline: quipu-archive scored 21 / 20 / 0 / 7 on 48.
- **Record quality:** blind audit of random records, useful / noise / duplicate. Baseline: 45 / 11 / 4 of 60.
- **Cost:** model calls, input tokens and quota per hour of work. Baseline: 112 calls, 0.72 M input tokens a day.
- **Hook latency:** p50 / p95 per event on macOS and Windows. Baseline: 41 / 46 ms.
- **Cross-machine:** a fact recorded on one machine is found from the other within one sync cycle.

## 4. Output

One design document, `DESIGN.md`, that answers the questions above with the source of each decision, and the eval harness, before the first line of the memory itself.
