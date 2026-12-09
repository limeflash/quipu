# Lessons from this setup

What four memory systems did on these two machines (macOS and Windows 11), June–November 2026. Each entry was hit for real; numbers are measured, with where they were measured.

## agentmemory (June–August, self-hosted on a VPS)

| What happened | Lesson |
|---|---|
| The LLM and the embeddings had to share one `OPENAI_BASE_URL`; no way to split providers | Keep the compression model and any embedding source independently configurable |
| Reasoning models (GLM-4.7-Flash, Qwen3.x, gpt-oss) returned empty `content` for an XML summary; a plain instruct model returned clean XML in ~2.4 s | A model that thinks must be called so its answer lands in the answer field, or not used; validate the output, never trust it |
| Graph extraction timed out at 60 s and was the main cost driver: dedup sent every existing node on every batch | Any step whose input grows with the whole store is a cost bomb; bound every prompt by the batch, not the store |
| The graph was built only from compressed session observations, not from saved memories, so it stayed empty for a long time | One write path that every record goes through, so every index sees every record |
| Hooks read `process.env`, not the tool's own config file, and silently hit localhost | Configuration must be read the same way by every entry point, and a wrong target must fail loudly |
| The server was shut down; the client config kept pointing at it | A memory that depends on a server must keep working, locally, when the server is gone |

## LightRAG (until August)

- A rule in `~/.claude/memory/` told every agent to query LightRAG first and to append `[CLAUDE-SESSION]` logs to it. After LightRAG was removed the rule stayed, pointing agents at a tool that no longer existed.
- **Lesson:** instructions that name the memory's tools must be installed and removed together with the memory.

## claude-mem (August–November, local worker + Ollama Cloud through a proxy)

| What happened | Measured | Lesson |
|---|---|---|
| No Ollama option; the key went to `openrouter.ai` until a base URL was set; every call 401'd, worker reported healthy | 18 failed calls before it was noticed | Health is "records were written", never "the process is up" |
| Reasoning models put the answer in `reasoning`, left `content` empty, and nothing was stored | — | Same as above: validate, and count empty answers as failures |
| A local proxy was needed to inject `reasoning_effort: none`, translate thinking models to the native endpoint, add a fallback, and strip secrets | 4,192 credentials stripped in two weeks | Redaction belongs in the capture path, before anything is written or sent |
| Ollama retired `deepseek-v4-flash:0731`; every call answered 410 and the fallback pointed at the same retired tag | Memory unwritten for 4 days on the Mac | A model name is configuration that expires; a failure streak must surface to the person |
| Summaries ran on GLM through a second config key (tier routing) that the installer did not touch | Weekly quota hit 100%; up to 26,000 refused calls a day | One place sets the model; quota is the unit of cost, not tokens; back off on 429 instead of retrying |
| `sync_outbox` was written on every mutation and drained only by cloud sync, which was never configured | 3.6 M rows, 1.2 GB in six weeks (Windows); 292 k rows here | Never queue work that nothing consumes |
| The synchronous `UserPromptSubmit` hook failed when the worker was unreachable and blocked the person's input | 77 consecutive rejected prompts | A hook must never block the person; capture is fire-and-forget |
| The dead worker's port was held by an orphaned child process, so the launcher refused to start a new worker | 4 orphaned-socket deadlocks in two weeks | No long-lived worker if it can be avoided; no state in a process that can be orphaned |
| A watchdog read the worker's normal idle shutdown as a crash | 273 restarts, 266 pointless | Do not build supervisors for processes that should not exist |
| Volume: every tool call became a model call | 2,264 calls and 343.6 M input tokens in one day (avg 152 k per call) | Batch per session; the prompt must not grow with history |
| Record quality | 270–330 records per hour; 65% only retold code that was read; blind audit of 60: 14 useful / 45 noise / 1 duplicate | Reads are touches, not records; fewer, denser records |

## quipu-archive (the engram fork, October–November)

| What worked | Measured |
|---|---|
| Hooks write one redacted file into a spool and exit; compression runs inside the MCP server already running | Hook 41 ms p50 / 46 ms p95 on Windows; ~120 ms if the 30 MB binary is the hook, hence a 3 MB capture binary |
| Batches of a session's events, at most 8 records per call | 112 calls and 0.72 M input tokens a day (avg 6.4 k); 36–66 records per hour |
| Blind audit of 60 random records | 45 useful / 11 noise / 4 duplicate |
| Recall test, 48 questions from six sessions | 21 correct / 20 partial / 0 wrong / 7 not found; every fact was in memory, the misses were search |
| Search falling back from all-terms to any-term matching | Recall went from 12 to 21 correct |
| Model chain deepseek-v4.1-flash → glm-5.3-flash → Codex → Claude, with back-off | All three backends answer `probe` on the Mac |

| What hurt | Lesson |
|---|---|
| A fork of a fast-moving upstream: 166 commits behind in three weeks, conflicts at every seam, a test that only passed on Windows | Own the code; take ideas, not commits |
| Cross-machine memory needs engram's cloud: a Postgres server, tokens, per-project enrollment | Design sync in from the start, small enough for two machines |
| One database for every account: a work session's events would go to a personal model provider | Scope by account and project in the data model, not by convention |
| `engram search` from the home folder: "ambiguous project: multiple git repos found in cwd" | Project detection has to have a clear answer for every directory, including "none" |

## Silent capture gaps (Quipu, December)

| What hurt | Lesson |
|---|---|
| A tool that runs Claude Code with a separate `CLAUDE_CONFIG_DIR` per account; nothing was installed there and its sessions were lost for days | A quiet week is not proof of health: compare the agents' own transcripts with what was captured |
| On the Windows switch day (2026-12-03) the hooks named the program by an absolute Windows path with backslashes; Git Bash dropped the backslashes, the hook never started, and Claude Code reported no error for an async hook | Same: `quipu status` now lists recent sessions with no events, per source (`src/coverage.rs`) |
| A parser or payload change can make a non-empty session yield nothing, or only part of it | gbrain treats a non-empty transcript that parses to zero turns as format drift, not an empty session (`gbrain/src/commands/hook.ts:1830-1836`, the `parser_drift` branch). Quipu takes the idea, not the code: a captured session whose transcript shows prompts, hooked tool results or turn ends, with no event of that kind near those moments, counts as captured in part |

## Constraints that follow

1. Capture never blocks and never waits on the network.
2. Redaction before disk.
3. Batches bounded by size, never by the size of the store.
4. Health means records written; failures surface.
5. Model names, quotas and fallbacks are first-class configuration with back-off.
6. Reads are touches.
7. Local-first: works offline and without a server; sync is replication.
8. Work and personal separated in the data model.
9. Recall is measured with a fixed eval set on every change.
