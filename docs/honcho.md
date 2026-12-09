# Honcho (Plastic Labs): research notes for Quipu memory

Sources read (code first, docs second):

- `honcho/`: https://github.com/plastic-labs/honcho at `dcd3203` (2026-11-21), version 3.6.2 (`honcho/pyproject.toml:3`). AGPL-3.0, Python, FastAPI + Postgres/pgvector (+ optional turbopuffer, LanceDB, Chroma or Qdrant, `honcho/src/vector_store/`).
- `claude-honcho/`: https://github.com/plastic-labs/claude-honcho at `5491f49` (2026-11-16), the Claude Code plugin. MIT, TypeScript run with bun.
- Repo docs: `honcho/docs/v3/documentation/**`. Benchmark numbers come from the Plastic Labs blog (plasticlabs.ai/blog/research/Benchmarking-Honcho), the only web source used.

Citations are `repo/path:line` against those commits. Honcho's code calls "observations" what the API and docs call "conclusions". Both words mean the same rows (`honcho/CLAUDE.md`, "Terminology").

**Docs drift warning.** `docs/v3/documentation/core-concepts/reasoning.mdx` says the deriver extracts explicit *and deductive* conclusions using custom fine-tuned models ("Neuromancer XR"). The open-source code does something narrower. The "minimal deriver" makes one structured call that extracts explicit facts only (`honcho/src/deriver/prompts.py:1-6,67`), and all defaults are `gpt-5.4-mini` (`honcho/src/config.py:998,1135,1295,1552,1564`). Deduction now happens only in dreams. Trust the code.

---

## 0. One-paragraph model

Everything is a **peer** (human or agent). Messages are written to **sessions** and queued. A background **deriver** batches each peer's new messages and makes one cheap LLM call that extracts self-contained "explicit" facts about that peer. Those facts are stored as embedded **documents** in a **collection** keyed by `(observer, observed)`. A **summarizer** rolls short and long session summaries every 20 and 60 messages. When enough new facts pile up and the peer goes idle, a **dreamer** runs two agentic tool loops over the collection. Deduction writes logical implications and knowledge updates, deletes outdated facts and rewrites the bounded **peer card**. Induction writes patterns that need at least two sources. Reads come in two kinds. `get_context` is deterministic: summary plus recent messages plus a blended "representation" within a token budget. `chat`, the **dialectic**, is an agentic tool loop with five reasoning levels that answers a natural-language question from memory.

---

## 1. Data model

### 1.1 Tables

| Entity | Key fields | Notes |
|---|---|---|
| Tenant | `tenant_id`, `vector_correlation_id`, `derivation_paused` | Multi-tenant SaaS only; inert when self-hosted (`honcho/src/models.py:221-246`). |
| Workspace | `name`, `h_metadata` (user JSONB), `internal_metadata`, `configuration` | Root isolation unit (`models.py:270-307`). The plugin uses one per host tool (`claude_code`, `cursor`). |
| Peer | `name`, `h_metadata`, `internal_metadata`, `configuration` | `internal_metadata` also holds **peer cards** (`models.py:335-362`; `crud/peer_card.py:118-141`). |
| Session | `name`, `is_active`, `h_metadata`, `internal_metadata`, `configuration` | Summaries live in `internal_metadata["summaries"]` (`utils/summarizer.py:104`). |
| SessionPeer | `session_name`, `peer_name`, `configuration`, `joined_at`, `left_at` | Membership with per-session observation flags (`models.py:1420-1431`). |
| Message | `id` (bigint, ordering), `public_id`, `content`, `peer_name`, `token_count`, `seq_in_session`, `h_metadata`, `created_at` | `seq_in_session` drives the summary cadence (`models.py:477-508`). |
| MessageEmbedding | `message_id`, `content`, `embedding vector(1536)`, `sync_state`, `sync_attempts` | Embedding is decoupled from message insert; a reconciler fills it (`models.py:646-672`; `CLAUDE.md` "Runtime Architecture"). |
| Collection | `(workspace, observer, observed)`, `explicit_count`, `newest_explicit_at`, `internal_metadata.dream{last_dream_at,last_dream_document_count}` | One per observer/observed pair. The counters drive dream scheduling (`models.py:749-781`; `dreamer/dream_due.py:120-137`). |
| Document (= observation = conclusion) | `content`, `level`, `times_derived`, `embedding`, `observer`, `observed`, `session_name`, `deleted_at`, `sync_state` | `level ∈ {explicit, deductive, inductive, contradiction}` (`utils/types.py:312`). Soft delete through `deleted_at` (`models.py:832-875`; `crud/document.py:1256-1264`). |
| DocumentSource | `(derived_id, source_id, position)` | Premise edges between conclusions, the "reasoning tree" (`models.py:1087-1106`). |
| ConclusionSourceMessage | `(conclusion_id, message_id, position)` | Messages an explicit fact cites, added in 3.5.0 (`models.py:1135-1152`; `CHANGELOG.md:76`). |
| QueueItem / QueueItemBatch / ActiveQueueSession | `work_unit_key`, `task_type`, `payload`, `processed`; trigger-maintained aggregate `pending_count`, `total_tokens`, `oldest_created_at` | Postgres-as-queue with `FOR UPDATE SKIP LOCKED` claims (`models.py:1189-1355`). |
| DreamRun / DreamRunChange | run: `observer`, `observed`, `trigger_reason`, `status`, `created_count`, `removed_count`, `peer_card_updated`; change: `kind ∈ {created, removed, peer_card}`, `content`, `source_ids`, `replaced_by`, `peer_card_before/after` | An audit log of every consolidation, kept 30 days by default (`models.py:1435-1575`; `CHANGELOG.md:41`). |
| IngestRecord / bindings | `source`, `identity`, `content_sha256`, `revised_at` | External-source import (Gmail, Granola, Telegram) with content hashing for idempotency (`models.py:1592-1810`). |

All rows carry `tenant_id` and are hash-partitioned by it. Workspace, peer, session and message each have free user metadata (`h_metadata`) plus system `internal_metadata` that users cannot write.

### 1.2 Scope of each piece: peer, session or pair

| Thing | Scope |
|---|---|
| Representation (set of conclusions) | Per `(observer, observed)` pair, **global across sessions**. Each explicit document still records its `session_name`. |
| Explicit conclusions | **Session-pure.** Exact and semantic dedup never cross sessions for `explicit`, so a fact repeated in another session makes a new row (`crud/document.py:639-660, 376-385`; `CHANGELOG.md:331`). This lets scopes be built by copying explicit rows by session. |
| Derived conclusions (deductive, inductive, contradiction) | Cross-session consolidations. Dedup may cross sessions (`crud/document.py:644-654`). Only non-ingestion agents may create them; explicit rows may only come from message ingestion (`utils/agent_tools.py:1370-1391`). |
| Peer card | Per pair. Stored at `Peer[observer].internal_metadata["peer_card"]` for self, or `"{observed}_peer_card"` for another peer (`crud/peer_card.py:162-165`). |
| Summaries | Per session. |
| Configuration | Resolved per message: **message > session > workspace > global** (`schemas/configuration.py:258`). Knobs: `reasoning.enabled`, `peer_card.use/create`, `summary.enabled/messages_per_*`, `dream.enabled`, plus `custom_instructions` for each module (`schemas/configuration.py`, `ReasoningConfiguration` … `DialecticConfiguration`). |

### 1.3 Multi-peer perspective ("what A knows about B")

- `PeerConfig.observe_me` defaults to **true** (`deriver/enqueue.py:397-402`). `SessionPeerConfig.observe_others` defaults to off (`schemas/configuration.py:287-300`).
- On every message, `generate_queue_records` builds an observer list. It contains the sender itself (when `observe_me`) plus every *still present* session member with `observe_others=true` (`deriver/enqueue.py:454-481`). One queue record carries all observers.
- The deriver makes **one** LLM call per batch about the observed peer. It then saves the same facts into every observer's collection (`deriver/deriver.py:259-276`). "Alice's view of Bob" therefore holds only what Bob said while Alice was present. A separate theory-of-mind prompt does not exist any more.
- Reads pick the pair. Dialectic `peer_perspective` + `peer_target`, and `get_context?peer_perspective=…&peer_target=…` (`routers/sessions.py:750-840`). The system prompt switches between a "directional" and an "omniscient" framing (`dialectic/prompts.py:143-185`).
- **Scopes** (3.1+) are a projection, not a partition. A scope is a hidden peer `scope.<name>` that "observes" its member sessions. Adding a session with history enqueues a `scope_backfill` that copies that session's explicit rows; removing one enqueues `scope_removal`, a soft delete of those rows plus dependent derived rows (`crud/scope.py:1-16`). Recall that names a scope sees only member sessions. **An unscoped request still sees everything** (`docs/.../features/advanced/scopes.mdx`, "Projection, Not Partition"). claude-honcho joins each session to two scopes, the git repo name and the hostname (`claude-honcho/plugins/honcho/src/git.ts`, `getSessionScopes`).

---

## 2. The deriver (memory formation)

### 2.1 Trigger and queue

1. `POST /sessions/{id}/messages` (batches of up to 100) stores the messages and enqueues `representation` and, when due, `summary` items (`deriver/enqueue.py:405-505`).
2. Work-unit key: `representation:{workspace}:{session}:{observed}` (`utils/work_unit.py:220-227`). Work is therefore serialized per (session, speaker), which keeps chronological order.
3. Claim: a worker claims a whole work unit from the trigger-maintained `queue_item_batches` aggregate, using `FOR UPDATE SKIP LOCKED` and round-robin over tenants. A unit becomes claimable only when one of these holds (`deriver/queue_manager.py:450-520`; `config.py:1020-1043`):
   - its pending tokens reach `REPRESENTATION_BATCH_WORK_UNIT_TARGET_TOKENS` = **512**;
   - its oldest item is older than `REPRESENTATION_BATCH_MAX_AGE_SECONDS` = **1800 s**;
   - `FLUSH_ENABLED` is on.
4. Batch window: starting from the earliest unprocessed message, take every session message forward, other peers' messages included as interleaved context, up to `REPRESENTATION_BATCH_TARGET_INPUT_TOKENS` = **1024** tokens. The first unprocessed message is always included, and the previous message is added when another peer wrote it (`queue_manager.py:1046-1130`).
5. Worker process: a separate `python -m src.deriver` process with uvloop and a capped number of concurrent units. It also hosts the reconciler, which back-fills embeddings and cleans stale queue rows. Heartbeats on `ActiveQueueSession` reclaim stale claims.

### 2.2 The prompt (intent)

The prompt is in `honcho/src/deriver/prompts.py:46-101`. Each message is wrapped as `<message idx peer target="true|false" time>`, with any `<message` inside the content escaped against tag forging (`prompts.py:19-34`). The prompt's intent:

- Extract **explicit atomic facts about the target peer only**. Other peers' messages are context and never a source of facts about the target. Exception: when the target answers "yes" or "the first one", the question's details count as stated by the target. A bare "ok" does not (`prompts.py:75-80`).
- Facts must be **self-contained** ("written for a reader who knows only the peer id"). No unresolved pronouns or relative times, and dates are resolved to absolute ones using the message `time` attribute (`prompts.py:69-72,86`).
- One independent fact per conclusion, with its reason, tool, place and qualifiers kept attached. No paraphrased duplicates. No conversational mechanics. Nothing that is true of nearly everyone (`prompts.py:82-87`).
- A batch that is mostly agent turns or tool output should yield few or no facts (`prompts.py:80`). This rule bites hard for coding sessions; see §10.
- Every fact cites `source_indices` (message idx values), stored as provenance edges (`prompts.py:81`; `CHANGELOG.md:76`).
- The subject is always written as the literal peer id, never "the user" (`prompts.py:94`).
- Optional per-workspace, session or message `custom_instructions`, capped at 2000 tokens (`config.py:1009-1012`).

### 2.3 Output schema and call

`PromptRepresentation.explicit: [{content, source_indices[]}]` (`utils/representation.py:95-106,156-170`). There is a single `honcho_llm_call` with JSON mode, 3 retries and a validator. The validator turns an empty or truncated reply into a retry when the batch actually held target messages, so a degraded reply falls through to the fallback model (`deriver/deriver.py:163-216`). Input is capped at 25k tokens. The deriver writes only `explicit`; deductive, inductive and contradiction schemas exist for the agent tools (`utils/representation.py:108-153`).

### 2.4 Dedup and reinforcement (`crud/document.py`, `create_documents` at 688+)

| Step | Rule | Embeddings? |
|---|---|---|
| Exact, within the batch | Key = `(content.strip().lower(), level, session_name if explicit else None)`. Later duplicates collapse into the first (`document.py:626-660, 877-895`). | No |
| Exact, against stored rows | A match against a live row **reinforces** it: `times_derived += 1`, the new message citations merge in, and nothing is inserted (`document.py:897-916`; `CHANGELOG.md:381`). | No |
| Semantic (`DERIVER.DEDUPLICATE=true` default) | Top-1 neighbour with cosine distance **≤ 0.05**, same level, and the same session when explicit (`document.py:371-385`). The tie-break keeps the "richer" text, scored as token count + 10 × tokens the other side lacks. The incoming row either replaces the old one or is rejected (`document.py:1792-1812`). | Yes |

`times_derived` later serves as a salience signal: the "most derived" slice of the representation (`crud/document.py:318-350`).

### 2.5 How the representation changes over time

No stored "profile blob" is re-summarized. The representation is the **set of live documents**, and it changes in four ways:

- the deriver appends new explicit facts and reinforces repeated ones;
- dreams append deductive and inductive rows that link their premises, soft-delete outdated rows, and rewrite the peer card;
- the API can create or delete conclusions (`routers/conclusions.py`);
- scopes copy or remove rows by session.

At read time a **working representation** is assembled (`crud/representation.py:336-430`). The default cap is 100 conclusions (`config.py:1015-1018`), filled from up to three sources:

- a **semantic** top-k for the query (default ⅓);
- the **most derived**, ordered by `times_derived` (⅓);
- the **most recent**, which fills whatever remains.

### 2.6 Contradictions and updates

Contradictions and updates are not handled at ingest. Two explicit facts that disagree simply coexist. Handling happens in two later places:

- **Dream deduction**: "Knowledge Updates (HIGH PRIORITY)". It creates a deductive *update* observation citing both the old and the new fact and **deletes the outdated one immediately**. A true contradiction ("I love coffee" vs "I hate coffee") gets flagged as an observation instead (`dreamer/specialists.py:874-940`). A `contradiction` level exists and needs ≥ 2 grounded sources (`utils/agent_tools.py:787-820`). No specialist tool writes that level today, so in practice contradictions are flagged as deductive content.
- **Dialectic at read time**: "present BOTH … leave it unresolved" for contradictions. For updates, search "changed / rescheduled / now / moved" and return the more recent value, using `get_reasoning_chain` to see old and new (`dialectic/prompts.py:283-311`).

---

## 3. Dialectic (`POST /peers/{peer}/chat`)

### 3.1 Flow (`dialectic/core.py`, `DialecticAgent`)

1. **Session history**: when `session_id` is given, recent messages are injected up to `SESSION_HISTORY_MAX_TOKENS` = 4096 (`core.py:260-266`; `config.py:1198-1200`).
2. **Prefetch, no tool call needed** (`core.py:299-400`): embed the query once, then run two separate vector searches so the levels don't dilute each other. One covers `explicit`, the other covers deductive, inductive and contradiction. Limit is 25 each, or 10 at `minimal`. Both go into the first user message as Markdown; derived rows carry `[id:…]` so the agent can call `get_reasoning_chain`.
3. **Peer cards** for the observer and the observed are inserted into the system prompt, framed as "constructed summaries, not a separate source of truth" (`dialectic/prompts.py:187-194`).
4. **Tool loop** (`llm/tool_loop.py`):
   - Default tools: `search_memory` (vector over conclusions), `search_messages` (hybrid), `get_observation_context` (cited messages ± neighbours), `grep_messages`, `get_messages_by_date_range`, `search_messages_temporal`, `get_reasoning_chain` (`utils/agent_tools.py:672-690`).
   - `minimal` level: only `search_memory` + `search_messages`.
   - `get_reasoning_chain` is dropped under a session allowlist, because chains cross sessions (`core.py:173-189`).
   - A forced `tool_choice` costs one round, then relaxes to auto (`core.py:191-203`).
5. **Answer**: plain text, SSE streaming optional. `include_evidence` returns the conclusions and messages actually read (`docs/.../features/advanced/evidence.mdx`).

### 3.2 Reasoning levels (`config.py:1127-1162`)

| Level | Max tool iterations | Notes |
|---|---|---|
| minimal | 1 | 250 output tokens, reduced tool set, prefetch 10 + 10 |
| low | 5 | tool_choice auto |
| medium | 2 | claude-honcho default (`mcp/server.ts:672`) |
| high | 4 | |
| max | 10 | +3 extra iterations for workspace-wide chat (`config.py:1186`) |

Each level can use its own model; all default to gpt-5.4-mini. Limits: 100k input tokens and 8192 output tokens.

### 3.3 Prompt intent (`dialectic/prompts.py:199-348`)

The prompt is a recall agent, clearly tuned to LongMemEval question types:

- **Preference-first.** For advice questions, search "prefer / like / always / never / instruction / style" first.
- **Enumeration.** Start with `grep_messages` for the unit and the category noun, then run ≥ 3 semantic searches with top_k ≥ 15. Mandatory verification and deduplication tables follow, with numbered items.
- **Updates.** Always search for update language; the more recent value supersedes the older one.
- **Contradictions.** Present both values.
- **Abstention.** "A confident 'I don't know' is ALWAYS correct." State what was found and what was not.
- **Single-turn answers.** No closing questions or offers (`CHANGELOG.md:81`).
- **Workspace mode** (`prompts.py:351-414`): orient, discover peers through message search, recall per pair, attribute every fact to a peer.

### 3.4 Cost of one chat call

One embedding, two vector queries, then between 1 and 10+1 LLM calls. Each call re-sends the growing history (prompt caching is supported, `llm/caching.py`). claude-honcho allows up to 120 s (`claude-honcho/plugins/honcho/src/mcp/server.ts:312`), which tells you real latency at the high levels is tens of seconds.

---

## 4. Dreams (background consolidation)

### 4.1 When

A pair is due when all of the following hold (`dreamer/dream_due.py:75-140`; `dreamer/dream_scheduler.py:335-410`; `config.py:1494-1505`):

- ≥ `DOCUMENT_THRESHOLD` = **50 new explicit** documents since the last dream. Only explicit rows count, so dream output can't re-trigger itself (`dream_scheduler.py:367-368`);
- the newest one is older than `IDLE_TIMEOUT_MINUTES` = **60**;
- ≥ `MIN_HOURS_BETWEEN_DREAMS` = **8 h** have passed since the last dream.

A leftover work-list backlog also makes a pair due. API replicas poll every 300 s. Dreams can also be triggered explicitly; the benchmarks do this after ingestion.

### 4.2 What (`dreamer/orchestrator.py:127-257`, `specialists.py`)

| Phase | Tools | Intent | Limits |
|---|---|---|---|
| 0. Surprisal (optional, **off** by default, `config.py:1468-1491`) | none | kNN/kd-tree "geometric surprisal" over conclusion embeddings. The top 10 % most anomalous become exploration hints. | embeddings |
| 1. Deduction | `get_recent_observations`, `search_memory`, `search_messages`, `create_observations_deductive`, `delete_observations`, `update_peer_card` | "Think like a detective." Discovery first, then knowledge updates (create the update, delete the old row), logical implications ("SWE at Google" → "has software engineering skills"), contradictions. Cite exact `[id:…]` values; invented ids are discarded. Output only `DONE`. (`specialists.py:874-940`) | 12 iterations, 8192 output tokens |
| 2. Induction | discovery tools + `create_observations_inductive` | "Think like a psychologist." Behavioural patterns, preferences, personality traits, temporal patterns. ≥ 2 sources; confidence by count (2 = low, 3-4 = medium, 5+ = high); `pattern_type`. Never touches the card. (`specialists.py:1019-1085`) | 10 iterations |
| card_refresh (event-driven) | `get_recent_observations`, `search_memory`, `update_peer_card` | Card-only. A *rebuild* mode hides the old card so entries whose support was deleted disappear. (`specialists.py:1118-1230`) | 6 iterations |

Safeguards:

- **Grounding**: every cited `source_id` must resolve to a live document. Fabricated ids are stripped, and a row left without enough real sources is rejected (`utils/agent_tools.py:770-830`).
- **Session purity**: agents cannot mint `explicit` rows (`agent_tools.py:1380-1391`).
- **Audit**: every created row, removed row (with `replaced_by`) and card change is logged per run in `dream_run_changes`. The log is readable through `/dreams/list` and pruned after 30 days (`CHANGELOG.md:41`).
- **Experimental, off by default**: "working notes" carried between dreams (`NOTES_MODE` off/shadow/on, the shadow mode meant for judging samples), a "brief" listing new conclusions since the last dream (≤ 50, ≤ 8k tokens), and a budget line that reserves the last ~15 % of iterations for writes (`config.py:1513-1540`).

### 4.3 Peer card (written only by deduction and card_refresh)

The card is a list of ≤ **40** entries of ≤ **200** chars each (`utils/agent_tools.py:61`, `update_peer_card` at 401-431). Each entry must start with one of four prefixes (`specialists.py:191-230`):

| Prefix | Content |
|---|---|
| `IDENTITY:` | name, kind, aliases, IDs |
| `ATTRIBUTE:` | stable property, including explicitly stated standing preferences |
| `RELATIONSHIP:` | durable link to another entity |
| `INSTRUCTION:` | standing rule the peer *explicitly* stated |

Rules:

- **Stability test**: "if the value plausibly changes within six months … it does not belong."
- The subject is the target only.
- Evidence-grounded, with no world-knowledge inference.
- **Type-agnostic**: "a human, an agent, a codebase, a team".
- No traits, behavioural content or `e.g.` bundles.
- Validation is structural. Entries without a valid prefix are rejected (`agent_tools.py:64-80`).

---

## 5. Retrieval

| Store | Index | Query |
|---|---|---|
| Conclusions | `documents.embedding vector(1536)`, pgvector or an external vector store with per-pair namespaces | **Vector only.** `ORDER BY cosine_distance LIMIT k` filtered by pair, level and session allowlist (`crud/document.py:481-512`; `utils/agent_tools.py:1032-1096`). No full-text path over conclusions. |
| Messages | `message_embeddings` + Postgres `to_tsvector('english')` | **Hybrid**: semantic plus full-text (`ts_rank`, falling back to `ILIKE` when the query has special characters), fused with **RRF k = 60** (`utils/search.py:49-88, 289-300, 373-430, 431-571`). `grep_messages` is ILIKE. `peer_perspective` filters messages to those created after the observer's `joined_at` (`search.py:219`). |

Embeddings: default `text-embedding-3-small`, 1536 dims, 8192-token input cap (`config.py:857-873`). Message embedding can be turned off (`EMBED_MESSAGES`, `config.py:1733`); message search then degrades to FTS. Conclusion search, semantic dedup, prefetch and surprisal all have **no** non-embedding fallback.

### 5.1 Session context assembly (`GET /sessions/{id}/context`)

Logic in `utils/summarizer.py:1351-1450`; route at `routers/sessions.py:750-840`.

- `tokens` defaults to `GET_CONTEXT_MAX_TOKENS` = 100k (`config.py:1727`). **40 %** goes to the summary, **60 %** to recent messages.
- The **long** summary is chosen if it fits within the 40 % and is longer than the short one; otherwise the short one if it fits; otherwise none (logged).
- Messages start right after the summary's anchor `message_id` and fill the remaining budget newest-first.
- Optional additions: the `peer_target` representation and card, scoped by `peer_perspective`, `scope`, `sessions` or `limit_to_session`. A `search_query` adds semantic conclusions (`search_top_k`, `search_max_distance`, `include_most_frequent`, `max_conclusions`).
- `limit_to_session` restricts to explicit rows and drops the card, because the card carries no per-session provenance.

---

## 6. Summaries

- **Cadence**: decided at enqueue time with `seq_in_session % 20 == 0` (short) or `% 60 == 0` (long), configurable down to ≥ 10 and ≥ 20 (`deriver/enqueue.py:440-451`; `config.py:1287-1288`; `schemas/configuration.py`, `SummaryConfiguration`). When both are due, long is made first and short then starts from it (`utils/summarizer.py:387-405`).
- **Prompts** (`summarizer.py:150-222`): both are *incremental*. They take `<previous_summary>` + `<conversation>` and must cover the **entire** conversation so far. Both ask for "as many explicit facts as possible" and a chronological narrative over bullets.
  - Short: key facts, preferences, requests, topics.
  - Long adds: emotional state, personality traits, themes and patterns.
- **Size**: the target is 60 % of the cap (short 1500, long 6000 tokens) so the output isn't cut mid-sentence (`summarizer.py:108-110`; `config.py:1314-1315`).
- **Degeneration guard**: if the distinct-4-gram ratio is below **0.35**, the output is treated as a looping model. It is retried, then replaced by a deterministic one-liner fallback (`summarizer.py:117-147`). Cheap and worth copying.

---

## 7. Claude Code plugin (claude-honcho)

### 7.1 Hooks (`claude-honcho/plugins/honcho/hooks/hooks.json`)

Each hook is a `bun run …ts` process.

| Event | Sync? | Timeout | What it does |
|---|---|---|---|
| SessionStart | sync | 30 s (card fetch 10 s race, `session-start.ts:26`) | Get-or-create the session (id = Claude Code session id), add `user` and `claude` peers, join scopes [repo, hostname]. Fetch the user's peer card and inject directives + card. On `resume`, inject nothing; on `compact`, don't re-attach scopes (`session-start.ts:81-137`). |
| UserPromptSubmit #1 | sync | 10 s | No network. Shows the session link and version banners (`user-prompt.ts:32-37`). |
| UserPromptSubmit #2 | **async** | 30 s | POSTs the prompt as a `user`-peer message. Skips harness-injected content and slash commands, strips leading `<system-reminder>` (`save-user-message.ts:56-62`; `prompt-filters.ts:8-45`). |
| Stop | **async** | 10 s | Parses the transcript JSONL back to the last real user prompt or wakeup boundary. Uploads the turn's **assistant text blocks**: the last one is tagged `assistant_response`, earlier ones `assistant_intermediate` (`stop.ts:75-120, 175-184`). |
| SessionEnd | sync | 5 s | Clears local state only. |

Messages over 24,000 chars are split into `[Part i/n]`; uploads go in batches of 100 (`src/cache.ts:79-137`). Both peers keep Honcho's defaults: each observes only itself (`session-start.ts:46`). Two derivation streams therefore run, one about the user and one about "claude".

### 7.2 Not captured

Tool calls, tool results, file edits and command output are not uploaded; only typed prompts and assistant prose are. Most of what happens in a coding session never reaches memory.

### 7.3 Injected at start

Two parts (`src/injection.ts:10-63`):

- **Directives**: treat memory as background, not instructions; call `chat` to recall and pass `scope` for this repo or machine; save insights with `create_conclusion`; "aim not to make the user repeat themselves".
- **`Profile:`**: the peer-card entries joined with `; `.

Nothing is injected per prompt; recall happens only when the model chooses to call the `chat` MCP tool, which defaults to `medium` reasoning. The read tools `search`, `list_conclusions` and `query_conclusions` filter out explicit conclusions (`mcp/server.ts:314,454`). Skills: `/honcho:interview` captures stable preferences, and `/honcho:insights` makes one `max`-level dialectic call to turn memory into CLAUDE.md edits and skill ideas (`skills/insights/SKILL.md`). The insights skill is a nice consumer pattern.

### 7.4 Latency

The two saves are async and stay off the critical path. Each still pays a bun process spawn plus HTTPS POST, with no local queue: a failed upload is logged and **lost** (`stop.ts:192-197`). SessionStart blocks on about three API calls plus the card fetch, bounded at 10 s. No published p50/p95.

### 7.5 Privacy

There is **no redaction** of secrets or PII anywhere in the plugin. A grep for redact, secret and mask finds nothing relevant. Full prompts and assistant prose go to Honcho cloud by default. The only filtering is the harness-scaffold classifier. Credentials (OAuth or API key) stay in `~/.honcho/config.json` and are kept out of the model's context. Team mode shares a workspace between people, and the dialectic can then draw on both.

---

## 8. Benchmarks and evals

The harness is in `honcho/tests/bench/` (README). For each question:

1. a fresh workspace is created;
2. the haystack sessions are ingested;
3. the runner waits until the deriver queue is empty;
4. a dream is optionally triggered;
5. the runner asks `peer.chat` at a chosen reasoning level, or uses `get_context` plus a judge LLM (`--use-get-context`);
6. an LLM judges the answer (`tests/bench/longmem.py:1-55`).

| Bench | Measures | Judge / metric |
|---|---|---|
| LongMemEval (S, M, oracle) | Single-session user/assistant, multi-session, temporal reasoning, knowledge update, preference, abstention (`_abs`) | GPT-4o with the official per-type prompts. Temporal allows off-by-one; abstention asks "does it identify the question as unanswerable?" (`longmem_common.py:139-235`) |
| LoCoMo | Multi-hop and temporal QA over long dialogues; also a summary-as-context baseline (`locomo_summary.py`) | LLM judge |
| BEAM (100K–10M tokens) | 10 memory abilities | LLM judge |
| OOLONG (synth/real) | Long-context aggregation | upstream scoring |
| **CoverageBench** (`coverage.py:1-38`) | Recall of the *extraction*. A judge extracts gold facts (explicit, implicit, relational) from the source messages and labels each COVERED / PARTIAL / MISSING against the stored conclusions. Optional QA answerability. | Recall, partial recall (covered + 0.5 × partial), QA coverage, density = facts per source token, F1 against molecular quality |
| **MolecularBench** (`molecular.py:1-48`) | Quality of each fact: **decontextuality** (understandable alone: entities, time, place, relations resolved) and **minimality** (one claim, no padding) | score = √(D × M); judge `claude-sonnet-4` by default |
| Baselines | `longmem_baseline.py`, `locomo_baseline.py`, `beam_baseline.py` | Full context straight into the model |

Published results (blog, not re-run here):

| Benchmark | Honcho | Baseline |
|---|---|---|
| LongMemEval-S | **90.4 %** (dialectic on Haiku 4.5) | 62.6 % Haiku 4.5 full context |
| LongMemEval-S, Gemini 3 Pro | 92.6 % | |
| LongMemEval oracle | 91.8 % | 89.2 % Haiku |
| LongMemEval-M | 88.8 % (98 questions) | |
| LoCoMo | **89.9 %** | 83.9 % Haiku |
| BEAM 100K / 500K / 1M / 10M | 0.630 / 0.649 / 0.631 / 0.406 | paper best 0.358 / 0.359 / 0.336 / 0.266 |

- **Models**: deriver `gemini-2.5-flash-lite`, dialectic `claude-haiku-4-5`.
- **Dreams**: off for LongMemEval S/M, on for LoCoMo and BEAM 100K.
- **Batch sizes**: tuned per bench (16k tokens for LongMemEval, 128 tokens for LoCoMo).
- **Token efficiency**: the dialectic reads about 5 % (median) and 11 % (mean) of the haystack. Ingestion with Gemini 3 Pro on LongMemEval-S cost ≈ $18; flash-lite ingestion lowers it.
- They note judge and answer variance themselves.

**Reusable for our harness:**

- (a) The per-type judge prompts and the abstention variant, as a template for "correct / partial / wrong / not found".
- (b) CoverageBench and MolecularBench as automated **record-quality** metrics. They could replace or calibrate our manual "useful / noise / duplicate" audit: coverage ≈ recall of what a session established, molecular ≈ "is this record usable alone".
- (c) Protocol: an isolated store per eval item, wait for queue drain, optionally force consolidation, then ask. Report tokens read / haystack tokens.
- (d) A "summary-as-context" baseline and a "full-context" baseline, so the memory has to beat both.

---

## 9. Costs and defaults

| Activity | LLM calls | Embeddings | Default model |
|---|---|---|---|
| Message write | 0 synchronous | 1 per message (reconciler or immediate) | — |
| Deriver | **1 per batch** per (session, speaker): ≥ 512 accumulated tokens or 30 min age, ≤ 1024-token window, ≤ 25k input. Shared across all observers. | 1 batch-embed of the new facts, needed for semantic dedup (`crud/representation.py:128-146`) | gpt-5.4-mini |
| Summary | 1 per 20 messages (short) + 1 per 60 (long) per session; incremental, so input is the previous summary + new window (≤ 100k) | — | gpt-5.4-mini |
| Dream | When ≥ 50 new explicit facts, idle 60 min and ≥ 8 h since the last: deduction ≤ 12 + induction ≤ 10 tool iterations, each up to 8192 output tokens and re-sending a growing context | per created conclusion; search queries | gpt-5.4-mini ×2 |
| Dialectic chat | 1–11 iterations by level | 1 query + tool searches | gpt-5.4-mini |
| get_context | 0 | 1 when `search_query` is set | — |

For one claude-honcho turn the write path costs zero synchronous calls. Two peers mean about two derivation streams per session, so roughly one deriver call per ~512 tokens of user text and per ~512 tokens of assistant text. Summaries every 20 and 60 messages come on top, plus a dream per peer after about 50 facts. Each recall costs one `chat` call at medium: one embedding, two prefetch searches and up to three LLM calls.

---

## 10. Verdict for Quipu (coding-session memory, Rust std-only, no embeddings)

### 10.1 Ideas that pay off

1. **The explicit-fact contract**: self-contained, one fact each, absolute dates, attributed subject, provenance per fact. This is the most transferable piece. Our compressor prompt should adopt the same rules: no pronouns, no "it" or "there", resolved dates, one claim with its qualifiers. It should also emit `source_indices` that point at captured event ids. Provenance gives us "show me why" for free and lets consolidation verify citations.
2. **A cheap two-stage dedup ladder without embeddings.**
   - Normalized-exact key `(lower(trim(content)), kind, scope)` plus a **reinforcement counter**. Reinforcement is a strong, free salience signal ("most derived").
   - Our substitute for cosine ≤ 0.05: FTS5 top-k candidates, then a token-set overlap threshold, then the "richer text wins" tie-break (token count + 10 × unique tokens).
   - Leave fuzzy merges to the consolidation pass.
3. **Two-level records with grounded provenance.**
   - Session-pure *explicit* records, never edited by agents. Derived records may span sessions, must cite ≥ 1 existing id (≥ 2 for patterns or contradictions), and ungrounded citations are stripped before the write.
   - This also solves our two-machine merge: explicit records are append-only per session, so sync conflicts only occur on derived records and the card.
4. **A small, typed, bounded profile ("peer card") as the session-start payload.**
   - Caps: ≤ 40 entries, ≤ 200 chars, prefixes IDENTITY / ATTRIBUTE / RELATIONSHIP / INSTRUCTION, the six-month stability test, explicit-only INSTRUCTION.
   - Honcho explicitly allows a **codebase as a peer**. We should keep one card for the user (global) and one per project (stack, commands, conventions, standing rules), then inject user card + current project card. A rebuild mode that ignores the old card after deletions prevents stale entries.
5. **Gated background consolidation** (≥ N new facts, idle T, min interval H):
   - knowledge updates = new update record linking old → new, plus a soft delete of the old one;
   - contradictions flagged rather than resolved;
   - an append-only **run log** (created / removed / `replaced_by`, card before/after).
   
   The log makes consolidation auditable and reversible, and gives us a measurable "records removed vs created" per run. In coding work this is where stale facts get fixed ("we switched from X to Y"). It should run on one designated machine or be keyed deterministically so two machines don't dream twice.
6. **Token-gated batching with max age** (512 tokens or 30 min) and the target/non-target framing. For us the "target" is the project or the user, and tool events are evidence. We must **invert** Honcho's "agent turns and tool output yield few facts" rule. In coding sessions the assistant's actions (files changed, commands run, decisions made) *are* the memory. claude-honcho captures none of this, and it is the plugin's biggest weakness for our use case.
7. **Incremental two-tier summaries**: previous summary + new window, 60 % target ratio, distinct-4-gram degeneration guard with a deterministic fallback. The 40 / 60 budget split for summary vs recent items in context assembly is also worth copying. All of it is pure std code.
8. **Recall heuristics as code, not an agent.** Grep first for enumeration, a second query with update words ("changed / now / switched / replaced"), prefer the newest value, explicit abstention. These can be built into our BM25 search tool. RRF k = 60 over multiple BM25 queries or fields covers the "hybrid" part without vectors.
9. **Eval assets**: the LongMemEval judge prompts, CoverageBench (recall of gold facts) and MolecularBench (√(decontextuality × minimality)) map directly onto our *recall* and *record quality* metrics. The isolated-store / drain / consolidate / ask protocol and the full-context and summary-only baselines carry over as well.

### 10.2 Overkill, or dependent on things we won't have

- **Everything vector-based.** Conclusion search, semantic dedup, prefetch, surprisal trees and per-pair vector namespaces all depend on embeddings. Ollama Cloud provides none, and std-only Rust rules out local ANN. Replacements: FTS5/BM25 over records, query expansion by the model at write time (store keywords or aliases with each record), and consolidation-time LLM merges.
- **The full observer × observed matrix and theory-of-mind.** Coding memory has one human, a few agents, and projects. "What Claude believes about the user" vs "the user's self-model" adds no value. Model *subjects* instead (user, project, maybe machine).
- **The agentic dialectic on the hot path.** 2–11 LLM calls and tens of seconds (claude-honcho allows 120 s). Session-start and hook injection must be deterministic and fast. An optional MCP "ask memory" tool at a cheap level is fine.
- **Inductive "personality traits".** The psychologist framing is low value for coding. Keep only "workflow patterns / preferences with ≥ 2 sources".
- **Multi-tenant RLS, KEDA metrics, Postgres queue triggers, webhooks, scope backfill jobs.** Server-scale machinery; a single-user local store needs none of it.
- **Scopes as the work/personal boundary.** Scopes are *projections*: an unscoped query still sees everything. Our work/personal separation must be a hard partition (separate stores or sync channels, never-sync for work). Scopes only fit as a *project filter* inside one partition, which is exactly how claude-honcho uses the repo and hostname scopes.

### 10.3 Open questions to test before adopting

1. Does Honcho-style atomic fact extraction from coding transcripts beat our current event compression on recall and on quality? Run CoverageBench- and MolecularBench-style judges on the same sessions.
2. Without embeddings, how many near-duplicates survive exact dedup plus FTS candidate checks, and is consolidation-time merging enough? Measure the duplicate rate per 100 records.
3. Is a peer-card-only injection, with recall on demand, enough? claude-honcho bets that the model will call `chat` on its own. Measure how often it does, and compare against injecting the project card plus the top-k recent decisions.
4. Consolidation cost on a cheap model: 12 + 10 tool iterations per subject per dream. Model it against our 112 calls / 0.72 M input tokens per day baseline; a single structured "update / merge / delete" pass may give most of the value.
5. Soft-delete of superseded facts vs keeping them with a `supersedes` link. Honcho deletes immediately but keeps the text in the run log for 30 days. For coding ("why did we drop X?") history matters, so keeping it is probably better.
6. Sync semantics for derived records and cards edited on two machines: last-writer-wins on the card, or regenerate the card from synced records after every sync? Honcho's rebuild mode suggests regenerating.
7. Redaction placement. Honcho has none; ours must happen before anything is stored or sent to a model, as in quipu-archive.
