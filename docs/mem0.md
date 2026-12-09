# mem0 (Mem0 AI): research notes for Quipu memory

Sources read (code first, docs second):

- `mem0/`: https://github.com/mem0ai/mem0 at `f93aba4` (2026-11-23), Python package `mem0ai` 2.2.1 (`pyproject.toml:7`). Apache-2.0. The repository also holds a TypeScript SDK (`mem0-ts/`), a self-hosted REST server (`server/`), a CLI and the agent plugins (`integrations/`).
- `bench/`: https://github.com/mem0ai/memory-benchmarks at `4b61c5d` (2026-05-13). It is the `evaluation` submodule of the main repository (`.gitmodules`; the gitlink points at exactly this commit). Cited below as `bench/path:line`.
- Paper: Chhikara et al., "Mem0: Building Production-Ready AI Agents with Scalable Long-Term Memory", arXiv 2504.19413, read through the arXiv HTML page. Repo docs under `docs/`.

Citations are `path:line` against those commits. Nothing from either repository was installed or run; the result files in `bench/results/` were only parsed as JSON and recounted.

**Docs drift warning. There are three different mem0s, and most public descriptions mix them.**

1. **The paper's mem0 (April 2025)**: extract facts, then for each fact decide ADD / UPDATE / DELETE / NOOP against similar memories, plus an optional Neo4j graph variant (Mem0ᵍ). This is what most articles describe.
2. **The open-source mem0 today (v3 pipeline, SDK 2.x)**: a single ADD-only extraction call. There is **no UPDATE, no DELETE, no NOOP decision and no graph store** in the code. The old decision prompt is still in the file (`mem0/configs/prompts.py:176-324, 406-463`) but nothing imports it: a grep for `get_update_memory_messages` and `DEFAULT_UPDATE_MEMORY_PROMPT` finds only their definitions. `mem0/CLAUDE.md` still lists a `graphs/` directory with four providers; that directory does not exist. The migration guide says it plainly: `add()` "Returns `ADD` only", graph memory "Removed" (`docs/migration/oss-v2-to-v3.mdx`, breaking-changes table).
3. **The hosted Platform**: closed source. Supersede, merge, synthesis ("Dream"), temporal reasoning, decay, categories and the built-in graph live there and are documented only (`docs/platform/features/*.mdx`). The OSS SDK refuses the matching parameters (`mem0/memory/main.py:461-471, 817-818, 1446-1447`). The headline benchmark numbers are Platform numbers.

Trust the code. Where this note describes Platform behaviour it says "docs only".

---

## 0. One-paragraph model

A **memory** is one short text (a "contextually rich" fact of 15–80 words) stored as a vector-store point with a payload. `add(messages)` embeds the incoming messages, pulls the 10 most similar existing memories and the last 10 messages of the same scope, and makes **one LLM call** that returns new facts only. Each fact is embedded, exact-hash-deduplicated against those 10, inserted, logged to a SQLite history table, and linked to **entities** found by spaCy (a second vector collection of entity → memory ids). `search(query)` embeds the query, takes the top `max(4k, 60)` semantic neighbours, and re-scores them with an additive formula: semantic + sigmoid-normalized BM25 + entity boost. Nothing is ever updated or deleted by the pipeline; contradictions coexist. Everything depends on an embedding model.

---

## 1. Data model

### 1.1 What is stored

| Thing | Where | Fields | Source |
|---|---|---|---|
| Memory | Vector store point (default Qdrant, embedded, path `/tmp/qdrant`) | id = random UUID4; vector; payload: `data` (the text), `text_lemmatized`, `hash` (MD5 of the text), `created_at`, `updated_at`, `user_id` / `agent_id` / `run_id`, `attributed_to` (`user` or `assistant`), optional `actor_id`, `role`, `expiration_date`, `memory_type`, plus free caller metadata | `mem0/memory/main.py:1028-1041, 1975-1994`; `mem0/vector_stores/configs.py:9, 65` |
| Entity | A second collection `<collection>_entities` | id UUID4; vector of the entity text; payload: `data`, `entity_type` (PROPER / QUOTED / TOPIC / IDENTIFIER), `linked_memory_ids[]`, scope ids | `main.py:422-424, 558-580, 1186-1191`; `mem0/utils/entity_extraction.py:1-16` |
| History | SQLite `history` (default `~/.mem0/history.db`) | `id, memory_id, old_memory, new_memory, event, created_at, updated_at, is_deleted, actor_id, role` | `mem0/memory/storage.py:108-121`; `mem0/configs/base.py:13, 42-45` |
| Rolling messages | SQLite `messages` | `id, session_scope, role, content, name, created_at`; only the **last 10 per scope** are kept, the rest are deleted on every save | `storage.py:134-143, 279-291` |

The returned item (`MemoryItem`) is `id, memory, hash, metadata, score, created_at, updated_at` (`configs/base.py:16-26`).

### 1.2 Scoping

- Three ids: `user_id`, `agent_id`, `run_id`. At least one is required on every call (`main.py:391-397`). They are plain payload fields and query filters; a scope is a **filter, not a partition** (`main.py:376-389`). `app_id` exists only on the Platform (the plugin sends it, §7).
- Caller metadata cannot smuggle an identity key: they are stripped before storage (`main.py:360-365`, with a reference to their issue #6655). Identity is immutable on update (`main.py:2073-2074`).
- The "session scope" for the rolling message window is the sorted, escaped concatenation of whichever ids were passed (`main.py:412-419`).
- `add()` takes the ids as top-level arguments; `search()` and `get_all()` take them only inside `filters` and raise otherwise (`main.py:799-802, 1449-1475`).
- Filters support `eq, ne, in, nin, gt, gte, lt, lte, contains, icontains`, wildcard and `AND / OR / NOT` (`main.py:1416-1430`); how well each vector store honours them was not checked.

### 1.3 History

The history table is an audit log, not a version chain that search understands. The pipeline writes only `ADD` rows (`main.py:1079-1098`). `UPDATE` and `DELETE` rows appear only when the caller invokes `update()` or `delete()` by id (`main.py:2096-2105, 2128-2138`). An update overwrites the point in place and keeps the old text only in `history.old_memory`; a delete removes the point. There is no `supersedes` link, no tombstone in the vector store and no way for search to return "this replaced that".

---

## 2. The write path: `add()`

### 2.1 Two modes

- `infer=False`: every non-system message is embedded and stored verbatim as a memory, one embedding call each, no model call (`main.py:882-916`).
- `infer=True` (default): the "V3 phased batch pipeline" (`main.py:918-1220`), described below.

### 2.2 The pipeline, step by step

| Phase | What happens | Calls | Source |
|---|---|---|---|
| 0 | Load the last 10 stored messages of this scope; flatten the new messages to text | SQLite | `main.py:921-923` |
| 1 | Embed the **whole incoming message text** once and fetch the top 10 existing memories in scope | 1 embedding, 1 vector search | `main.py:926-933` |
| — | Existing memories are shown to the model under ids `"0".."9"`; the id → UUID map is built and then **never used** | — | `main.py:935-940` |
| 2 | One LLM call in JSON mode: system = the additive extraction prompt (+ an agent-perspective suffix when only `agent_id` is set), user = the assembled sections | **1 LLM call** | `main.py:943-971` |
| — | Parse; an empty or unparseable reply is treated as "nothing extracted" and returns `[]`; an LLM *exception* is re-raised so the caller can tell the two apart | — | `main.py:973-991` |
| 3 | Batch-embed all extracted texts | 1 embedding batch | `main.py:993-1005` |
| 4–5 | MD5 of each text; drop it if the hash equals one of the **10 retrieved** memories or an earlier one in this batch; lemmatize for BM25 | spaCy | `main.py:1009-1039` |
| 6 | Batch insert; write `ADD` history rows | 1 store write | `main.py:1047-1098` |
| 7 | Entity extraction over the new texts, batch-embed unique entities, match each against existing entities (exact normalized text, else cosine ≥ 0.95), then append the memory ids or insert a new entity | 1 embedding batch, 1 list of up to 10,000 entities, 1 batch search | `main.py:1100-1204, 586-603, 621` |
| 8 | Save the messages into the rolling window; return `[{id, memory, event: "ADD"}]` | SQLite | `main.py:1207-1212` |

### 2.3 The extraction prompt (intent)

`mem0/configs/prompts.py:468-944`, about 480 lines with twelve worked examples. What it asks for:

- **ADD is the only operation.** Extract from both user and assistant turns; assistant content is framed as "User was recommended X" (`prompts.py:472-488`).
- **"Contextually rich, not atomic"**: one memory carries the fact *and* its context, 15–80 words (up to 100), one or two sentences (`prompts.py:607-632`). This is the opposite of Honcho's one-atomic-fact rule (honcho.md §2.2).
- **Transitions must be written into the new fact**: when something changes, the memory must state the new state *and what it replaced* ("switched from … to … after …"); a bare new state is called an error. Temporary or trial changes must say so (`prompts.py:612-620`). This is how an ADD-only store survives contradictions: the newest record is self-describing.
- **Self-contained and dated**: pronouns replaced; every relative date resolved against an *Observation Date* that is distinct from the current date (`prompts.py:524-540, 628-635`).
- **Specifics survive**: proper nouns, titles, numbers, qualifiers and quoted identifiers must not be generalized, because "users search by name" (`prompts.py:640-666`).
- **No meta-extraction**: record the content of what was shared, never "User asked for X" or "Assistant created Y" (`prompts.py:684-688`).
- **No echo, no within-reply duplicates, no contamination** of a new fact with details from existing memories (`prompts.py:682-689`).
- **Recall bias**: "When in doubt, extract"; a conversation of 10+ messages "should typically" give 5–15 memories and fewer than 3 means re-read (`prompts.py:578, 907-915`). The prompt is tuned for benchmark recall on personal chat, not for low noise.
- **Linking**: each new memory may list `linked_memory_ids` of related existing memories: same entity, updated preference, continuation, contradiction (`prompts.py:692-701`).

Output schema: `{"memory": [{"id", "text", "attributed_to", "linked_memory_ids"?}]}` (`prompts.py:918-942`).

### 2.4 What the OSS code does not wire up

Each of these is in the prompt but dead in the OSS call (the file header says the prompt was "Ported from platform", `prompts.py:466-467`):

- `linked_memory_ids` from the model's reply is **never read**. Every occurrence of that name in `main.py` is the entity store's payload field (grep; `main.py:626-641, 1171-1189, 1811`). Memory-to-memory links do not exist in OSS.
- The prompt says existing memories carry UUIDs to be echoed back; the code passes `"0".."9"` and discards the mapping (`main.py:935-940`).
- `Summary` and `Recently Extracted Memories` are never supplied: the builder is called with existing memories, new messages, last messages and custom instructions only (`main.py:950-955`; signature at `prompts.py:1016-1027`).
- `Observation Date`: `add(timestamp=…)` raises "Platform-only" (`main.py:817-818`), so the builder falls back to **today** (`prompts.py:1007-1013`). Replaying an old conversation through OSS resolves "yesterday" against the replay date.
- Past messages are cut to 300 characters each in the prompt (`prompts.py:965-992`).

### 2.5 Conflicting facts

- **OSS: nothing happens.** Both facts are stored. Deduplication is the model's own judgement over the 10 nearest memories plus an exact MD5 match against those same 10 (`main.py:1009-1026`), not against the store. A duplicate whose neighbour was not in the top 10, or a restatement in other words, is stored again. Search returns old and new together with nothing but `created_at` to tell them apart.
- **Paper (historical)**: per fact, an LLM tool call chooses ADD / UPDATE (replace if the new fact has more information) / DELETE (contradiction) / NOOP against the top `s = 10` similar memories, with `m = 10` previous messages and a conversation summary as context. The legacy prompt in the repo matches that description and returns `{memory: [{id, text, event, old_memory?}]}` (`prompts.py:176-324, 406-463`). Not executed today.
- **Platform (docs only, `docs/platform/features/dream.mdx:19-74`)**: "Supersede" marks an older contradicted memory as superseded and links it to the newer one; it is **kept, returned by default with a badge, and hidden only with `latest_only=true`**. "Merge" folds a barer duplicate into a richer one, hidden by default, shown with `include_merged=true`. "Synthesis" writes pattern memories that cite their sources. "Nothing Dream does is destructive." No code for any of this is in the repository, so how the supersede decision is made (model, threshold, cost) could not be verified.

So mem0 went from destructive UPDATE/DELETE (paper) to ADD-only, and then re-added non-destructive supersede and merge on the Platform. That is the same place Quipu's design already stands (DESIGN.md §1.3 "History").

---

## 3. Graph memory

- **OSS now**: no graph. What the docs call "built-in graph memory" (`docs/changelog/highlights.mdx:236`) is the **entity store** of §1.1: a flat inverted index entity → memory ids, with no relations and no traversal.
  - Entities come from spaCy, not from a model: NER labels, capitalized name sequences, quoted text, noun-compound "topic phrases", and dotted technical identifiers matched by one regular expression (`mem0/utils/entity_extraction.py:404-405, 528-541, 731-748`).
  - An entity is reused when its normalized text matches exactly or its embedding is ≥ 0.95 cosine to an existing one (`main.py:1164-1167`).
  - Cost: no LLM call; one embedding batch per `add`, plus a listing of up to 10,000 entities of the scope on every `add` to find exact matches (`main.py:586-603, 1148`). That listing is linear in the number of entities.
  - On update or delete of a memory every entity of the scope is listed and rewritten (`main.py:652-705`).
- **Paper's Mem0ᵍ (not in the repo)**: an LLM extracts entities and types, a second LLM call generates `(source, relation, destination)` triplets, nodes are matched by embedding similarity, an LLM "update resolver" marks conflicting edges invalid rather than deleting them, storage is Neo4j, retrieval is entity-centric expansion plus triplet-embedding search. Reported cost: about 14k stored tokens per conversation against 7k for plain mem0, search p95 0.657 s against 0.200 s, for +1.56 points overall (68.44 vs 66.88) and a *loss* on multi-hop (47.19 vs 51.15). Numbers from the paper, not reproduced.
- The migration guide confirms external graph stores were removed from OSS and moved to the Platform (`docs/migration/oss-v2-to-v3.mdx`).

---

## 4. Retrieval

### 4.1 Pipeline (`main.py:1642-1745`)

1. Lemmatize the query for BM25 and extract its entities with spaCy (`main.py:1648-1649`).
2. Embed the query (`main.py:1652`).
3. Semantic search, over-fetching `max(top_k × 4, 60)` (`main.py:1655-1658`).
4. Keyword search with the lemmatized query, same limit, **if the store implements it** (`main.py:1661-1663`). 16 of the 28 stores define `keyword_search`; the base class returns nothing (`mem0/vector_stores/base.py:72`). For the default Qdrant it is a BM25 **sparse vector** produced by `fastembed`'s `Qdrant/bm25` model, silently disabled when `fastembed` is missing or the collection predates v3 (`mem0/vector_stores/qdrant.py:110-126, 160-165, 471-501`).
5. Raw BM25 scores are squashed by a logistic with a midpoint and steepness chosen by query length: ≤ 3 terms (5.0, 0.7) … > 15 terms (12.0, 0.5) (`mem0/utils/scoring.py:16-54`).
6. Entity boost (§4.2).
7. **Candidates are built from the semantic results only** (`main.py:1680-1691`). A memory that BM25 finds but the vector search does not is never returned.
8. Score: `min((semantic + bm25 + entity) / max_possible, 1)`, where `max_possible` is 1 + 1 (if any BM25 score exists) + 0.5 (if any entity boost exists). The `threshold` (default 0.1) gates the **semantic** score before combining (`scoring.py:94-119`).
9. Expired memories are dropped unless `show_expired` (`main.py:1684`).
10. Optional rerank, off by default (`main.py:1400, 1514-1519`).

So "hybrid" here means a lexical *re-rank of semantic candidates*, not a lexical retrieval path. This is the central fact for Quipu: **mem0 has no retrieval that works without embeddings**. With `[nlp]` and `fastembed` absent it degrades to semantic-only (`main.py:543-550`; `mem0/utils/lemmatization.py:28-32`); with the embedder absent nothing works, including `add` (`main.py:927`).

### 4.2 Entity boost (`main.py:1747-1827`)

Up to 8 query entities are batch-embedded and each is searched in the entity collection (top 500, 4 threads). For every entity match with similarity ≥ 0.5, each linked memory gets `similarity × 0.5 × 1 / (1 + 0.001 × (n − 1)²)`, where `n` is the number of memories linked to that entity; a memory keeps its maximum boost. The last factor damps hub entities: an entity linked to 30 memories boosts each by about half as much as one linked to a single memory.

### 4.3 What an agent receives

`{"results": [ … ]}`, each item: `id`, `memory`, `hash`, `score` (0–1), `created_at`, `updated_at`, the promoted fields `user_id`, `agent_id`, `run_id`, `actor_id`, `role`, `attributed_to`, `expiration_date` when present, remaining payload under `metadata`, and with `explain=True` a `score_details` object holding the three components (`main.py:1703-1745`; `scoring.py:126-135`). Defaults: `top_k = 20`, `threshold = 0.1`, `rerank = False` (`main.py:1397-1400`). There is no preview/full split, no "how it matched" label, no staleness marker. `chat()` is `NotImplementedError` (`main.py:2191-2192`).

### 4.4 Rerankers

Five: Cohere, HuggingFace, sentence-transformers, Zero Entropy and an LLM reranker (`mem0/reranker/`). The LLM one makes **one model call per candidate document** (`mem0/reranker/llm_reranker.py:107-137`), so 20 results cost 20 calls.

### 4.5 Language

Lemmatization and entity extraction load spaCy's **English** model `en_core_web_sm`, and try to download it at run time when missing (`mem0/utils/spacy_models.py:21-40, 60, 85`). Stop-word removal and lemmas are English. For Russian text the BM25 and entity signals will be weak or wrong, leaving the multilingual quality of the chosen embedding model as the only cross-language mechanism. This is an inference from the code; no Russian text was run through it.

---

## 5. What needs a model, what needs embeddings

| Operation | LLM | Embeddings | Works without embeddings? |
|---|---|---|---|
| `add(infer=True)` | 1 call | 1 (messages) + 1 batch (facts) + 1 batch (entities) | No |
| `add(infer=False)` | 0 | 1 per message | No |
| `search` | 0 (unless LLM reranker) | 1 (query) + 1 batch (≤ 8 entities) | No |
| `get`, `get_all`, `history`, `delete` | 0 | 0 (`delete` re-embeds entity texts it rewrites, `main.py:688-689`) | Yes: plain listing by filter |
| `update(text=…)` | 0 | 1 + entity re-linking | No |
| Procedural memory | 1 call | 1 | No |

Defaults when nothing is configured: OpenAI `gpt-5-mini` for extraction (`mem0/llms/openai.py:40`), OpenAI `text-embedding-3-small` at 1536 dimensions (`mem0/embeddings/openai.py:15-19`), embedded Qdrant. Core dependencies are `qdrant-client, pydantic, openai, httpx, posthog, pytz, sqlalchemy, protobuf`; spaCy is the optional `nlp` extra (`pyproject.toml:16-30`). Telemetry to PostHog is **on by default** (`mem0/memory/telemetry.py:14`).

---

## 6. Memory types, expiry, decay

- **Types**: the enum has `semantic_memory`, `episodic_memory`, `procedural_memory` (`mem0/configs/enums.py`), but `add()` accepts only `procedural_memory` and rejects anything else (`main.py:831-837`). Semantic and episodic are names without behaviour.
- **Procedural memory** (`main.py:2007-2050`; prompt at `prompts.py:326-404`): needs `agent_id`. One LLM call turns an agent's execution history into a single structured summary — task objective, progress, then numbered steps each with the action, its **verbatim** result, and key findings — stored as one memory with `memory_type` in its metadata. It is a context-compaction record for browser/tool agents, not a lesson learned. A TODO marks it for removal in the next breaking release (`main.py:853-854`).
- **Expiry**: `expiration_date` (a date, `YYYY-MM-DD`) on `add` or `update`; expired memories are hidden from `search` and `get_all` unless `show_expired=True`, and are not deleted (`main.py:427-451, 1369, 1684`). It is set by the caller; nothing infers it.
- **Decay / importance: none in OSS.** `project.update(decay=True)` raises (`main.py:461-471`). There is no access counter, no reinforcement counter and no recency term in the score.
- **Platform decay (docs only, `docs/platform/features/memory-decay.mdx:8-46`)**: a search-time multiplier in 0.3×–1.5× from each memory's last 20 access timestamps; every returned memory is reinforced; "a soft ranking bias, never a filter"; the pool is over-fetched (`top_k × 3`, at least 50) so reordering has room. The formula is not published.
- **Platform temporal reasoning (docs only, `docs/core-concepts/memory-evaluation.mdx`)**: a separate write-time pass tags each memory with when the event happened, ongoing or completed, and a type (event, state, plan, preference, relationship, absence); at search the query's temporal intent is classified without a model call and candidates are scored additively.

---

## 7. Integrations for coding agents

All plugins (Claude Code, Codex, Cursor, Antigravity, Kimi, OpenCode, …) are generated from one shared core (`integrations/agent-plugin-core/`). The Claude Code plugin was read in detail (`integrations/claude-code-plugin/`). It is **Platform-only**: it needs an `m0-` API key and posts to `https://api.mem0.ai` (`README.md:13`; `core/memory_core.py:31`). It does not use the OSS `Memory` class, and it sends fields the OSS server does not have (below). Its README says bundle 0.3.1 while the code says 0.3.3 (`memory_core.py:32`).

### 7.1 Hooks (`hooks/hooks.json`)

Every hook is a `python3` process.

| Event | Timeout | What it does |
|---|---|---|
| SessionStart | 5 s | Records the session start (branch, head SHA), recovers unfinished flushes. **Injects nothing** (`memory_core.py:1261-1274`; `core/hook_runner.py:326-330`). |
| UserPromptSubmit | 6 s, synchronous | Records the prompt. On the **first prompt only**, if it has ≥ 20 characters, searches with the prompt text itself (top 5, 2 s timeout) and returns the hits as `additionalContext` (`hook_runner.py:62-95`). |
| PostToolUse / PostToolUseFailure | 3 s | Records a reduced payload into a local SQLite evidence store (§7.2). |
| Stop | 3 s | Records the turn's assistant text from the transcript; schedules a checkpoint or an idle flush. |
| PreCompact, SessionEnd | 5 s | Flush what remains. |
| SubagentStart / SubagentStop | 5 s | Only for the plugin's own "sidekick" agent. |

### 7.2 What is captured (`memory_core.py:1316-1367`)

- Read / Write / Edit / MultiEdit / NotebookEdit: **the path only**, plus a character count for writes. No file content, no diff.
- Bash: the command (≤ 2,000 chars), a classification test / build / shell by regular expression, and a result preview (≤ 2,500 chars) (`memory_core.py:62-63, 128-138, 1297-1313`).
- Grep / Glob / WebSearch / WebFetch: pattern, path, query or URL. Other tools: the input's key names only.
- Prompts and the assistant's text in full, after redaction.
- Redaction is eight regular expressions (auth headers, `api_key=`-style assignments, `sk-` / `m0-` / AWS / GitHub / Slack prefixes, PEM blocks, JSON secret fields) applied when the extraction messages are built and again when results are shown (`memory_core.py:140-179`). It is far narrower than Quipu's rule set, and it runs on the way out, not before the local database is written (`record_tool` stores `tool_payload` unredacted, `memory_core.py:1369-1383`) — the data it protects is what leaves the machine.

### 7.3 What is sent for extraction

- A flush happens after 5 completed exchanges, 10 messages or 40,000 source characters, on compaction, at session end, or after 5 idle minutes; it runs in a detached worker with up to 5 attempts and a `pending/` directory for retries (`memory_core.py:65-70`; `README.md:52`).
- The messages are the **dialogue**: user prompts and assistant text (`memory_core.py:1688-1705`). Tool activity is reduced to an appendix on the last assistant message: up to 20 changed paths, and commands **only if at least one command failed** (`memory_core.py:1657-1685`). The comment there says test and build results "should not steer memory extraction toward transient verification details".
- The request to `/v3/memories/add/` carries `agent_id` (a hash of the repository identity = shared project memory), `user_id`, `app_id` (the repository), `run_id` (the session), metadata (branch, git SHA, author, directory chain), **two instruction texts** and five custom categories (`memory_core.py:1996-2021`).
  - Project instructions (`memory_core.py:74-82`): one memory per completed change, stating the resulting behaviour, where it is implemented and the constraints; conclusions come from the agent's final response; proposals are not saved unless accepted or done; write about the repository, not the user, session or task; **no test results, documentation updates, release notes or temporary state**; nothing useful → no memories.
  - Personal instructions (`memory_core.py:84-88`): tools, style and preferences in the third person; never repository facts; never "the user has no preferences".
  - Categories (`memory_core.py:90-121`): `project_knowledge`, `decisions_and_constraints`, `workflows`, `problems_and_fixes`, `results`.
- `agent_custom_instructions`, `custom_categories` and `app_id` are Platform API fields; the OSS `add()` has one `prompt` / `custom_instructions` and no categories (`main.py:760-773`).

### 7.4 What is injected and returned

- The first-prompt block is a numbered list under one heading, each line the memory text with whitespace collapsed and a `[learnt on branch X]` tag when the branch is not main or master, cut to 4,000 characters (`memory_core.py:2407-2460`).
- The MCP server exposes one tool, `search_memories` (`core/mcp_server.py:115-130, 180`); explicit searches return 3 results by default (`README.md:62, 126`).
- Searches go to `/v3/memories/search/` with **`latest_only: True`** and `rerank: False` (`memory_core.py:2326-2333`): the plugin relies on the Platform's supersede marks to hide stale facts.
- Scopes: `repo` (all project memory plus own preferences), `dir` (current directory and below), `mine` (`memory_core.py:230-262`).

### 7.5 What this says about their bet

For coding agents mem0 chose: **dialogue in, tool output almost entirely out; conclusions from the final message; staleness handled by server-side supersede; recall once at the first prompt, then on demand.** The plugin's instructions forbid, in different words, the same two noise classes Quipu measured (results without a conclusion, retellings of what the repository holds; DESIGN.md §12.9 item 1).

---

## 8. Evaluation

### 8.1 The harness (`bench/`)

Three benchmarks: LoCoMo, LongMemEval, BEAM. Pipeline: ingest → search → answer → judge (`bench/README.md:89-99`).

How LoCoMo is run (`bench/benchmarks/locomo/`):

- **Ingest**: speaker A becomes `user`, speaker B `assistant`, each text prefixed with the speaker's name; image captions are appended as text (`run.py:165-193`). **One turn per `add` call** (`CHUNK_SIZE = 1`, `run.py:88`), so one extraction LLM call per dialogue turn, each with the session date as `timestamp` (`run.py:340`).
- **Search**: `top_k = 200` memories per question, evaluated at cutoffs 10 / 20 / 50 / 200 (`run.py:689-690`). The answerer may receive up to 200 memories (`prompts.py:101`).
- **Answer and judge**: both default to `gpt-5` in the code (`run.py:681-682`); the README still says `gpt-4o` (`bench/README.md:109-110`).
- **Judge rubric** (`prompts.py:218-246`), binary CORRECT / WRONG, deliberately lenient: one correct item out of a gold list is CORRECT; dates within 14 days and durations within 50 % are CORRECT; same referent or same sentiment family is CORRECT; WRONG only when zero gold items appear or the topic differs. An optional mode passes the evidence turns to the judge "only to ACCEPT answers, never to reject them" (`prompts.py:206-215`).
- **Scope**: categories 1–4; category 5 (adversarial) is excluded (`prompts.py:25-33`), so there is no abstention test in LoCoMo as run. Open-domain gold answers are cut at the first semicolon (`prompts.py:315-322`).
- **Metric**: accuracy = share judged CORRECT, per category and overall (`run.py:622-656`). No F1 or BLEU in this harness.

OSS backend caveats, all from the code:

- The benchmark's OSS server pins `mem0ai` to a **branch**, `feat/v3-pipeline`, not a release (`bench/docker/mem0/requirements.txt:3`). Whether that branch equals what is on `main` at `f93aba4` was not checked.
- The client sends `timestamp` for OSS too (`bench/benchmarks/common/mem0_client.py:141-148`), but the server's request model has no such field and its handler passes only ids, metadata and `custom_instructions` to `mem.add` (`bench/docker/mem0/main.py:174-181, 204-226`). So in an OSS run the observation date is the day of the run. Inference: relative dates in dataset conversations are then resolved wrongly, unless the pinned branch differs.

### 8.2 Published numbers and what the repository supports

| Claim | Where it is stated | What the committed files say |
|---|---|---|
| LoCoMo 92.5 % at top-200 (1425/1540), 91.8 % at top-50 (1414/1540), Platform | `bench/README.md:181-183`; `docs/core-concepts/memory-evaluation.mdx` | `results/platform/locomo_results.json`: **1410/1540 = 91.6 %** at top-200. `locomo_top50_results.json`: **1273/1540 = 82.7 %** at top-50. Recounted from the per-question records; they match the files' own summaries. |
| LongMemEval 94.4 % (top-200), 94.8 % (top-50), Platform | `bench/README.md:161-163` | `longmemeval_results.json`: 467/500 = 93.4 %. `longmemeval_top50_results.json`: 452/500 = 90.4 %. |
| LoCoMo 71.4 → 91.6, LongMemEval 67.8 → 93.4 for the v3 algorithm | `docs/changelog/highlights.mdx:226-229` | Matches the committed top-200 files. |
| OSS LongMemEval 91.0 % with GPT-5 extraction, 88.6–89.8 % with open models | `bench/README.md:245-252` | `results/oss/longmemeval_gpt5.json`: 455/500 = 91.0 %. Embedder was "Qwen 600M via SageMaker", not the default. |
| Mean 6,956 tokens per retrieval at top-200 | `docs/core-concepts/memory-evaluation.mdx` | Not derivable from the result files. |

- The README's newest numbers (92.5 / 91.8 / 94.4 / 94.8) came with the last commit, "update … results with v3 + temporal reasoning", which changed **only the README** (`git log --stat`): the result files behind them are not in the repository. The top-50 LoCoMo gap is nine points (82.7 committed vs 91.8 claimed).
- The committed LoCoMo files record `merged_from_questions`: **156** question ids (top-200) and **274** (top-50) whose results were merged in from a separate run. Why those questions were re-run is not stated; a selective re-run of failures would bias the score upward. This is a question, not an established fault.
- **There is no OSS LoCoMo result in the repository at all.** Every LoCoMo number is a Platform number, i.e. produced by closed code that includes supersede, temporal metadata and the fields OSS rejects.
- Median search latency recorded in the Platform LoCoMo files: about 3.1 s at top-200 and 0.9 s at top-50 (recount of `search_latency_ms`).
- Nothing was re-run here: no API keys were used and no code from either repository was executed.

### 8.3 The paper (arXiv 2504.19413), not reproduced

| Method | LoCoMo overall, LLM-as-judge (mean ± SD, 10 runs) |
|---|---|
| Full context | 72.90 ± 0.19 |
| Mem0ᵍ (graph) | 68.44 ± 0.17 |
| Mem0 | 66.88 ± 0.15 |
| Zep | 65.99 ± 0.16 |
| Best RAG (k = 2, 256-token chunks) | 60.97 ± 0.20 |
| LangMem | 58.10 ± 0.21 |
| OpenAI memory | 52.90 ± 0.14 |

- Per category for Mem0: single-hop 67.13, multi-hop 51.15, open-domain 72.93, temporal 55.51.
- Extraction and updates used GPT-4o-mini; the judge is described only as a more capable model and is not named on the page read. The embedding model is not named either.
- Latency p95: Mem0 total 1.44 s (search 0.20 s) against 17.12 s for full context; about 1.8k retrieved tokens against 26k; about 7k stored tokens per conversation.
- **Full context beat every memory system on accuracy in the paper's own table.** The paper's case is cost and latency, not accuracy.
- The paper's pipeline (ADD / UPDATE / DELETE / NOOP, optional Neo4j graph) is **not** the code in the repository today, so the paper's numbers cannot be reproduced from `f93aba4` even in principle.
- The 66.9 → 91.6 jump between paper and v3 is not one variable: the algorithm changed, the answerer and judge moved to GPT-5, the retrieval budget went to 200 memories, and the judge rubric in `bench` is lenient. How much each contributes is unknown.
- Zep has publicly disputed the paper's Zep figure. That is recalled from memory and was not fetched or checked for this note.

### 8.4 Reusable for our harness

- **Cutoff sweeps.** Reporting accuracy at top 10 / 20 / 50 / 200 from one retrieval run shows whether a system is finding the answer or drowning it. Our analogue: hit@1 / 3 / 5 / 10 in the retrieval-only loop (DESIGN.md §12.1).
- **`explain`-style score breakdowns** per hit, stored with each eval record (`bench` `--score-debug`), make ranking regressions diagnosable.
- **Report the counts beside the claim and commit the files.** The README/result-file mismatch above is exactly what our "every quality claim is a measured number" rule exists to prevent.
- Not reusable: the judge rubric. "One of N items is correct" and ±14 days would hide the stale-answer failures we are trying to count.

---

## 9. Costs

| Operation | LLM calls | Embedding calls | Other |
|---|---|---|---|
| `add`, default | **1**, with a ~480-line system prompt (order of 7–8k tokens, estimated from its size, not tokenized) + 10 existing memories + 10 past messages + the new messages | 1 single + 2 batches (facts, entities) | 1 vector search, 1 entity listing (≤ 10,000 rows), 1 batch entity search, spaCy over each new fact |
| `search`, default | 0 | 1 single + 1 batch (≤ 8 entities) | 1 vector search, 1 keyword search, ≤ 8 entity searches (top 500 each), spaCy over the query |
| `search` with the LLM reranker | 1 per candidate | as above | — |
| Procedural memory | 1 | 1 | — |
| Claude Code plugin, per session | 0 locally; on the Platform one extraction per flush (every 5 exchanges or 40k chars), split further at 24,000 estimated input tokens (`memory_core.py:69`) | Platform side | first-prompt search: one HTTPS call inside a synchronous hook, 2 s budget |
| LoCoMo ingest as benchmarked | 1 per dialogue turn | 3 per turn | — |

Against Quipu's measured 1.12–1.14 calls per turn at about 7.6k input tokens (DESIGN.md §12.9): one `add` per turn would cost about the same number of calls and a similar input size (most of it the fixed prompt, which a provider cache would discount), **plus** three embedding requests per turn and one or two per search. The plugin's five-exchange batching makes it roughly five times cheaper in calls than Quipu's per-turn drain, at the price of memories arriving later and of extraction seeing only dialogue.

---

## 10. Verdict for Quipu (coding-session memory, Rust std-only, no embeddings)

Summary: mem0's retrieval is of no use to us — it is a vector search with a lexical garnish. Its **write-side text rules** and its **history of changing its mind about updates** are worth more than its code.

### 10.1 Ideas that pay off without embeddings

1. **Write the transition into the new record.** The rule at `prompts.py:612-620`: when a fact changes, the new record's text must say what it replaced and why ("switched from X to Y after Z"), and must say when a change is a trial.
   - Maps onto: the compressor prompt (DESIGN.md §3.2) and the `supersedes` field (§1.3).
   - Why it matters here: our remaining stale answer is "a record that the newer record did not mark as replacing" (§12.9). The `supersedes` link depends on the model picking the right id from the "Already recorded" list. A transition sentence is a second, independent defence: even with the link missing, the newer record contains the old value's words, so a lexical query for the *old* value finds the *new* record, and the reader sees the change in the text. It costs nothing at read time.
   - Also a cheap validator: a record with a non-empty `supersedes` whose text shares no content word with the superseded record's title is suspicious; a record whose `what` contains "switched from / replaced / no longer / instead of / вместо / больше не" with an empty `supersedes` is a candidate for a local lookup (step 4 of the merge ladder, restricted to the same project) to attach the link.

2. **Keep superseded records visible but marked, with a "latest only" switch — and treat merge as a separate state.** The Platform's Dream semantics (`dream.mdx:58-74`): superseded = kept, returned with a badge, hidden only on request; merged duplicates = kept but hidden by default.
   - Maps onto: `mem_search` (§5.2) already returns the replacement before the replaced record. Add a `latest_only` flag (default on for the session-start block, off for "why did we drop X" queries), and distinguish *superseded* (shown, annotated) from *folded by the merge ladder* (steps 3–4, hidden unless asked). Today both end as "an older version"; mem0's split is the cleaner reader contract.
   - It is also independent confirmation of a decision we already took: mem0 shipped destructive UPDATE/DELETE, removed it ("nothing is overwritten or deleted"), then rebuilt it as non-destructive links.

3. **Dialogue is the source of conclusions; tool output is evidence.** The plugin sends prompts and assistant text, plus changed paths, plus commands only when one failed (`memory_core.py:1657-1705`), and tells the extractor to take conclusions from the final response and to drop test results, doc updates and temporary state (`memory_core.py:74-82`).
   - Maps onto: the batch layout of §3.2 and the noise finding of §12.9 (dated measurements without a conclusion; retellings of repository content; half of the remaining noise is the `discovery` kind).
   - Concrete arms to measure, cheapest first: (a) in the batch, render successful test/build commands as one line ("ran `cargo test`: passed") and keep full output only for failures; (b) add the plugin's "one record per completed change: resulting behaviour, where, constraints" as the shape for `feature` / `refactor` / `bugfix`; (c) forbid a `discovery` record unless the turn's final message states it as a conclusion.
   - Honcho's plugin captures no tool activity at all (honcho.md §7.2) and Quipu captures all of it; mem0 sits in between, and its position is the one aimed at our measured noise.

4. **A hub-damped entity signal, built from tokens we already have.** mem0's boost is `similarity × 0.5 / (1 + 0.001 (n − 1)²)` over an entity → memories index (`main.py:1815-1817`). The embedding part is unusable; the *structure* is not.
   - Maps onto: the `keywords` field and the identifier tokens of §4.2. Our tokenizer already keeps whole identifiers (`snake_case`, `camelCase`, paths) beside their parts. Treat a whole identifier, a path, a quoted string or a `keywords` entry as an "entity term": exact match of such a term between query and record gets an additive boost, divided by a function of how many records in the project carry it. BM25's IDF does something similar per word; the difference is that it rewards the *exact multi-part identifier* over its common parts, which is what the "why no fsync" ranking complaint was about (§5.2).
   - Their four entity types translate directly: PROPER → capitalized names, QUOTED → text in quotes or backticks, IDENTIFIER → dotted or pathed names (their regex is one line, `entity_extraction.py:404-405`), TOPIC → the model-written keywords.

5. **Sigmoid-normalized BM25 with a query-length midpoint** (`scoring.py:16-54`). It turns an unbounded BM25 score into 0–1 so that it can be combined additively with other signals and compared across queries.
   - Maps onto: the ranking multipliers and the "relevance floor relative to the top hit" (§4.2). An absolute normalized score gives a floor that does not depend on the top hit, which is what a `strict` absence proof and an abstention answer need ("nothing scored above 0.3" is a statement; "nothing within 40 % of the best" is not). The five midpoints are a starting table to tune on the recall set, nothing more.

6. **Access reinforcement as a search-time multiplier, bounded.** Platform decay: 0.3×–1.5× from the last 20 access times, never a filter (`memory-decay.mdx:8-46`).
   - Maps onto: `seen` / `last_seen` (§1.3), which today count *re-derivation*. A second counter for *retrieval* (`mem_get` on a record, not merely appearing in a list) is machine-local state like the hot-file statistics (§1.1), needs no sync, and gives recency-of-use. Keep their two guards: bounded range, and applied after the candidate set is fixed so it reorders but never removes.
   - Caution: it is a rich-get-richer loop, and the session-start block would feed it. Count only explicit `mem_get`.

7. **Per-scope instructions and a `learnt on branch` tag.**
   - Two instruction texts, one for project memory and one for personal memory (`memory_core.py:74-88`), with the personal one forbidding repository facts. Quipu routes `preference` records to the user scope inside one prompt (§3.2); the plugin's wording ("never save that the user has no preferences") is a ready guard against empty-preference noise.
   - The branch and git SHA are stored with each memory and shown only when the branch is not the default (`memory_core.py:1990-1994, 2432-2437`). For us: record the branch in the record's `where`, and annotate in `view.rs` when it differs from the current one. A decision made on an abandoned branch is a stale-fact source we do not yet model.

8. **Specifics-survive rules for the record text.** "Never replace a specific noun, number, title with a category", "users search by name" (`prompts.py:640-666`), and "no meta-extraction" (`prompts.py:684-688`). With lexical-only search these matter more for us than for them: a generalized record is unfindable by BM25. The no-meta rule ("record the content, not 'the user asked to…'") targets a noise class adjacent to our "retellings".

### 10.2 Overkill, or dependent on what we will not have

- **The whole retrieval stack.** Candidates come only from the vector search (`main.py:1680-1691`); BM25 and entities only re-rank. Without an embedding provider there is nothing to port. This also means mem0 gives no evidence for or against our lexical ladder.
- **The entity store as built.** It needs an embedding per entity, a 0.95-cosine identity test, a second vector collection, and it lists up to 10,000 entities on every write. Idea 4 keeps the damping and drops the rest.
- **spaCy.** NER, lemmatization and noun-chunking are an English statistical model of tens of megabytes. Our substitutes stay as designed: trigrams for inflection, the plural rule, model-written keywords in both languages.
- **"When in doubt, extract" and 5–15 memories per 10 messages** (`prompts.py:578, 907-915`). Tuned for recall on personal-chat benchmarks where every pet name is a question. In our audit that policy is the 30 % noise we just removed.
- **Rich 15–80-word single-string memories as the record shape.** It is a third option beside our What/Why/Where/Learned record and Honcho's atomic fact. It has no fields to weight in BM25 (title 5, keywords 4), so for lexical search it is strictly worse than what we have. Not worth an eval arm.
- **ADD-only with nothing else.** OSS mem0 has no answer to stale facts at all; the answer is on the Platform. Our merge ladder with `updates` / `supersedes` is already past this.
- **Procedural memory.** A verbatim step log for resuming a browser agent, scheduled for removal. Our session summary (§3.5) covers the need.
- **LLM reranker.** One call per candidate on the read path; rejected for the same reason as Honcho's dialectic (§5.2).
- **Graph memory (paper).** Two extra LLM calls per write and a graph database for +1.6 points overall and −4 on multi-hop in their own table; then removed from OSS.
- **Scopes as filters.** `user_id` / `agent_id` / `run_id` are payload fields; one missing filter leaks. Same verdict as Honcho's scopes (honcho.md §10.2): fine as a project filter, never as the work/personal boundary.
- **A synchronous first-prompt search over the network** (6 s hook timeout, 2 s request). It is the pattern that blocked 77 prompts for us (lessons.md). Their *idea* — search with the first prompt's own words, once — is measurable locally as an arm (§10.3.3).
- **Hosted plugin, telemetry on by default, redaction on the way out only.** Incompatible with "redaction before disk" and with work/personal separation by construction.

### 10.3 Open questions to measure

1. **Does the transition rule cut stale answers?** Arm: prompt with and without idea 1, same frozen corpus. Metrics: *stale answer given* count in §12.1's "update" category; share of superseding records whose text names the old value; `supersedes` links attached by the local validator vs by the model.
2. **Does demoting tool output cut noise without losing recall?** Arms (a)–(c) of idea 3 against the current batch. Metrics: noise share in the audit of 60, split by kind (`discovery` is the one to watch); coverage of gold facts (§12.2); and the *not stored* count among misses, which must not rise. The plugin bets that conclusions live in the final message; our 8 "in the store" / 9 "not in it" split says recording still loses facts, so this could cut both ways.
3. **Is one search with the first prompt's words worth a place in the session-start path?** We cannot see the prompt at SessionStart. Arm: an `async` UserPromptSubmit hook on the first prompt only, local search, top 5 titles, ≥ 20 characters. Metrics: how often an injected record is the one the answering agent later needed; added latency p95; compare with "card + recent titles".
4. **Entity-term boost with hub damping** (idea 4): hit@5 and MRR on the retrieval-only loop, on and off, with the damping exponent tuned on the 60 % split. Watch the cross-language category: identifiers are language-neutral, so this is where a Russian question can meet an English record without keywords.
5. **Absolute relevance floor** (idea 5): does a sigmoid-normalized floor improve the abstention category and `strict` mode over the relative floor, at equal recall?
6. **Batching cost.** The plugin extracts every 5 exchanges; we drain every turn (1.12 calls per turn). Arm: drain every N turns or 40k characters. Metrics: calls and input tokens per session-hour, duplicates per 100 records (fewer cross-chunk duplicates expected), and time-to-visible for another session in the same project.
7. **Head-to-head with OSS mem0** on the frozen corpus (§11): the only way to learn what embeddings buy on *our* questions. The revisit condition in DESIGN.md §4.2 ("not found although stored" above 10 %) needs exactly this number as its counterfactual.
8. **Retrieval reinforcement** (idea 6): after a month of real use, does a `mem_get`-based multiplier move hit@5 on held-out questions, or only entrench early records?

---

## 11. Running mem0 for a head-to-head benchmark

### 11.1 What it takes locally

- **Runtime**: Python 3.10–3.12 (the `nlp` extra has no wheels for 3.13, `docs/migration/oss-v2-to-v3.mdx`), in a throwaway virtual environment outside the repository. `mem0ai[nlp]`, the spaCy model `en_core_web_sm` (pre-installed, so nothing is downloaded mid-run), and `fastembed` — without it Qdrant's BM25 is silently off and the run measures semantic-only search.
- **Vector store**: embedded Qdrant with an explicit `path` in the eval directory; no server or Docker needed (the default path is `/tmp/qdrant`, `vector_stores/configs.py:65`). The `bench` Docker compose is the alternative but pins a branch (§8.1).
- **Embedding model**: the one thing Quipu does not have. Options: a local model through Ollama (`bench/configs/ollama.yaml` uses `nomic-embed-text`) — keeps session text on the machine; or a hosted one (default `text-embedding-3-small`). Use a **multilingual** model, or the Russian questions test the embedder's weakness rather than mem0. Set `embedding_dims` to match.
- **LLM**: the same writer model as Quipu's run. mem0's `openai` provider takes a base URL (`mem0/llms/openai.py:51-53`) and there is an `ollama` provider; whether Ollama Cloud's `deepseek-v4.1-flash` works through either was not verified. The call uses `response_format: json_object` (`main.py:963`), which the endpoint must support.
- **Isolation**: `MEM0_DIR` and `history_db_path` inside the eval directory; `MEM0_TELEMETRY=false` (default is on, `telemetry.py:14`); a fresh collection per run; the eval directory already excluded from capture (DESIGN.md §12.0). The frozen payloads are already redacted, and only personal sessions are in the corpus; with a hosted embedder or LLM the text still leaves the machine, which is acceptable for the personal eval corpus only.
- **Adapter**: mem0 fits the existing `ingest · drain · search · get` adapter (§12.0). `drain` is a no-op (`add` is synchronous); `search` = `Memory.search(query, filters={"agent_id": project})`; `get` = `Memory.get(id)`.

### 11.2 Feeding coding events to a chat-shaped API

`add()` wants `[{role, content}]`. Three ways, from most to least faithful to mem0's own product:

| Arm | Input | Fidelity |
|---|---|---|
| **P (plugin-shaped)** | Per 5 exchanges: user prompts and assistant final messages as messages; changed paths and failed commands appended to the last assistant message; the plugin's project instructions as `custom_instructions`; `agent_id` = project, `run_id` = session | Closest to what mem0 ships for Claude Code, minus everything Platform-only (two instruction sets, categories, supersede, `latest_only`). Rebuild the message layout from the frozen payloads; do not run the plugin. |
| **E (event-shaped)** | The same activity text Quipu's drain shows its model (≤ 24,000 chars), as one assistant message per turn, prompt as the user message | Same information as Quipu sees. Tests mem0's pipeline, not its product. Its prompt is written for personal chat and will likely over-extract. |
| **R (raw)** | `infer=False` on prompts and final messages | A pure embedding-retrieval baseline over dialogue with no extraction: tells apart "embeddings help" from "mem0's extraction helps". |

The plugin itself cannot be pointed at OSS: it calls `/v3/memories/add/` and `/v3/memories/search/` with Platform fields, and the self-hosted server exposes `/memories` and `/search` (`server/main.py:367, 452`).

Dates: OSS cannot take an observation date (§2.4). Prefix each message with its absolute timestamp from the frozen payload, and state the date in `custom_instructions`; otherwise every "yesterday" resolves to the replay day and mem0 loses temporal questions for a reason that is an artefact of replay.

### 11.3 What makes it fair

- Same frozen corpus, same writer model, same answering agent with ≤ 3 tool calls, same judge and rubric (ours, not `bench`'s lenient one), three runs each, held-out questions only.
- Same read budget: report **tokens read per question** and cap both systems equally. mem0's benchmark setting of 200 memories per question is not a setting an agent would use; use its default `top_k = 20` or the plugin's 3–5, and say which.
- Report the same miss split for both: *not stored* / *stored but not found* / *wrong project* / *stale answer*. The comparison is only informative if it says whether embeddings fix "stored but not found", which is our open question.
- Cost in the same units plus the one mem0 adds: LLM calls and tokens, **and embedding requests and tokens**, per session-hour.
- Latency: `search` p50 / p95 including the embedding round trip, beside ours.
- State the embedder. A run with a strong multilingual embedder and a run with a small English one are different systems.

### 11.4 What would make it unfair

- **To mem0**: running without `fastembed` or the spaCy model (silently semantic-only); an English-only embedder on a corpus with Russian prompts; no date prefix; feeding arm E only and calling the result "mem0"; judging its single-string memories with a rubric written for fielded records ("is the *why* present").
- **To Quipu**: comparing against Platform numbers or behaviour (supersede, temporal, decay, categories) that the OSS run does not have; letting mem0 return 200 memories; not counting embedding cost and the second provider it requires; ignoring that the comparison system sends session text to an embedding endpoint, which Quipu's work space could never use.
- **To the reader**: reporting one number. The useful output is the table of misses by cause and the cost columns, for arms P, E and R beside Quipu and quipu-archive.
- A Platform run (the real plugin, an `m0-` key) would be the product-to-product comparison, but it uploads the sessions to a third party and creates an account: the owner's decision, outside this note.
