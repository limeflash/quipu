# Head-to-head benchmark plan: Quipu vs engram, Honcho, mem0

Plan for DESIGN.md §13 item 9. Nothing here was installed or run; rival repositories were read from shallow clones (2026-11-23: engram `da58a0a`, honcho `dcd3203`, mem0 `f93aba4`, plus `xiaowu0162/LongMemEval`, `snap-research/locomo`, `mem0ai/memory-benchmarks`, `getzep/zep-papers`). Numbers marked *measured here* were counted from the data files; everything else is quoted from the cited source. Cost figures are estimates, labelled as such.

## 1. Recommendation

- **Home ground:** the frozen coding sessions of DESIGN.md §12.0, recall protocol of §12.1, all five systems behind one adapter.
- **Public benchmark:** **LongMemEval-S (cleaned, 2025-09)**, a **seeded stratified subset of 120 questions** (20 per question type, abstention questions kept in proportion), three full runs. Plus **LongMemEval-oracle, all 500**, as a cheap diagnostic of "stored and readable" with retrieval taken out.
- **Why:** it has knowledge-update and abstention questions (the two failure classes §12.9 found in Quipu: stale facts, not-found); an official judge script with per-type prompts and a published 97-98 % agreement with humans; an MIT licence; and Honcho, mem0 and Zep all report on it. The haystack (~115k tokens per question) is too big for a top-5 lexical search to luck into, yet small enough to afford.
- **Alternative that lost: LoCoMo.** 6.4 % of the answer key is wrong per an independent audit, the usual judge accepted 63 % of deliberately wrong answers in that audit, conversations are 16-26k tokens so a plain full-context call beats most memory systems, there are no knowledge-update questions, category 5 is unusable, and the licence is CC BY-NC. It is the benchmark the Mem0/Zep dispute was fought on, which shows how far a number moves with the harness. It costs almost nothing to run (about 0.2 M tokens of dialogue in total), so it can be added as an appendix column if the owner wants a second public number (§9, Q2).
- **Also lost: LongMemEval-M** (about 1.5 M tokens per question, 750 M per full pass per system) and **BEAM** (useful later; its 100K split is the only affordable one and the rivals publish on 1M/10M).
- **Estimated cost of the whole comparison:** about **$150-400** in API spend and **3-4 days of wall time** for three runs, after roughly a week of adapter work (§7). Full 500-question S instead of the subset: about 4x.

## 2. The benchmarks

### 2.1 LongMemEval (Wu et al., ICLR 2025, arXiv 2410.10813)

- **Data:** Hugging Face `xiaowu0162/longmemeval-cleaned` (MIT; last modified 2025-09-19). Files: `longmemeval_oracle.json` 15.4 MB, `longmemeval_s_cleaned.json` 277 MB, `longmemeval_m_cleaned.json` 2.74 GB. The older `xiaowu0162/longmemeval` holds the uncleaned files; published numbers before 2025-09 are on those. Code: https://github.com/xiaowu0162/LongMemEval (MIT).
- **Format:** one JSON array of 500 instances. Fields: `question_id`, `question_type`, `question`, `answer`, `question_date`, `haystack_session_ids`, `haystack_dates`, `haystack_sessions`, `answer_session_ids`. A session is a list of `{"role": "user"|"assistant", "content": ...}`; evidence turns carry `has_answer: true`. Dates look like `2023/04/10 (Mon) 17:50`. Each question has its own haystack, so each question needs its own empty store.
- **Question types (measured here, oracle file):** temporal-reasoning 133, multi-session 133, knowledge-update 78, single-session-user 70, single-session-assistant 56, single-session-preference 30. **Abstention:** 30 questions whose id ends in `_abs` (multi-session 12, temporal 6, knowledge-update 6, single-session-user 6).
- **Sizes (measured here):** oracle: 1.9 sessions and 22 turns per question, 13.2 M characters in all (about 3.3 M tokens). S, first 75 instances of the cleaned file: 48.8 sessions (41-57), 502 turns (249 user turns), 488k characters per question, about 122k tokens at 4 chars/token; the README says ~115k Llama-3 tokens. Whole S is therefore about 24k sessions, 125k user turns, 57-61 M tokens. M: ~500 sessions and ~1.5 M tokens per question (paper), about 750 M tokens in all.
- **Evaluation:** `src/evaluation/evaluate_qa.py <judge> <hypotheses.jsonl> <reference.json>`; hypotheses are `{"question_id", "hypothesis"}` lines. The judge is `gpt-4o-2024-08-06`, temperature 0, `max_tokens` 10, answering yes/no to one of five prompts: a default for single-session-user/assistant and multi-session; temporal (off-by-one days tolerated); knowledge-update (old value beside the new one is accepted); preference (rubric); abstention ("does the model identify the question as unanswerable"). Metric: accuracy, overall and per type. The paper reports the judge agreeing with human experts 98 % (GPT-4o answers) and 97 % (Llama-3.1-8B answers), lowest cell 0.90.
- **Retrieval metrics** (`print_retrieval_metrics.py`): recall and NDCG at session or turn level from `answer_session_ids` / `has_answer`; the 30 abstention questions are skipped. These need no model and suit Quipu's retrieval-only loop (§12.1) only if a stored record keeps the id of the session it came from.
- **Paper baselines:** GPT-4o reading the full S history 0.606 (0.640 with Chain-of-Note); oracle 0.870 (0.924). ChatGPT 0.5773 and Coze 0.3299 on a 97-question subset. **BM25 is the weakest retriever in the paper:** session-level recall@5 0.634 vs 0.723 Contriever; turn-level 0.472 vs 0.589 Contriever and 0.660 Stella; adding extracted facts to the key lifts BM25 to 0.683 / 0.554 (Table 9).
- **Cost to run:** ingestion is the cost. One pass over S reads 57-61 M tokens before any per-call prompt overhead; answering is small (a few thousand tokens per question with a search budget); the judge prompt is about 300-500 tokens per question. Honcho reports its own S ingestion at $47.15 "including flash-lite ingestion" and Zep reports 1.6k context tokens per answer; nobody publishes full token ledgers.

### 2.2 LoCoMo (Maharana et al., ACL 2024, arXiv 2402.17753)

- **Data:** `data/locomo10.json` in https://github.com/snap-research/locomo, 2.8 MB, **CC BY-NC 4.0**. Ten two-speaker conversations (the first arXiv release had 50).
- **Format:** per sample `conversation` (`speaker_a`, `speaker_b`, `session_N`, `session_N_date_time`; a turn is `{speaker, dia_id, text}` and may carry `img_url`, `blip_caption`), `qa` (`question`, `answer`, `evidence` dialog ids, `category`), plus generated `observation` and `session_summary` and annotated `event_summary`. Images are not shipped; only BLIP captions.
- **Sizes (measured here):** 19-32 sessions and 369-689 turns per conversation; 44k-90k characters of dialogue text each, about 11k-22k tokens (Zep says 16-26k, Mem0's paper 26k with captions). **1,986 questions:** category 4 = 841, 5 = 446, 2 = 321, 1 = 282, 3 = 96. Category 5 (adversarial) has `adversarial_answer` and no `answer`. Everyone scores the remaining **1,540**.
- **Category names are not stable across papers.** Honcho's blog calls the 841 "commonsense" and the 282 "single-hop"; mem0 calls them differently. Report by category number.
- **Evaluation:** the paper's metric is token F1 and BLEU-1; the vendors all replaced it with an LLM judge ("J"), each with its own prompt. There is no official judge script. Honcho's runner uses `gpt-4o-mini` with a prompt it describes as lenient towards verbose answers (`tests/bench/locomo_common.py`); mem0's uses `gpt-5`.
- **Criticisms:**
  - *Fits in context.* Mem0's own paper has full-context at 72.90 % above Mem0 at 66.88 %; Zep makes the same point.
  - *Label errors.* Penfield Labs' audit: 99 score-corrupting errors in 1,540 (6.4 %): hallucinated facts in the key, wrong temporal arithmetic, 24 wrong-speaker attributions; ceiling for a perfect system about 93.6 %. A second paper reports 19 bad gold answers. (Audit not re-checked here.)
  - *Lenient judge.* Same audit: the `gpt-4o-mini` judge accepted 62.81 % of intentionally wrong, topically adjacent answers.
  - *Category 5* has no ground-truth answer; including it inflates scores (Mem0's charge against Zep's first 84 %).
  - *No knowledge updates*, image questions whose answer is not in the caption, ambiguous questions (Zep).
  - *The Mem0/Zep dispute.* Mem0's paper gave Zep 65.99 %. Zep published 84 %, then corrected it to 75.14 % ± 0.17 after Mem0's issue (getzep/zep-papers#5, 2025-05-08) pointed at category 5; Mem0's re-run of Zep's code gave 58.44 % ± 0.20. Zep in turn says Mem0 ran Zep wrongly (both speakers as `user`, timestamps pasted into text, sequential searches). No neutral re-run exists. The lesson for this plan: the adapter decides the number, so adapters are published with the result.

### 2.3 Newer candidates

- **LongMemEval-V2** (arXiv 2605.12493, repo `xiaowu0162/LongMemEval-V2`, Apache-2.0): 451 questions over histories of *web-agent trajectories* with screenshots, up to 500 trajectories and 115 M tokens per haystack; a memory backend implements `insert` and `query`, a fixed reader answers, a `gpt-5.2` judge scores, and latency is part of the score. Closest in spirit to Quipu (agent events, not chat) but multimodal and web/enterprise, not coding; none of the three rivals has a published number found here. Worth a look after this comparison, not instead of it.
- **BEAM** (Tavakoli et al., ICLR 2026, arXiv 2510.27246; Hugging Face `Mohammadta/BEAM` and `BEAM-10M`, CC BY-SA 4.0): 100 conversations at 100K/500K/1M/10M tokens, 2,000 questions over ten abilities including contradiction resolution, event ordering and instruction following; scored 0-1 by an LLM judge with rubrics. Honcho and mem0 both publish on it. Usable locally (a Hugging Face download and a judge), but only the 100K split (20 conversations) is cheap, and Honcho's own repo carries an `incorrect_beam_qs.txt`.
- **MemoryAgentBench** (Hu et al., ICLR 2026, arXiv 2507.05257): 2,071 questions fed incrementally, four competencies including test-time learning and selective forgetting, contexts 103k-1.44 M tokens. Text QA only; no vendor numbers for our three rivals found.
- **Coding-agent memory:** **VibeMemBench** (arXiv 2609.23570): 111 SWE-style targets from 90 repositories with 3,634 history trajectories; executable tests decide; the abstract says 11 of 12 solver/memory-system pairings did not beat memory-off. It measures what Quipu is for, but needs a full agent harness and containers, and the abstract page names neither the data location nor the four systems. Also seen in a search, not read: MemoryCode, SWE-Bench-CL, SWE-ContextBench (used by REM, arXiv 2610.27377), MemoryArena (arXiv 2602.16313).
- **MemBench:** not found under that name in the searches run; not assessed.

## 3. Published numbers

"Repro" = reproduced by someone other than the vendor. Every row is the vendor's own harness unless said otherwise.

| System | Benchmark, split | Metric | Number | Answering model | Judge | Source | Repro | Flags |
|---|---|---|---|---|---|---|---|---|
| **engram** (Gentleman-Programming) | any | — | **none published** | — | — | repo at `da58a0a`: no memory benchmark in README or docs | — | Three unrelated projects named "Engram" publish LoCoMo/LongMemEval scores (arXiv 2511.12960: 77.55 % LoCoMo; arXiv 2606.09900: 83.6 % LME-S; `ahammadnafiz/engram`: 89.8 % / 85.7 %). None is this engram. |
| quipu-archive (fork) | owner's 48 questions | correct/partial/wrong/not found | 21 / 20 / 0 / 7 | Haiku 5.5, ≤3 tool calls | Sonnet 5.5 | engram.md §8 | no | Windows only, live store |
| **Honcho** | LME-S, 500 | accuracy | 90.4 % | claude-haiku-4-5 (dialectic) | GPT-4o, official prompts | [1] | recount of result files by a reviewer [2], not a re-run | deriver gemini-2.5-flash-lite; dreams **off**; batch 16,384 tokens; Dec 2025 config, current default model is gpt-5.4-mini |
| Honcho | LME-S | accuracy | 92.6 % | Gemini 3 Pro | not stated | [1] | no | Gemini 3 Pro alone scores 92.0 % full-context |
| Honcho | LME-oracle | accuracy | 91.8 % | haiku-4-5 | not stated | [1] | no | baseline 89.2 % |
| Honcho | LME-M, **98 questions** | accuracy | 88.8 % | haiku-4-5 | not stated | [1] | no | subset |
| Honcho | LoCoMo, 1,540 | J | 89.9 % | haiku-4-5 | LLM, model not named in post; runner uses gpt-4o-mini | [1] | recount [2] | dreams **on**; batch 128 tokens; category rows sum to 1,378/1,540 = 89.5 %; baseline 83.9 % |
| Honcho | BEAM 100K/500K/1M/10M | 0-1 | 0.630 / 0.649 / 0.631 / 0.406 | haiku-4-5 | BEAM judge | [1] | no | dreams on for 100K only |
| **mem0** (2025 paper) | LoCoMo, 1,540 | J | 66.88 ± 0.15 (graph 68.44 ± 0.17) | gpt-4o-mini | "a more capable LLM", unnamed | [3] | disputed by Zep | 10 runs |
| mem0 **platform**, new algorithm | LME, 500 | accuracy | 94.4 % (472/500) top-200; 94.8 % top-50 | gpt-5 | gpt-5 | [4] and result files in [5] | no | managed platform with "proprietary optimizations"; 6.8k tokens/query; split not named, questions match S; **answer prompt is tuned to the benchmark** (rules about counting, role titles, "last month") |
| mem0 platform | LoCoMo, 1,540 | J | 92.5 % (91.8 % top-50) | gpt-5 | gpt-5 | [4][5] | no | result file lists a `merged_from_questions` list, i.e. some questions were re-run and merged |
| mem0 platform | BEAM 1M / 10M | score | 64.1 / 48.6 | not stated | not stated | [4] | no | one mem0 page shows 48.2 |
| mem0 **OSS** | LME, 500 | accuracy | 91.0 % (GPT-5 extraction); 89.8 / 88.6 / 88.6 % with GPT-OSS-120B / Llama 4 Maverick / Gemma 4 31B | gpt-5 | gpt-5 | [5] README | no | embedder "Qwen 600M via SageMaker", Qdrant, top-200 |
| mem0, old algorithm | LME / LoCoMo | — | 67.8 / 71.4 | not stated | not stated | [4] | no | mem0's own "before" column |
| Zep | LME-S, 500 | accuracy | 71.2 % (gpt-4o); 63.8 % (gpt-4o-mini) | as named | GPT-4o, official prompts | [6] | no | 1.6k context tokens; single-session-assistant fell 17.7 % vs full context |
| Zep | LoCoMo | J | 65.99 (Mem0's run) / 75.14 ± 0.17 (Zep, corrected) / 58.44 ± 0.20 (Mem0's re-run) | gpt-4o-mini | gpt-4o-mini | [3][7][8] | contested both ways | banner on [7] also claims a later 80 % |
| Letta (filesystem agent) | LoCoMo | J | 74.0 % | gpt-4o-mini | — | [9] (search summary only, post not opened) | no | agent with grep/search tools over files |
| Full context | LME-S | accuracy | 60.6 % GPT-4o (64.0 % with CoN) [10]; 60.2 % gpt-4o, 55.4 % gpt-4o-mini [6]; 62.6 % haiku-4-5 [1]; 92.0 % Gemini 3 Pro [1] | — | GPT-4o | as cited | partly: [6] and [10] agree | the baseline moved 30 points with the model |
| Full context | LoCoMo | J | 72.90 ± 0.19 gpt-4o-mini [3]; 83.9 % haiku-4-5 [1] | — | — | as cited | no | |
| BM25 retrieval | LME-S | recall@5 | 0.634 session, 0.472 turn | none | none | [10] Table 9 | — | retrieval only, not QA accuracy |
| Best RAG | LoCoMo | J | 60.97 ± 0.20 (k=2, 256-token chunks) | gpt-4o-mini | — | [3] | no | |

Sources: [1] https://plasticlabs.ai/blog/research/Benchmarking-Honcho (2025-12-19) · [2] https://techsy.io/en/blog/honcho-memory-review (search summary only) · [3] https://arxiv.org/html/2504.19413 · [4] https://mem0.ai/blog/mem0-the-token-efficient-memory-algorithm · [5] https://github.com/mem0ai/memory-benchmarks · [6] https://arxiv.org/html/2501.13956 · [7] https://www.getzep.com/blog/lies-damn-lies-statistics-is-mem0-really-sota-in-agent-memory/ · [8] https://github.com/getzep/zep-papers/issues/5 · [9] https://www.letta.com/blog/benchmarking-ai-agent-memory · [10] https://arxiv.org/html/2410.10813 · LoCoMo audit: https://dev.to/penfieldlabs/we-audited-locomo-64-of-the-answer-key-is-wrong-and-the-judge-accepts-up-to-63-of-intentionally-33lg and https://github.com/dial481/locomo-audit

**What the table says:** no two rows share answering model, judge and retrieval budget. The top numbers (90-95 %) come with a frontier answering model reading 7k-13k tokens of retrieved memory, or 200 retrieved memories; with the same class of model, full context alone reaches 92 %. None of these numbers can be put beside a Quipu number; that is why the rivals are re-run here.

## 4. Protocol

Fixed for every system, on both grounds:

1. **Same ingestion input.** One frozen file per haystack; each system's adapter reads that file and nothing else. Isolated empty store per LongMemEval question (as Honcho's and mem0's runners do); one store per run for the coding corpus.
2. **Wait for quiescence** before asking: Quipu and the fork drain until the spool is empty; Honcho until the deriver queue is empty; mem0 `add` is synchronous on OSS.
3. **Same answerer:** Haiku 5.5, one system prompt for all systems (date of the question, "answer from the memory tools only, say NOT FOUND otherwise"), written before any run and never edited per system. mem0's benchmark-tuned answer prompt is not used.
4. **Same search budget:** at most 3 calls to the system's read tools per question and at most 8,000 tokens of tool output read in total (truncated by the harness, counted and reported). A system whose natural recall is one model-backed call (Honcho `chat`) is run in two arms: *native* (one `chat` at `medium` counts as the whole budget, its internal tokens charged to cost) and *retrieval-only* (its search/context endpoint under the same 3-call budget).
5. **Same judge:** LongMemEval's five prompts verbatim, via `gpt-4o-2024-08-06` so the result is comparable with the published rows; Sonnet 5.5 with the same prompts as a second column (DESIGN.md §12.1's judge), and agreement between the two reported. On the coding corpus: §12.1's four labels with the Sonnet 5.5 judge.
6. **Same writer model where a system lets us choose** (arm A), and each system's shipped defaults (arm B). Arm A is the claim; arm B is reported beside it. See §9 Q3 for which model.
7. **Sampling:** seed 20261123 for the 120-question subset (20 per `question_type`, drawn once, ids committed to the manifest); the same ids for every system and run.
8. **Three full runs** (ingest, answer, judge), mean and range; a difference inside the range is reported as no difference (DESIGN.md §12.0).
9. **Cost beside quality, per system and phase** (ingest / answer / judge kept apart): LLM calls, embedding calls, input and output tokens, wall time, dollars where a public price exists, and stored bytes. Tokens come from each system's own usage log where it has one (Quipu's call log, the fork's `autocapture.log`, Honcho's metrics, the provider's usage fields behind mem0); otherwise from a logging proxy in front of the model endpoint.
10. **Baselines in every table:** full context with the answerer (S fits Haiku 5.5's window); BM25 over raw turns, top 5 sessions; and "no memory".
11. **No tuning on the test questions.** Quipu's chat adapter and prompts are frozen on LongMemEval-oracle questions *outside* the 120 before the first S run; rivals run with documented settings only.
12. **Published with the result:** adapters, prompts, the id list, per-question outputs, versions (commit hashes above).

## 5. Quipu on chat data: the adapter

Quipu ingests hook payloads, so a LongMemEval session becomes a synthetic Claude Code session:

- one `session_id` per haystack session (its `haystack_session_ids` value), `cwd` a fixed synthetic project directory per question, timestamps from `haystack_dates` (spread a minute apart inside a session);
- each user turn → a `UserPromptSubmit` payload with the turn as `prompt`;
- each assistant turn → a `Stop` payload with the turn as `last_assistant_message`;
- no `PostToolUse` events at all;
- **drain once per session**, not per turn: 125k per-turn drains on S would cost five times more than everything else together, and a real coding session flushes on idle anyway. This deviates from `quipu eval quality`, which drains at every `Stop`; state it in the report.

Three things in the present code need checking before this works: event time must come from the payload, not the clock (LongMemEval's temporal questions depend on 2023 dates; `quality.rs` passes `now_secs()` to the drain); the hook's size limits (the fork cut prompts at 2,048 and final messages at 4,096 characters; LongMemEval assistant turns are often longer) must be reported as truncation counts; and the question date has to reach the answerer.

**What this handicaps:** Quipu's prompt is written to keep decisions, fixes and configuration and to drop what the repository already holds; personal trivia ("I bought a blue kayak in March") is exactly what it is told is noise. Records are topic-level, while single-session-user and temporal questions want one verbatim detail and its date. Assistant-side facts arrive only through the truncated final message (single-session-assistant: 56 questions). Search is lexical over English records and the questions are paraphrases. **What it flatters:** nothing structural; the knowledge-update type (78 questions) should suit the `supersedes` logic, and drain-per-session gives Quipu whole-session context that a per-turn system lacks. Expect a low absolute score; the informative figures are the gap to BM25-over-raw-turns and the cost per point.

## 6. Per-system runbook (sketches, not executed)

All rivals run outside this repository; `quipu eval` reaches them over loopback HTTP through `curl` or as a child process, so no crate is added.

**Quipu.** `quipu eval freeze` for the coding corpus (exists); a new `quipu eval chat-freeze <longmemeval.json> --ids <file>` writing one payload file per haystack session; `quipu eval quality --corpus <dir> --backend <writer> --judge <judge> --keep <store>` extended with an external question file, the 3-call budget and per-question stores. macOS and Windows: one binary, no services.

**quipu-archive (the fork).** Isolated directory through `ENGRAM_DATA_DIR=<dir>`; pipe each payload to `engram-capture`, then `engram autocapture drain`, then `engram search` / MCP read tools for the answerer. DESIGN.md §12.0 verified the variable for `engram search` only; whether the capture binary and the drain honour it for the spool and model state is **unverified** and must be checked on a scratch directory before anything else. If they do not, run the fork inside a throwaway user account or container, never against `~/.engram`. Native on both OSes.

**engram upstream.** Single Go binary, SQLite + FTS5, no embeddings, no model of its own. It stores what an agent chooses to save, so a session cannot simply be "ingested". Proposed, and the reason:
- *Arm "scribe" (the fair one):* after each session a scribe model (the common writer of arm A) is given engram's own MCP server instructions and tool descriptions as shipped, the session rendered as a transcript (the same rendering every system gets), and the tools `mem_save`, `mem_session_summary`, `mem_update`, `mem_judge`. One scribe pass per session, the same cadence as Quipu's drain. This gives engram a perfectly disciplined agent, which is its best case, and charges it the tokens that discipline costs, which upstream normally hides inside the working agent's bill.
- *Arm "live" (coding corpus only, optional):* count how many `mem_save` calls the real agent made in the frozen transcripts if engram was installed at the time; it was not for most sessions, so this is likely empty and is reported as such.
- Passive capture (`POST /observations/passive`, "Key Learnings" sections) is not used: benchmark text has no such sections.
- Commands: `ENGRAM_DATA_DIR=<dir> engram mcp --tools=...` for the scribe; `engram search <q> --project <p> --limit N --match all|any` and `mem_get_observation` for the answerer.

**Honcho** (AGPL-3.0; Python 3.11+, `uv sync`; Postgres with pgvector and Redis from `docker-compose.yml.example`; `python tests/bench/harness.py` starts Postgres on 5433, the API on 8000 and the deriver). Needs an LLM key (`LLM_OPENAI_API_KEY` or Anthropic/Gemini; per-module `*_MODEL_CONFIG__MODEL` and `__OVERRIDES__BASE_URL` for an OpenAI-compatible endpoint) and an embedding provider (`text-embedding-3-small` by default; `EMBEDDING_MODEL_CONFIG__OVERRIDES__BASE_URL` for a local one). Docker Desktop on both OSes (WSL2 on Windows 11); not tried on Windows.
- *Chat data:* use Honcho's own runner as the reference adapter: `python -m tests.bench.longmem --test-file <subset.json>`, with `--use-get-context` for the retrieval-only arm; it creates a workspace per question, a session per haystack session, waits for the queue, optionally dreams, and judges with `gpt-4o-2024-08-06` using the official prompts. Our harness replaces only the answer and judge steps so the answerer is the common one. Dreams: off (their LongMemEval setting) as the main arm, on as a second.
- *Coding sessions, two arms:* "as the plugin" (claude-honcho uploads prompts and assistant text only: `user` peer and `claude` peer messages to `/workspaces/{w}/sessions/{s}/messages`; honcho.md §7.2) and "rendered" (tool events added as `claude`-peer messages in the common rendering). The first is what a user gets; the second is the same input as Quipu.

**mem0** (Apache-2.0). Easiest path is `mem0ai/memory-benchmarks`: `docker compose up -d` gives a mem0 server on 8888 and Qdrant on 6333; defaults `gpt-4o-mini` for extraction and `text-embedding-3-small`; `configs/ollama.yaml` is a fully local variant (`llama3.1`, `nomic-embed-text`). The main repo's own `server/` uses pgvector instead. Docker Desktop on both OSes; not tried on Windows.
- *Chat data:* their runner pairs each user turn with the assistant turn and POSTs `{"messages": [...], "user_id": ..., "timestamp": ...}` to `/memories` once per pair, a fresh `user_id` per question; search is `POST /search` with `top_k`. Reference command: `python -m benchmarks.longmemeval.run --project-name <n> --dataset-path <subset.json> --predict-only --top-k 200`, then our answerer and judge over the saved retrievals, cut to the common budget. Their defaults (`gpt-5` answerer and judge, top-200, their prompt) are arm B. One `add` per pair means about 250 LLM calls per question, against about 49 for a per-session system: report it, do not "fix" it.
- *Coding sessions:* prompt → `user` message, rendered tool events and the final message → `assistant` messages, one `add` per turn, `user_id` = project, `run_id` = session. mem0 has not been studied in this repository at all (DESIGN.md §13.9); a short `mem0.md` should exist before its adapter is written, in particular on whether the OSS build contains the "new algorithm" the platform numbers come from (the blog says platform results include proprietary optimizations) and whether the main server accepts `timestamp` (its `MemoryCreate` schema at `f93aba4` has no such field; the benchmark repo's server does).

**The common rendering** of a coding session for systems that take text: per turn, `USER: <prompt>`, then one line per tool event `<Tool> <target>` with input and output cut by the same limits Quipu's hook applies, then `AGENT: <final message>`. It is produced once from the frozen payloads and is the only thing rivals see.

## 7. Cost and time (estimates)

Assumptions: 120 S questions ≈ 5,850 sessions, 30k turn pairs, 14.6 M haystack tokens per run; Haiku 5.5 as common writer and answerer at $0.10 / $0.50 per M tokens up to 100k-token prompts and $0.50 / $2.50 beyond (Anthropic price table cached 2026-11-03); GPT-4o judge and `text-embedding-3-small` prices not looked up today.

| Item, per run | Model calls | Input tokens | Estimate |
|---|---|---|---|
| Quipu, drain per session | ~6k | ~25 M (session + prompt + "already recorded") | ~$5 |
| quipu-archive | ~6k | ~25 M | ~$5 |
| engram + scribe | ~6k | ~25-30 M | ~$5 |
| Honcho (deriver ×2 peers, summaries; dreams off) | ~12-15k + 60k message embeddings | ~25-35 M | ~$5-8 + embeddings |
| mem0 (one add per pair) | ~30k + embeddings per fact | ~45-90 M | ~$8-15 + embeddings |
| Full-context baseline | 120 | 14.6 M at the long-prompt rate | ~$7 |
| Answering, 5 systems + arms | ~3k | ~15 M | ~$2 |
| Judging (two judges) | ~1.7k | under 1 M | a few dollars |

- **Per run about $40-60; three runs $120-180;** oracle-500 for all systems about $10-15; the coding corpus (twelve sessions, about 2 M input tokens per system by §12.9's 1.0 M for six) under $5. Arm B (shipped defaults: gpt-5.4-mini for Honcho, gpt-4o-mini or gpt-5 for mem0) roughly doubles the rival half. **Total $150-400**, uncertain by a factor of two because per-call overheads of Honcho and mem0 are guessed, not measured. A 10-question pilot fixes the real figure for under $10 and should gate the full run.
- If the writer is `deepseek-v4.1-flash` on Ollama Cloud, Quipu's and the fork's lines cost quota, not dollars: about 6k calls per run at 6 s each (§12.9), ten hours sequential.
- **Wall time:** with 8 questions in parallel, roughly 2-4 hours of ingestion per system per run; three runs of five systems fit in 3-4 days including restarts. **Engineering before that:** chat adapter and budgeted answerer in `quipu eval` (2-3 days), the three rival adapters and the token ledger (3-4 days), the fork isolation check and Windows bring-up of Docker services (1 day).
- Full S (500 questions) is 4.2 times the S lines: about $500-1,500 for three runs. M is out of reach: 750 M haystack tokens per system per run.

## 8. What would make this comparison unfair

1. **Lexical against vector on paraphrased questions.** LongMemEval questions rarely reuse the evidence's words; the paper's own BM25 trails dense retrieval by 9-19 points of recall@5. Quipu and both engrams are lexical; Honcho and mem0 embed. This is a real product difference, not an artefact, but the answerer's query-writing softens it for lexical systems: the same query-writing instruction goes to all.
2. **Quipu is built for tool events, not chat.** On LongMemEval it runs with its main input missing and a prompt that discards personal facts; on the coding corpus the rivals run on a rendering they were not designed for (Honcho's plugin ignores tool output by design). Each ground is home for one side; report both, never an average.
3. **The coding corpus and its questions were made by Quipu's side.** Questions are written by a model from the dialogue, the corpus was used to tune Quipu's prompt (§12.9), and the four-label judge is ours. Only the 40 % held-out questions (§12.0) count, and sessions used for prompt tuning are marked.
4. **engram depends on agent discipline.** The scribe arm gives it an ideal agent that real sessions do not have (the fork exists because agents did not save); the result is an upper bound for upstream engram and is labelled so. Conversely the scribe's tokens are charged to engram although upstream bills them to the working agent.
5. **Default models differ.** Quipu's default writer is a cheap flash model; Honcho ships gpt-5.4-mini, mem0 gpt-4o-mini or gpt-5 in its benchmarks. Arm A equalises the writer and so removes each rival's tuning for its own model; arm B keeps defaults and so compares budgets as much as designs. Both are shown.
6. **Recall that is itself a model.** Honcho's `chat` runs up to several internal model iterations; counting it as "one search" hides cost, forbidding it removes Honcho's main feature. Hence the two arms and the token charge.
7. **Retrieval volume.** mem0's published numbers read 200 memories (about 7k tokens) per question. An 8k-token cap is generous to it and irrelevant to Quipu's top-5; a tighter cap would favour Quipu. The cap is fixed before any run and tokens actually read are reported.
8. **Ingestion granularity.** mem0 per pair, Honcho per token batch, Quipu per session: each system's natural unit is kept, which means different numbers of calls on the same text. Forcing one unit on all would misrepresent at least two of them.
9. **Platform numbers are not OSS numbers.** mem0's 94.4 % is its managed platform; only the OSS build can be run locally. The local mem0 result must not be set against Quipu as "mem0's score" without that label.
10. **Benchmark-specific prompts.** Published rivals' runs use answer prompts and batch sizes tuned per benchmark (Honcho: 16k-token batches for LongMemEval, 128 for LoCoMo; mem0: a long rule list). Using one neutral answer prompt lowers their numbers relative to what they publish; say so beside the table.
11. **Language.** A quarter of the coding corpus has Russian prompts; LongMemEval is English only. Cross-language recall is tested only on home ground, where lexical search over English records is at its weakest and embedding systems may do better.
12. **Privacy asymmetry.** Rivals send text to an embedding provider and keep no redaction step. The frozen payloads are already redacted, but the owner's personal sessions would leave through a third provider unless local embeddings are configured (§9 Q5).
13. **Judge variance and subset size.** 120 questions give about ±8 points at 95 % for one run on the overall score and far wider per type (20 each); small gaps mean nothing, which is why the range of three runs is the unit of comparison.
14. **Versions move.** All three rivals had commits within two days of this note. Pin the hashes above or re-pin once, never per system mid-run.

## 9. Open questions for the owner

1. **Subset or full S?** 120 questions (about $150-400) or all 500 (about 4x)? A 10-question pilot first either way?
2. **LoCoMo as an appendix?** Cheap and widely quoted, but CC BY-NC and with a known-bad key. If yes: categories 1-4 only, GPT-4o judge with LongMemEval's default prompt rather than the lenient vendor one, and the audit's corrected key reported beside the original.
3. **The common writer for arm A.** Haiku 5.5 (every system can reach it; priced) or `deepseek-v4.1-flash` (Quipu's real default; whether Honcho and mem0 can use Ollama Cloud through an OpenAI-compatible base URL is unverified)?
4. **Judge.** GPT-4o `2024-08-06` for comparability with published rows needs an OpenAI key and a model that may be retired; is Sonnet 5.5 alone acceptable, at the price of not being comparable with any published number?
5. **Embeddings for rivals on the personal coding corpus:** OpenAI `text-embedding-3-small` (their default, sessions leave the machine) or a local Ollama embedder (private, but a weaker embedder than the rivals publish with)?
6. **Honcho dreams:** off (their LongMemEval setting), on, or both? Both doubles Honcho's ingestion.
7. **Is the scribe arm an acceptable stand-in for engram**, or should upstream engram be dropped and only the fork compared, since the fork is what runs here?
8. **Windows:** must the rivals also be brought up on the Windows 11 machine, or is it enough that Quipu and the fork run on both and the rivals on the Mac? Quality does not depend on the OS; hook latency does, and the rivals have no comparable hook.
9. **Adapters in `quipu eval`** (std-only, through `curl` to loopback) or a separate scripts directory outside the crate? The rivals' own runners are Python and would be used only as references.
10. **mem0 research note first?** DESIGN.md §13.9 asks for one; this plan read only its benchmark repository and server entry points.
11. **What is published:** only the table, or adapters and per-question outputs too (the coding corpus itself stays private)?

## 10. Not verified

- engram's `ENGRAM_DATA_DIR` for the fork's capture and drain (only `search` was checked, DESIGN.md §12.0).
- Honcho and mem0 on Windows 11; neither was started anywhere.
- Per-call token overheads of Honcho and mem0 ingestion; the cost table guesses them.
- Whether mem0 OSS at `f93aba4` contains the algorithm behind the platform numbers, and whether its main server accepts a message timestamp.
- The Letta 74.0 %, the Techsy recount of Honcho's files and the second LoCoMo error count (19) come from search summaries; the posts were not opened. The Penfield audit's scripts were not run.
- Honcho's LoCoMo judge model for the published 89.9 % (the post does not name it; the runner today uses `gpt-4o-mini`).
- Current prices of GPT-4o and `text-embedding-3-small`; Ollama Cloud quota per call.
- LongMemEval-M size is the paper's figure; the 2.74 GB file was not downloaded. S statistics are from the first 75 of 500 instances.
- VibeMemBench, LongMemEval-V2 and BEAM were read from abstract or repository pages only; MemBench was not found.
