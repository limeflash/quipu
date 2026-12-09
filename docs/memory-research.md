# Memory research: what is published, what is measured, what applies to Quipu

Written 2026-11-23. The question this answers: when the format of what Quipu returns to a model was designed (DESIGN.md §5.2, `src/view.rs`), were the published results on the subject taken into account? They were not. This note reads them and says what follows for a memory with **no embeddings**: lexical search (BM25 over weighted fields plus trigrams) over short records written by a cheap model.

**How the sources were read.** Every source below marked *read* was fetched on 2026-11-23. Fetching goes through a tool that hands the page to a small model and returns its extraction, so the numbers here are that extraction of the page text, not tables seen with my own eyes; where the extraction said a table was cut off or ambiguous, the note says so. arXiv papers were read in their HTML versions where a body was needed, otherwise the abstract page only (marked *abstract*). Anything marked *from memory* was not fetched now. Vendor posts are marked *vendor*; nothing marked that way is an independent result.

Quipu's own numbers referred to throughout (DESIGN.md §12.9, six sessions): noise 20–30 % of records, mostly `discovery`; recall 29–31 correct of 48; misses half "stored but not retrieved", half "never recorded"; wrong answers are stale facts; natural-language and Russian questions retrieve poorly; the judge moves by about ±2 of 60 between identical runs.

## Sources

| Key | Source | Read how |
|---|---|---|
| [LME] | Wu, Wang, Yu, Zhang, Chang, Yu. *LongMemEval: Benchmarking Chat Assistants on Long-Term Interactive Memory*. ICLR 2025. https://arxiv.org/abs/2410.10813 | HTML body and appendix; Figures 5 and 6 values not visible |
| [LoCoMo] | Maharana, Lee, Tulyakov, Bansal, Barbieri, Fang. *Evaluating Very Long-Term Conversational Memory of LLM Agents*. 2024. https://arxiv.org/abs/2402.17753 | HTML body |
| [LitM] | Liu, Lin, Hewitt, Paranjape, Bevilacqua, Petroni, Liang. *Lost in the Middle: How Language Models Use Long Contexts*. TACL 2023. https://arxiv.org/abs/2307.03172 | HTML body |
| [FitM] | Hsieh et al. *Found in the Middle: Calibrating Positional Attention Bias Improves Long Context Utilization*. Findings of ACL 2024. https://arxiv.org/abs/2406.16008 | search summary only |
| [CoN] | Yu, Zhang, Pan, Ma, Wang, Yu. *Chain-of-Note*. EMNLP 2024. https://arxiv.org/abs/2311.09210 | abstract |
| [Fmt] | He, Rungta, Koleczek, Sekhon, Wang, Hasan. *Does Prompt Formatting Have Any Impact on LLM Performance?* 2024. https://arxiv.org/abs/2411.10541 | abstract |
| [A-LC] | Anthropic. *Prompting best practices*, section "Long context prompting". https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/claude-prompting-best-practices | read (the old `long-context-tips` URL now lands here) |
| [A-CE] | Anthropic. *Effective context engineering for AI agents*. 2025-09-29. https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents | read |
| [A-CR] | Anthropic. *Introducing Contextual Retrieval*. 2024. https://www.anthropic.com/news/contextual-retrieval | read |
| [A-MT] | Anthropic. *Memory tool* (API docs). https://platform.claude.com/docs/en/agents-and-tools/tool-use/memory-tool | read |
| [A-CM] | Anthropic. *Managing context on the Claude Developer Platform*. 2025-09-29. https://claude.com/blog/context-management | read |
| [CC-Mem] | Anthropic. *How Claude remembers your project* (Claude Code docs). https://code.claude.com/docs/en/memory | read |
| [Rot] | Hong, Troynikov, Huber (Chroma). *Context Rot*. Technical report, 2025-07-14. https://www.trychroma.com/research/context-rot | read; vendor, not peer reviewed |
| [DenseX] | Chen et al. *Dense X Retrieval: What Retrieval Granularity Should We Use?* 2023. https://arxiv.org/abs/2312.06648 | abstract |
| [Mem0] | Chhikara, Khant, Aryan, Singh, Yadav. *Mem0: Building Production-Ready AI Agents with Scalable Long-Term Memory*. 2025. https://arxiv.org/abs/2504.19413 | HTML body; vendor paper, no venue listed |
| [Mem0-new] | Mem0. *The token-efficient memory algorithm*. 2026. https://mem0.ai/blog/mem0-the-token-efficient-memory-algorithm and https://docs.mem0.ai/core-concepts/memory-operations/add | read; vendor |
| [Zep] | Rasmussen, Paliychuk, Beauvais, Ryan, Chalef. *Zep: A Temporal Knowledge Graph Architecture for Agent Memory*. 2025. https://arxiv.org/abs/2501.13956 | HTML body; vendor paper |
| [Zep-blog] | Chalef, Rasmussen (Zep). *Lies, Damn Lies, & Statistics: Is Mem0 Really SOTA in Agent Memory?* 2025-05-06. https://www.getzep.com/blog/lies-damn-lies-statistics-is-mem0-really-sota-in-agent-memory/ | read; vendor |
| [Graphiti] | Zep. *Graphiti overview*. https://help.getzep.com/graphiti/getting-started/overview | read; vendor docs |
| [Letta-bench] | Letta. *Benchmarking AI Agent Memory: Is a Filesystem All You Need?* 2025-08-12. https://www.letta.com/blog/benchmarking-ai-agent-memory | read; vendor |
| [Letta-blocks] | Letta. *Memory blocks*. https://docs.letta.com/guides/agents/memory-blocks | read; vendor docs |
| [MemGPT] | Packer et al. *MemGPT: Towards LLMs as Operating Systems*. 2023. https://arxiv.org/abs/2310.08560 | HTML body |
| [A-MEM] | Xu, Liang, Mei, Gao, Tan, Zhang. *A-Mem: Agentic Memory for LLM Agents*. 2025. https://arxiv.org/abs/2502.12110 | HTML body |
| [LangMem] | LangChain. *LangMem conceptual guide*. https://langchain-ai.github.io/langmem/concepts/conceptual_guide/ | read; vendor docs |
| [Mastra] | Barnes (Mastra). *Observational Memory*. 2026. https://mastra.ai/research/observational-memory | read; vendor |
| [GA] | Park, O'Brien, Cai, Morris, Liang, Bernstein. *Generative Agents*. UIST 2023. https://arxiv.org/abs/2304.03442 | HTML body |
| [MemBank] | Zhong, Guo, Gao, Ye, Wang. *MemoryBank*. 2023. https://arxiv.org/abs/2305.10250 | abstract |
| [Honcho] | Plastic Labs, code and blog. See [honcho.md](honcho.md) §4 (dreams), §8 (benchmarks) | read earlier, in that note; benchmark numbers are vendor |
| [AgentIR] | Yuan, Zhang, Nazarian. *AgentIR: A Workload-Adaptive Cascade Retrieval Substrate for Long-Term Conversational Memory*. 2026-05. https://arxiv.org/abs/2605.25092 | HTML body, first 200k characters; preprint |
| [Q2D] | Wang, Yang, Wei. *Query2doc: Query Expansion with Large Language Models*. EMNLP 2023. https://arxiv.org/abs/2303.07678 | abstract |
| [D2Q] | Nogueira, Yang, Lin, Cho. *Document Expansion by Query Prediction*. 2019. https://arxiv.org/abs/1904.08375 | abstract |
| [HyDE] | Gao, Ma, Lin, Callan. *Precise Zero-Shot Dense Retrieval without Relevance Labels*. 2022. https://arxiv.org/abs/2212.10496 | abstract |
| [RRF] | Cormack, Clarke, Büttcher. *Reciprocal Rank Fusion outperforms Condorcet and individual rank learning methods*. SIGIR 2009. https://plg.uwaterloo.ca/~gvcormac/cormacksigir09-rrf.pdf | secondary sources only |
| [SPLADE] | Formal, Piwowarski, Clinchant. *SPLADE*. SIGIR 2021. https://arxiv.org/abs/2107.05720 | abstract |
| [Hippo] | Gutiérrez, Shu, Gu, Yasunaga, Su. *HippoRAG*. NeurIPS 2024. https://arxiv.org/abs/2405.14831 | abstract |
| [GraphRAG] | Edge et al. (Microsoft). *From Local to Global: A Graph RAG Approach to Query-Focused Summarization*. 2024. https://arxiv.org/abs/2404.16130 | abstract |
| [AGENTS] | Gloaguen, Mündler-Sasahara, Müller, Raychev, Vechev. *Evaluating AGENTS.md: Are Repository-Level Context Files Helpful for Coding Agents?* 2026. https://arxiv.org/abs/2602.11988 | HTML body; preprint |
| [MemDev] | Chen et al. *MemDev-Bench: Does Memory Help Code Agents?* 2026-10. https://arxiv.org/abs/2610.27524 | HTML body, first 100k characters; preprint |
| [SWE-Ctx] | Zhu et al. *SWE Context Bench*. 2026. https://arxiv.org/abs/2602.08316 | HTML body (v3); preprint |
| [Dream-SWE] | Singh. *DreamBench-SWE: A Multi-Session Memory-Hygiene Benchmark for Software Agents*. 2026-08. https://arxiv.org/abs/2608.20664 | abstract; single author, preprint |
| [AWM] | Wang, Mao, Fried, Neubig. *Agent Workflow Memory*. ICML 2025. https://arxiv.org/abs/2409.07429 | HTML body (v1) |
| [ExpeL] | Zhao, Huang, Xu, Lin, Liu, Huang. *ExpeL: LLM Agents Are Experiential Learners*. AAAI 2024. https://arxiv.org/abs/2308.10144 | abstract |
| [Aider] | Aider. *Repository map*. https://aider.chat/docs/repomap.html | read; project docs |
| [BEAM] | Tavakoli, Salemi, Ye, Abdalla, Zamani, Mitchell. *Beyond a Million Tokens*. ICLR 2026 per the conference page. https://arxiv.org/abs/2510.27246 | abstract |
| [MemBench] | Tan et al. *MemBench*. Findings of ACL 2025. https://arxiv.org/abs/2506.21605 | search summary only |
| [Audit] | Penfield Labs. *We audited LoCoMo: 6.4 % of the answer key is wrong…* 2026-04-08. https://penfieldlabs.substack.com/p/we-audited-locomo-64-of-the-answer | read; one party, not reviewed |
| [Judge] | Ayyagari. *Pinned and Still Unstable: Within-Judge Verdict Variance and the Noise Floor of LLM-as-Judge Leaderboards*. 2026-09. https://arxiv.org/abs/2609.33044 | abstract; preprint |
| [SoMem] | Fu et al. *Can LLM Agents Organize Their Own Memory?* 2026-11. https://arxiv.org/abs/2611.11929 | abstract |

## Summary table

"Without embeddings?" means: can Quipu do it with lexical search and the model calls it already makes. Cost is in Quipu's terms: model calls at write time, model calls at read time, code.

| Idea | Evidence | Without embeddings? | Cost | Verdict |
|---|---|---|---|---|
| Index a record under extra text it does not contain (facts, keywords, likely questions) | [LME] key = value + fact: recall@k +9.4 %, accuracy +5.4 % on average. [A-CR] contextual BM25 + contextual embeddings: failure 5.7 % → 2.9 %. [D2Q]. | Yes; it is what makes lexical search work | Nothing new: the write call already exists | **Adopt now** — `keywords` is this; add "questions this answers" as an arm |
| Keyphrases alone as the key | [LME] Table 3: recall@5 0.282 against 0.582 for the text itself | — | — | **Skip**: expand, never replace |
| Expand the query, not only the record | [Q2D]: BM25 +3–15 % on MS-MARCO / TREC DL. [LME] time-aware expansion: recall +6.8 % (sessions), +11.3 % (rounds), only with a strong model | Yes. The caller is already a model: it can send several queries | No model call in Quipu; a tool parameter and fusion | **Adopt now** — several queries per call, fused; date bounds |
| Fuse several rankings by rank, not score | [RRF] (secondary). [AgentIR]: on LongMemEval RRF R@5 0.929 vs BM25 0.909; on LoCoMo RRF *hurt* BM25 (Hit@5 0.797 vs 0.875) | Yes: fuse word, trigram and per-query lists | Code only | **Test** — fusing a weak list into a strong one can lose |
| BM25 as the retriever | [LME] Table 9: BM25 R@5 0.634 vs dense 0.72 (sessions). [AgentIR]: BM25 beats dense on LoCoMo (Hit@5 0.875 vs 0.632), about equal on LongMemEval-S (R@10 0.946 both). [Letta-bench]: grep + file search, 74.0 % on LoCoMo | It is the design | — | Already done. No source says a lexical-only memory must lose |
| Extracted facts as the unit that is *returned* | [LME] §5.2: replacing sessions/rounds by facts or summaries lowers QA accuracy, except multi-session questions. [LoCoMo]: observations 41.4 F1 vs turns 31.7 vs summaries 32.5. [MemDev]: raw trajectories cut steps 34 % | Yes | Storage of the evidence a record rests on | **Test** — return the record, keep its source events one call away |
| Self-contained ("decontextualised") text | [DenseX]; [A-CR] 35 % fewer failures from a 50–100-token context alone; Honcho's contract ([honcho.md](honcho.md) §2.2) | Yes | In the write prompt | Already done (§1.3) |
| Structured presentation + "extract, then reason" reading | [LME] §5.5: Chain-of-Note with JSON beats the other three combinations, up to 10 points for GPT-4o; JSON without CoN is not consistently better. [CoN]: +7.9 EM on noisy retrieval | Yes | A sentence in the tool description; nothing at write time | **Adopt now** — reading instruction; the tag format stays |
| Put documents first, the question last; tag each document with its source | [A-LC]: "up to 30 percent" (no method published). [LitM]: 75.8 % at position 1 vs 53.8 % in the middle of 20 documents | Yes | None | Mostly done; order best-first, few items |
| Fewer, better items | [LitM]: 50 vs 20 documents gains ~1.5 %. [Rot]: 18 models degrade with input length and with distractors. [A-CE]. [LME] Table 10: top-10 beat top-5 (0.720 vs 0.657) | Yes | None | **Test** k = 5 vs 10 on the fixed set |
| Validity intervals on facts; mark superseded, do not delete | [Zep]: four timestamps, old edge invalidated; LongMemEval 71.2 % vs 60.2 % full context (vendor). [Mem0] invalid-not-deleted in the graph variant | Yes: it is a field and a link | A candidate lookup at write time | **Adopt now** — Quipu has `supersedes`; it lacks reliable detection and an event date |
| ADD / UPDATE / DELETE by a second model pass | [Mem0] (2025). Mem0 itself removed it in 2026: single pass, add-only, history kept; its LongMemEval went 67.8 → 94.4 by its own measurement [Mem0-new] | Yes | A second call per batch | **Skip** destructive update; keep append + supersede |
| Recency + importance + relevance score | [GA]: weights all 1, never ablated one by one. [AgentIR]: a recency term helped only temporal, update and multi-session questions | Recency and `seen` yes; "importance" needs a model score at write time | One number in the write call | **Test** recency per question type; **skip** importance until something measures it |
| Forgetting curve | [MemBank]: no quantitative ablation in what was read | Yes | Code | **Skip** |
| Reflection / consolidation | [GA]: removing reflection drops believability 29.89 → 26.88 (TrueSkill). [A-MEM] ablation: links and evolution carry most of the gain. Honcho dreams: on for LoCoMo and BEAM, off for LongMemEval ([honcho.md](honcho.md) §8) | Yes (§8.3) | A gated call per project | **Test** later, as the design already says |
| Knowledge graph retrieval | [Hippo] up to +20 % on multi-hop QA; [GraphRAG] for whole-corpus questions at ~1 M tokens | Extraction yes; both use embeddings for node matching | Many calls per document | **Skip** |
| Learned sparse retrieval | [SPLADE] | No: needs a trained neural encoder at index and query time | — | **Skip** |
| HyDE | [HyDE] | No: defined on a dense encoder. [Q2D] is the lexical counterpart | — | **Skip**; use [Q2D]'s idea |
| LLM reranking of the top results | [A-CR]: 2.9 % → 1.9 % failure with a reranker | Yes, but the caller is a model that reads the previews anyway | A call per search | **Skip** for now |
| A block of project knowledge injected at session start | [AGENTS]: no significant change in success, cost +20 %; overviews do not help find files. [SWE-Ctx]: wrongly selected summaries 22.22 % vs 26.26 % with none. [MemDev]: harm on 4.8–9.9 % of tasks | Yes | None | **Test** — keep it to rules and an index; measure, do not assume |
| Skip what the repository already says | [CC-Mem]: auto memory "skips anything it can derive from the codebase". [AGENTS]: generated files helped only when the docs were removed (+2.7 %) | Yes | Prompt + a filter | **Adopt now** — it is the measured noise |
| Small fixed eval with paired comparison, several runs, two judges | [Judge]: ~5 % flips at temperature 0, ~40 % on close calls. [Audit]: 6.4 % wrong keys, judge passes 62.81 % of wrong answers. [Mem0-new]: ±1 point from the judge | Yes | Eval calls only | **Adopt now**, before anything else |

## 1. Presenting retrieved memory to a model

### 1.1 Markup

- **Anthropic's guidance** [A-LC] is to wrap each document in its own tag with the content and the metadata (`source` and others) as subtags, to put long material above the instructions and the question, and to ask the model to quote the relevant parts before it answers. The one number given is that a query at the end "can improve response quality by up to 30 percent in tests"; no dataset or method is published with it. [A-CE] adds only that sections should be delimited "using XML tagging or Markdown headers".
- **A measured comparison of formats** exists for prompts in general, not for retrieved memory: [Fmt] found GPT-3.5-turbo varying by up to 40 % on a code-translation task across plain text, Markdown, JSON and YAML, and larger models being more robust. It says format can matter and that the effect is model-specific; it does not say which format wins.
- **LongMemEval's reading stage** [LME §5.5, Figure 6] is the only measurement on memory items. Four combinations: natural language or JSON, with or without Chain-of-Note (the reader first extracts what is relevant from each item, then reasons). With oracle retrieval, CoN + JSON is clearly best; a poor reading strategy costs GPT-4o up to 10 absolute points; **JSON without CoN is not consistently better than plain text**. The exact values of Figure 6 were not visible in the page text. The prompt gives the items, then the current date, then the question.
- **What the systems do.** Zep's context string is two tagged blocks, facts and entities, each fact with its validity range ("FACT (Date range: from - to)") [Zep]. Letta renders each core memory block as its own tag with a description, metadata (`chars_current`, `chars_limit`) and a value [Letta-blocks]. Mastra's log is plain text: dated sections, two-level bullets, a priority marker per line, up to three dates per observation (written, referred to, relative) [Mastra]. Anthropic's own memory tool returns file text with line numbers and gives memory files no structure at all [A-MT].
- **For Quipu.** The `<record>` block with attributes (kind, date, project, origin, match, status) and labelled fields is the shape [A-LC] describes and close to [Zep]'s. Nothing read argues for JSON instead: the one measured JSON gain depends on the reading instruction, not on the syntax. What Quipu lacks is the reading instruction. Cost: none at write time; a sentence in the `mem_search` tool description. Applies without embeddings.

### 1.2 Order and count

- [LitM]: with 20 documents, GPT-3.5-Turbo answers 75.8 % when the relevant document is first and 53.8 % when it is tenth; closed-book it scores 56.1 %, so a relevant document in the middle did worse than no documents. Reader accuracy saturates early: 50 retrieved documents instead of 20 add about 1.5 % (GPT-3.5) and about 1 % (Claude 1.3). Repeating the query before and after the documents fixed key-value retrieval and barely changed multi-document QA.
- [FitM] (search summary only): attention is U-shaped over the prompt, and the bias toward the first position survives shuffling.
- [Rot] (vendor report, 18 models): accuracy falls as input grows; a single distractor lowers it and four lower it more; on LongMemEval the same question does better with a focused ~300-token context than with the full ~113k tokens.
- [LME] Table 10: with rounds as the unit and fact-expanded keys, GPT-4o scores 0.657 at top-5 and 0.720 at top-10 — more items helped there, but those items are single dialogue rounds from a 115k-token history.
- [A-CR] tested 5, 10 and 20 chunks and found 20 best for retrieval failure rate; that is a recall measure, not a reader measure.
- **For Quipu.** These studies used models of 2023–2024; whether models of 2026 still lose the middle was not found (see "Not established"). At Quipu's scale — up to ten previews of 300 characters — position is a small effect. The rule that follows cheaply: best hit first, never pad the list with weak hits (the relevance floor of §4.2 already does this), and when a superseded record is returned beside its replacement, put the replacement first (already done).

### 1.3 Previews or full text

- [LME §5.2]: compressing what is *returned* into summaries or facts lowers answer accuracy "because of information loss", except on multi-session questions; facts are best used as an index key that points at the fuller text.
- [LoCoMo] Table 3: with one reader, retrieving observations (assertions about a speaker) gives 41.4 F1, dialogue turns 31.7, session summaries 32.5; summaries had high retrieval recall and still did not help.
- [SWE-Ctx] Table 4 (Sonnet 4.5, 99 tasks): a correctly chosen *summary* of prior work gives 34.34 % resolved against 26.26 % with none and 27.27 % for the correctly chosen full trajectory; a summary chosen by the agent itself gives 22.22 %. Short and right is best; short and wrong is worse than nothing.
- [MemDev] §4.4: raw trajectories in context reduce steps by about 34 % and output tokens by 28 % against no memory, where five memory systems do not; the authors attribute it to process detail (failed attempts, test outcomes) that compressed memories drop. The price is 16–33 M input tokens against 6.45 M.
- [A-CE] recommends "lightweight identifiers" and loading on demand.
- **For Quipu.** The two-step shape (preview with id, `mem_get` for the full record) matches [A-CE] and the Claude Code index [CC-Mem]. The risk the evidence names is the 300-character cut: if the answer sits past the cut, the agent must spend a second call and may not. To test: full text for the top one or two hits, previews for the rest. Cost: tokens per search, measured by the eval already ("tokens read per question").

### 1.4 Time, provenance, staleness, ids

- [LME]: the question's date is given to the reader; time-aware retrieval (§4 below) is a separate gain. For knowledge updates the judge accepts an answer that names the new value even if it also mentions the old one. No explicit "prefer newer" instruction appears in the prompts that were visible.
- [Zep]: every fact carries when it became true and when it stopped, and a second pair for when the system learned and retired it; the context shows the validity range. Reported result on LongMemEval (vendor): 71.2 % against 60.2 % for full context with GPT-4o, with gains on temporal reasoning (45.1 → 62.4 %) and a loss on single-session-assistant questions (94.6 → 80.4 %).
- [Mastra]: three dates per observation.
- [A-LC]: ask for quotes first. [GA]: reflections cite the records they rest on.
- **For Quipu.** `status="current" | "out of date" replaced_by=…` is the right idea and is rare among the systems read. Two gaps. (a) The `date` attribute is the time the record was *written* (`hlc`), not the time of the events it describes; for a record merged or imported later they differ. (b) A record that is stale but was never linked as replaced is shown as `current` — which is exactly the measured failure. (b) is a write-side problem (§3). Asking the caller to cite record ids in its answer costs one sentence and makes wrong answers traceable in the eval.

## 2. What to store

### 2.1 Granularity

- [LME §5.2]: rounds beat whole sessions as the retrieval unit for a strong reader; facts and summaries as the *returned* unit lose information (above).
- [DenseX] (abstract): propositions — atomic, self-contained statements — retrieve better than passages, and prompts built from them answer better under a fixed budget. Dense retrievers only.
- [LoCoMo]: observations beat turns and summaries (numbers above).
- [Mem0]: one extracted fact per memory; the store for a conversation is about 7k tokens, against a graph of over 600k tokens for Zep on the same data (Mem0's measurement of a competitor).
- **For Quipu.** A record of What/Why/Where/Learned sits between a proposition and a summary. The evidence does not settle topic records against atomic facts for coding sessions — nothing read measures it there — so arm B of §12.2 stays an arm. What the evidence does say: whichever unit is indexed, keep a path to fuller text. Quipu's `sources` point at events kept for 14 days; after that the path is gone.

### 2.2 Key expansion and contextualisation

- [LME §5.3, Table 3]: indexing a round under "itself + extracted user facts" raises recall@5 from 0.582 to 0.644 (rounds) and 0.706 to 0.732 (sessions) on LongMemEval-M; on average over models +9.4 % recall@k and +5.4 % final accuracy. Using the facts *instead of* the text does not help, and keyphrases alone are much worse (0.282).
- [A-CR] (Anthropic's own measurement; codebases, fiction, arXiv and science papers; metric = 1 − recall@20): a model writes 50–100 tokens situating each chunk in its document, prepended before both embedding and BM25 indexing. Failure rate 5.7 % → 3.7 % with contextual embeddings, → 2.9 % with contextual embeddings and contextual BM25, → 1.9 % with a reranker added. The post gives **no BM25-only figure**; it says only that embeddings plus BM25 beat embeddings alone. Cost quoted: $1.02 per million document tokens with prompt caching. The same post says a knowledge base under about 200k tokens should simply go into the prompt.
- [D2Q] (abstract): predict the queries a document would answer and append them to it; approaches neural rerankers at index-only cost. [A-MEM] stores model-written keywords, tags and a context sentence beside each note.
- **For Quipu.** `keywords` (3–8 aliases, two in the user's language) is key expansion, and the explicit-fact contract is contextualisation done at write time rather than as a separate call. Both are already in the design and already moved the number (28 of 48 from keywords alone, §12.9). The untested variant with direct support is [D2Q]'s: two or three *questions* the record answers, in the user's language, indexed as a weighted field. It attacks "natural-language and Russian questions retrieve poorly" on the record side. Cost: output tokens in the existing call.

### 2.3 What not to store

- [CC-Mem]: Claude Code's auto memory saves four types (`user`, `feedback`, `project`, `reference`) and "skips anything it can derive from the codebase, such as architecture, file paths, or debugging fixes", and anything CLAUDE.md already says.
- [AGENTS] (SWE-bench Lite, 300 tasks; CTXbench, 138 tasks with developer-written files; four agents): model-generated context files change success by −0.5 % and about −2 % on average (not significant), developer-written ones by +2.4 % (not significant), cost rises 20–23 %, and "context files are not effective at providing a repository overview". With the repository's documentation removed, generated files gain 2.7 % — a retelling helps only when the original is absent.
- [MemDev] Table 2 (Claude Code on DeepSeek-V4-Flash, 133 tasks): memory raises resolved from 35.3 % to 36.8–41.6 % but breaks 4.8–9.9 % of tasks that were solvable; unrelated history raises harm (7.1 → 8.0 %) without lowering rescue. The named failure modes: compatibility mismatch, misapplied transfer, scope expansion, failure to revise.
- **For Quipu.** This is independent support for what the audit found: retellings of the repository and observations without a conclusion are noise, and noise is not free — it causes regressions. The `discovery` kind is where it concentrates (10 of 27 not useful).

## 3. Updating and forgetting

- **Zep / Graphiti** [Zep; Graphiti]: facts are edges with `t_valid`, `t_invalid` (when true) and `t'_created`, `t'_expired` (when known). On ingest a model compares the new edge with semantically related existing edges; on a contradiction the old edge's `t_invalid` is set to the new edge's `t_valid`. Nothing is deleted. Candidates are found with embeddings plus BM25 plus graph traversal.
- **Mem0, 2025** [Mem0]: for each extracted fact the top 10 similar memories are fetched and a model picks ADD, UPDATE, DELETE or NOOP. The graph variant marks conflicting relations invalid rather than removing them. On LoCoMo (10 runs, their judge): Mem0 66.88, Mem0-graph 68.44, **full context 72.90**.
- **Mem0, 2026** [Mem0-new] (vendor): the UPDATE/DELETE pass was removed because it was slow and "could overwrite or remove useful information". Extraction is one add-only call; old and new facts coexist and retrieval sorts them out. Their numbers: LongMemEval 67.8 → 94.4, knowledge-update questions 79.5 → 93.6, LoCoMo 71.4 → 92.5. Their PyPI page gives 91.6 and 93.4 for the same benchmarks.
- **LongMemEval** [LME]: knowledge update is one of five abilities. In the error analysis about 10 % of correct answers are update questions where the retriever found the new value and not the old — finding the newest is enough.
- **Generative Agents** [GA]: score = recency (decay 0.995 per hour since last retrieval) + importance (model's 1–10 at creation) + relevance (embedding cosine), each normalised, all weights 1. Reflection fires when summed importance passes 150: the 100 newest records → three questions → five insights that cite records. Ablation by human ranking: full 29.89, no reflection 26.88, no reflection or planning 25.64, nothing 21.21 (TrueSkill). The three retrieval terms were not ablated separately.
- **MemoryBank** [MemBank] (abstract): memory strength decays by a forgetting curve and is reinforced on recall. From memory, not re-read: strength increases and the clock resets when a memory is retrieved. No ablation of the curve was found.
- **A-MEM** [A-MEM]: a new note triggers a rewrite of its nearest neighbours' context, keywords and tags ("evolution"). Ablation on LoCoMo (GPT-4o-mini, F1): multi-hop 9.65 without links and evolution, 21.35 without evolution, 27.02 full.
- **Honcho** ([honcho.md](honcho.md) §4): dreams delete outdated rows and rewrite a bounded card; turned off for their LongMemEval runs, on for LoCoMo and BEAM.
- **For Quipu.** Three independent sources converge on "append, link, rank — do not rewrite in place": Zep by design, Mem0 by retreat, LongMemEval by its error analysis. Quipu's `supersedes` with the old record kept and ranked down is that. The failure Quipu measured is upstream: the writer did not *know* an older record existed, because it sees only the 40 most recent lines and whatever "related records" were shown. Both Zep and Mem0 solve it with a per-fact lookup of similar stored items before deciding; that lookup needs no embeddings — it is the step-4 candidate search of the merge ladder (top-5 full-text neighbours) used for a different question. Cost: zero model calls if the neighbours are fed into the existing call as "possibly outdated by this batch"; one extra call per batch if done as a second pass, which is what Mem0 abandoned. Decay and importance: no evidence strong enough to build on.

## 4. Retrieval without, or beyond, embeddings

### 4.1 BM25 numbers on the memory benchmarks

| Source | Data, unit | BM25 | Dense | Fused |
|---|---|---|---|---|
| [LME] Table 9 | LongMemEval-M as extracted, sessions, recall@5 / NDCG@5 | 0.634 / 0.516 | Stella 0.720 / 0.594; Contriever 0.723 / 0.634 | — |
| [LME] Table 9 | same, rounds | 0.472 / 0.352 | Stella 0.660 / 0.498; Contriever 0.589 / 0.454 | — |
| [AgentIR] Table 17 | LoCoMo, n = 1,982, Hit@1 / @5 / @10, MRR | 0.625 / 0.875 / 0.945, 0.735 | BGE-small 0.318 / 0.632 / 0.789, 0.464 | RRF 0.483 / 0.797 / 0.923, 0.625 |
| [AgentIR] Table 9 | LongMemEval-S, n = 500, sessions, R@5 / R@10 | 0.909 / 0.946 | 0.886 / 0.946 | RRF 0.929 / 0.977; with recency 0.924 / 0.978 |
| [Letta-bench] | LoCoMo, end-to-end, GPT-4o-mini agent with `grep` and file search over the raw history | 74.0 % | — | — |

- The two papers disagree on how far BM25 trails dense on LongMemEval: [LME] has it 9–19 points behind at recall@5 on the M set with a 1.5B-parameter embedder; [AgentIR] has it ahead of a 33M-parameter embedder at R@5 on the S set. Different haystack sizes, different embedders, different tokenisation ([AgentIR] uses Porter stemming). The safe reading: BM25 is within reach of small dense models on this kind of data and behind large ones.
- [AgentIR] explains BM25's lead on LoCoMo by short turns (median about 20 words) diluting dense embeddings. Its end-to-end accuracies are low (0.246–0.254 on LongMemEval) and it contains at least one impossible figure (a p-value of 1.08), so its retrieval tables are worth more than its QA tables.
- Two more BM25-only figures appeared in search results and were **not** read: a 0.982 recall@10 on LongMemEval-S (pgmnemo) and an 86.2 % against 95.2 % hybrid (agentmemory). Both are project-reported.
- **For Quipu.** No source shows a lexical-only memory failing for lack of vectors when the questions share words with the stored text. The gap opens when they do not — which is Quipu's Russian-question case and why expansion on both sides matters more than a vector stage.

### 4.2 Query rewriting and expansion

- [Q2D]: a model writes a pseudo-document for the query and it is appended to the query; BM25 gains 3–15 % on MS-MARCO and TREC DL. This is the lexical form of [HyDE], which itself needs a dense encoder and is out.
- [LME §5.4, Table 4]: a model extracts a time range from the question and the search is restricted to it. Recall on temporal questions: sessions 0.684 → 0.722, rounds 0.489 → 0.526 at recall@5 with GPT-4o; averaged +6.8 % and +11.3 %. With Llama 3.1 8B doing the extraction it does not help (0.677, 0.481).
- [AgentIR]: an additive recency bonus (α = 0.005, τ = 30 days) helped only temporal, knowledge-update and multi-session questions, whose gold sessions sit in the newest 20–27 % of the history.
- **For Quipu.** The caller of `mem_search` is a capable model, so expansion costs Quipu nothing: the tool can accept several queries (the keyword form, the same in English, a rephrasing) and optional `after` / `before` dates, and fuse the result lists. The eval already showed the effect of asking as an agent would (keywords alone: 23 → 28 of 48). What is missing is that the tool *asks for* it instead of hoping.

### 4.3 Fusion and reranking

- [RRF] (secondary sources): score = Σ 1/(k + rank) over the lists, k = 60 said to be uncritical. [AgentIR] is a caution: fusing a weaker list into a stronger one lowered Hit@5 on LoCoMo from 0.875 to 0.797.
- [A-CR]: a reranker takes failure from 2.9 % to 1.9 %. [Zep] offers RRF, MMR, mention frequency, graph distance and a cross-encoder.
- **For Quipu.** The ladder (all words → any word → trigrams) is a cascade, not a fusion: a later stage runs only when the earlier one is short. Rank fusion is the natural way to combine *several queries* in one call. Whether it should also replace the ladder is an open measurement; [AgentIR]'s result argues for keeping the cascade where the first stage is strong.

### 4.4 Graphs and learned sparse retrieval

- [Hippo] (abstract): an LLM-built knowledge graph plus Personalized PageRank; up to 20 % better on multi-hop QA, 10–30× cheaper than iterative retrieval. From memory: it links query entities to graph nodes with a retrieval encoder.
- [GraphRAG] (abstract): community summaries answer whole-corpus questions on datasets of about a million tokens.
- [SPLADE]: learned term expansion; from memory, it runs a BERT-class model on every document and query.
- **For Quipu.** All three need a neural encoder or many model calls per document. A project's memory is far below the scale where [GraphRAG] is aimed, and [A-CR]'s own advice for small corpora is to skip retrieval. Skip.

## 5. Agent-memory architectures: what is always in context, what is fetched

| System | Always in context | Fetched on demand | Embeddings needed |
|---|---|---|---|
| MemGPT / Letta [MemGPT; Letta-blocks] | System instructions; working context (core memory blocks, each with a label, description and character limit, editable by the agent); a FIFO of recent messages headed by a recursive summary | Recall storage (all messages) and archival storage, through function calls; a pressure warning at about 70 % of the window | Archival search yes |
| A-MEM [A-MEM] | Nothing by default | Top-k notes by cosine (k = 10 default, tuned to 40–50 per category in their runs) | Yes |
| Mem0 [Mem0; Mem0-new] | Nothing by default | Top memories; since 2026 semantic + keyword + entity signals fused; about 6.7–7k tokens per query | Yes |
| Zep [Zep] | Nothing by default | A context string of facts with validity ranges and entity summaries, about 1.6k tokens | Yes, plus BM25 and graph traversal |
| LangMem [LangMem] | A profile document or optimised system prompt, if configured | Collections searched by key, similarity or metadata filter; written in the hot path or in the background | For similarity search |
| Mastra observational memory [Mastra] | The whole observation log — no retrieval at all; stable prefix for prompt caching | — | No |
| Claude memory tool [A-MT] | Only an injected instruction to view the memory directory first | Files, read by the model with `view`; the application stores them | No |
| Claude Code [CC-Mem; A-CE] | CLAUDE.md files (target under 200 lines each); the first 200 lines or 25 KB of the auto-memory index `MEMORY.md` | Topic memory files; path-scoped rules when matching files are touched; the repository itself through glob and grep | No |
| Honcho ([honcho.md](honcho.md) §5–7) | Summary, peer card, a slice of conclusions | The dialectic agent | Yes |
| Quipu (DESIGN.md §5) | A block of at most 3,200 characters: header, card, own summary, other sessions, record titles | `mem_search` previews, `mem_get`, `mem_timeline` | No |

Three things stand out for Quipu.

- **The systems that need no embeddings are the ones built by or on top of the model vendors' own guidance**: files, an index, and the model's own search. Letta's file-and-grep agent scoring 74.0 % on LoCoMo against Mem0's reported 68.5 % [Letta-bench] is a vendor's number, but it is the same shape as Quipu.
- **Measured effect of the memory tool** [A-CM]: on Anthropic's internal agentic-search evaluation, memory tool plus context editing improved performance 39 % over baseline, context editing alone 29 %. An internal set, no details.
- **Mastra's result** (vendor): a log small enough to stay in context scored 84.23 % on LongMemEval-S with GPT-4o and 94.87 % with gpt-5-mini, against 60.2 % for the raw history. Compression of about 6× is what makes that possible. It supports the session-start block as a real lever when it is dense — and says nothing about a block of titles.

## 6. Memory for coding agents

- **Instruction files.** [AGENTS], above: no significant gain in task success from repository context files, 20–23 % more cost, 2.5–3.9 more steps; agents do follow the instructions in them; overviews do not shorten the path to the right files. The authors' advice: only requirements that are not already in the repository. Preprint, four agents, Python-heavy tasks.
- **Repository maps.** Aider sends a ranked map of files and key symbols within a budget of about 1k tokens [Aider]. The page states no measured effect, and none was found.
- **Experience reuse.** [SWE-Ctx], above: the value of prior experience depends almost entirely on selecting the right one (34.34 % with oracle summaries, 22.22 % with self-selected ones, 26.26 % with none). [MemDev], above: +1.5 to +6.3 points resolved from five memory systems, harm on 4.8–9.9 % of tasks, and memory improves line- and edit-level localisation rather than finding the file (file recall beat the baseline in 2 of 18 settings, edit recall in 16). `claude-mem` was the best of the five under relevant and repository history (41.6 % and 42.6 %).
- **Multi-session hygiene.** [Dream-SWE] (abstract; one author; the first run was null): tasks whose later sessions need non-inferable evidence from earlier ones, scored by hidden tests. No memory 21/180, verbatim event memory 82/180, hosted Mem0 storing text literally 97/180. The author claims no ranking among the memory conditions. It suggests that for coding, *having the exact earlier text* matters more than how cleverly it is organised.
- **Procedural memory.** [AWM]: workflows induced from successful trajectories, with example-specific values replaced by variables, raise WebArena success from 23.5 to 35.5 and cut steps (5.9 against 7.9); text and code forms perform the same. [ExpeL] (abstract): insights plus retrieved past trajectories. Both are web or game agents; no coding-agent replication was read.
- **Anthropic's own pattern** [A-MT]: for multi-session software work, a progress log, a feature checklist and a startup script, read at the start of every session and updated at the end; mark work done only after verification.
- **For Quipu.** (1) The session summary's `next_steps` and `accomplished` are the progress log of [A-MT]; that part of the block has vendor guidance behind it, record titles do not. (2) Retrieval precision is worth more than recall for a coding agent: a wrong memory costs tasks. That argues for the relevance floor, the `match` attribute, and the "nothing matched all words" warning — which exist — and against padding. (3) The "bugfix" and "config" kinds are the line-level detail [MemDev] says memory is good for; "architecture" and "discovery" are the overview [AGENTS] says is not.

## 7. Evaluation

### 7.1 The benchmarks

- **LoCoMo** [LoCoMo]: 50 conversations in the paper (the public set used by vendors has 10), about 9k tokens each in the paper's Table 5 and 16–26k as measured by Zep; 7,512 questions in five categories; human F1 87.9, best RAG setting 41.4.
- **LongMemEval** [LME]: 500 questions, seven types over five abilities; S is about 115k tokens (~50 sessions), M is 500 sessions (~1.5 M tokens). GPT-4o falls from 0.870 with the evidence alone to 0.606 with the full S history. The GPT-4o judge agrees with human experts on 98 % of 210 checked items (0.90 on preference questions, 0.97 on abstention).
- **BEAM** [BEAM] (abstract): 100 conversations, 2,000 questions, up to 10 M tokens, ten abilities including contradiction resolution and event ordering.
- **MemBench** [MemBench] (search summary): factual and reflective memory, participation and observation scenarios; accuracy, recall, capacity, time.
- **For coding:** [SWE-Ctx], [MemDev], [Dream-SWE] above — all score by running tests, not by a judge.

### 7.2 Known problems

- **Wrong answer keys and a lenient judge** [Audit] (one party, method public): 99 of 1,540 LoCoMo questions have a key that is wrong (6.4 %), 24 of them by speaker attribution; the ceiling for a perfect system is about 93.6 %. The standard gpt-4o-mini judge accepted 62.81 % of deliberately wrong but on-topic answers; it caught specific errors (a wrong name or date) about 89 % of the time and passed vague answers about two thirds of the time.
- **Full context beats the memory systems on LoCoMo**: 72.90 against 68.44 for the best Mem0 variant in Mem0's own paper [Mem0], because the conversations fit in the window.
- **Vendors dispute each other's numbers.** Mem0 reported Zep at 65.99 on LoCoMo; Zep reran it and reports 75.14 ± 0.17, naming three setup errors in Mem0's run [Zep-blog] (the same page's description says "24 %" where its text says about 10 %). Letta says it could not find a way to load LoCoMo into MemGPT as Mem0 claims to have done, and that Mem0 did not answer [Letta-bench]. [Audit] lists unresolved reproduction issues against Mem0, EverMemOS and Zep.
- **LongMemEval-S now fits in a context window** (115k tokens), so it too is becoming a reading test [Audit; Zep-blog]. Reported scores above 90 % ([Mastra] 94.87, [Mem0-new] 94.4, Honcho 90.4–92.6) come from vendors with different answering models.
- **Judges are not deterministic** [Judge] (preprint): the same judge at temperature 0 flips its verdict on about 5 % of items between runs, about 40 % on close calls; between a fifth and three quarters of adjacent leaderboard positions cannot be told apart. Mem0 states ±1 point from judge inconsistency [Mem0-new]; Mastra says its lead over the oracle baseline is inside run variance and that a 30-question category is volatile [Mastra].
- **The answering pipeline dominates.** [LME]'s reading strategy alone is worth up to 10 points; [AgentIR] gets 0.25 on LongMemEval with retrieval recall of 0.95. End-to-end scores from different harnesses are not comparable.

### 7.3 What a small in-house eval needs

- **A fixed question set.** Every Quipu run so far drew different questions (§12.9). With different questions, the comparison is between samples, not systems.
- **Enough questions, compared in pairs.** My arithmetic, not from a source: at 48 questions and about 62 % correct, one standard error is 7 points (3.4 questions), so a 95 % interval is about ±6.6 questions; at 96 questions it is ±9.7 points. A difference of two or three answers is invisible in either. Comparing two arms *on the same questions* and counting only the questions whose verdict changed (a paired sign test) is the only way a set this small can show anything.
- **Retrieval-only metrics first.** Label once which records hold each answer; hit@k and MRR then need no model and have no judge noise. This is how [LME] and [AgentIR] separate retrieval from reading, and DESIGN.md §12.1 already plans it.
- **Several runs and a second judge family** for anything end-to-end [Judge]; report the range. Quipu's ±2 of 60 is in line with the ~5 % flip rate [Judge] reports.
- **Question types that match the measured failures**: update (old value is the trap), cross-language, natural-language paraphrase, abstention, cross-session. [LME]'s types are the template; §12.1 has them.
- **Adversarial check of the judge** [Audit]: feed it plausible wrong answers and count how many pass. Cheap, and it calibrates "partial".
- **Coverage as its own number**: half of Quipu's misses are "never recorded". The share of gold facts stored at all (Honcho's CoverageBench idea, [honcho.md](honcho.md) §8) separates the write side from the read side.
- **Harm, not only help** [MemDev]: for a coding memory, count answers made *worse* by what was retrieved — the stale-fact answers are this category.

## For Quipu, in order

Ordered by how likely each is to move a measured number, and by cost.

1. **Make the eval able to see a change (the eval).** Number: judge ±2 of 60; recall 29–31 of 48 across runs with different questions. Change: one frozen question set, three runs per arm, paired comparison, hit@5 and MRR computed without a model, a second judge on a sample, and a wrong-answer probe of the judge. Evidence: [Judge], [Audit], [LME], §7.3. **Status: partly.** §12.0–12.1 specify most of it; §12.9 says the runs so far were single and on different sets. Until this is done, items 2–8 cannot be told from noise.

2. **Find the record a new fact outdates, at write time (the merge ladder and the compression prompt).** Number: every wrong answer is a stale fact. Change: before the write call, for the topics the batch touches, fetch the top lexical neighbours from *any* session — the ladder's step-4 candidate search — and show them as "may be outdated by this batch", so `supersedes` can be filled; after the call, a record whose token overlap with an older one is high but below the merge threshold and which has no link is flagged for the consolidation pass. Evidence: [Zep] and [Mem0] both do a per-fact neighbour lookup; [Mem0-new] and [LME] say keep both and link. **Status: partly.** `supersedes`, ranking down and "replacement first" exist; the model sees the 40 most recent lines and some related records, which is why one stale answer remained.

3. **Let one search carry several queries and a date range (the search ladder).** Number: natural-language and Russian questions retrieve poorly; half the misses are "stored but not retrieved". Change: `mem_search` takes a list of queries and optional `after` / `before`; lists are fused by rank; the tool description asks for a keyword form, an English form and a paraphrase. Evidence: [Q2D] +3–15 % for BM25; [LME] time-aware expansion +6.8–11.3 % recall; Quipu's own 23 → 28 from keyword queries. Caution from [AgentIR]: fusion can dilute a strong list, so measure against the cascade. **Status: not done**, as far as §5.2 describes a single query.

4. **Index each record under the questions it answers (the record's fields and the compression prompt).** Number: same as 3, from the record side. Change: a `questions` field of two or three questions in the user's language, weighted like `keywords`. Evidence: [LME] key expansion +9.4 % recall, +5.4 % accuracy; [D2Q]; [A-CR]'s contextual BM25. **Status: partly.** `keywords` with the two-in-the-user's-language rule is the same idea and is built; questions are the untested variant. Run it as an arm; drop it if hit@5 does not move.

5. **Stop writing what the repository already says, and gate `discovery` (the compression prompt and a post-filter).** Number: noise 20 %, 10 of 27 `discovery` records not useful against 4 of 33 for other kinds. Change: a `discovery` record with an empty `learned` (no conclusion) is dropped locally after the call; `discovery` is kept out of the session-start block. Evidence: [CC-Mem]'s rule, [AGENTS] (overviews do not help; +20 % cost), [MemDev] (noise raises harm). **Status: partly.** The prompt forbids it; the local filter is listed as an arm in §12.2 for other kinds.

6. **Tell the reader how to read, and give records an event date (the `<record>` output format).** Number: the wrong and partial answers (10 partial of 48). Change: (a) one instruction in the search header or tool description — list what each record says about the question, prefer `status="current"` and the newest date when records disagree, cite record ids; (b) a second date attribute for when the described events happened, and an age in words; (c) full text for the top one or two hits. Evidence: [LME] reading strategy worth up to 10 points, and structured format helping only with it; [A-LC] quotes-first and metadata tags; [Zep] and [Mastra] dates; [LME] and [LoCoMo] on information lost to compression. **Status: partly.** Tags, status, `replaced_by`, `match` and the header warnings exist and agree with the guidance; the reading instruction, the event date and the full-text-for-top-hits variant do not.

7. **Keep the session-start block to rules, state and an index, and measure it (the session-start block).** Number: none yet — "how often the agent searched without being told" (§12.1) is unmeasured. Change: order the block as standing instructions, then the session summary's next steps, then titles as an index; run the arms of §5.1 including "no block". Evidence: [AGENTS] (no gain from context files, instructions are followed, overviews are not useful), [A-MT] progress-log pattern, [CC-Mem] index of 200 lines, [SWE-Ctx] and [MemDev] on the cost of irrelevant context. **Status: partly.** The block is small and title-only already; the measurement and the "no block" arm are not there.

8. **Keep the evidence behind a record reachable (the record's `sources`).** Number: half the misses are "never recorded" — the detail was in the events and not in any record. Change: `mem_get` can show the source events while the 14-day archive holds them; measure whether a longer archive, searchable as a last ladder step, recovers "never recorded" answers. Evidence: [MemDev] (raw trajectories −34 % steps), [Dream-SWE] (verbatim memory 82/180 against 21/180 with none), [LME] (facts as keys, fuller text as value). **Status: partly.** Events are archived and cited; they are not searchable or returned.

Not on this list, on purpose: embeddings, graphs, learned sparse retrieval, an importance score, a forgetting curve, a destructive UPDATE/DELETE pass, a model-based reranker. Each is either impossible without an encoder or without evidence that would justify its cost here.

## Not established

- **Whether current models still lose the middle.** [LitM] and [FitM] tested 2023–2024 models. No measurement on 2026 models was found. [Rot] says length and distractors still hurt in 2025, which is a different claim.
- **Which markup is best for retrieved memory.** No source compares XML-style tags, JSON and Markdown for *memory items* on a current model. [LME] compares JSON with plain text on 2024 models; [Fmt] is about prompts in general. Anthropic recommends tags and publishes no comparison. The "up to 30 percent" for query-at-the-end [A-LC] has no published method.
- **How many items to return.** [LitM], [LME] and [A-CR] point in different directions for different units and metrics. No source gives a number for short records.
- **Cross-language lexical retrieval.** Nothing read measures a question in one language against records in another without embeddings. Quipu's keyword rule rests on its own single test (§3.6) and the 28-of-48 run.
- **Topic records against atomic facts for coding sessions.** Unmeasured anywhere that was read.
- **Importance scoring and forgetting curves.** [GA] never ablates importance alone; [MemBank]'s curve has no ablation in what was read. Both are widely repeated as if established.
- **Mem0 against Zep against Letta on LoCoMo.** 65.99 or 75.14 for Zep; whether MemGPT was really run; all three are parties. The one figure nobody disputes is that full context scored 72.90 in Mem0's own table.
- **Every score above 90 % on LongMemEval or LoCoMo** ([Mem0-new] 94.4 and 92.5, with 93.4 and 91.6 on its PyPI page; [Mastra] 94.87; Honcho 90.4 and 89.9). Vendor-run, different readers and judges, no independent reproduction found. [Audit] puts LoCoMo's ceiling near 93.6 %, which a 92.5 would nearly touch.
- **The LoCoMo audit itself** [Audit]: one party, and the 62.81 % judge-leniency figure is one test. A second paper is said to corroborate a wrong key; it was not read.
- **Zep's LongMemEval table** has an identical row for two different models [Zep, Table 3] — probably a copy error — and states both 10 and 20 as its retrieval size.
- **[AgentIR]** reports a p-value above 1 and two different accuracies for the same configuration in different tables. Its retrieval numbers are used here; its conclusions are not.
- **BEAM's per-model numbers** came from the project page through a search summary, and the ten abilities were not listed on the abstract page. Honcho's BEAM figures ([honcho.md](honcho.md) §8) are vendor numbers.
- **Aider's repository map** has no published measurement on its documentation page.
- **Figures 5 and 6 of [LME]** were not visible as numbers; "up to 10 absolute points" is the paper's text.
- **From memory, not re-read:** how [Hippo] links query entities to the graph, that [SPLADE] needs a BERT-class encoder, MemoryBank's reinforcement rule, and the exact [RRF] formula (secondary sources agree on it).
- **The coding-memory benchmarks** ([MemDev], [SWE-Ctx], [Dream-SWE]) are all 2026 preprints, each with one agent or model family. They agree with each other on direction — selection and applicability matter more than volume — and none has been reproduced.
