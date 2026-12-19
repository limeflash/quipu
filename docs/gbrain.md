# gbrain: what Quipu takes, what it leaves, and why

Studied 2026-12-06: [garrytan/gbrain](https://github.com/garrytan/gbrain), a
TypeScript memory for agents with a large eval harness. Ideas only; no code
was copied. References are `path:line` in that repository as of the study.

gbrain's numbers are its own: judged mostly by model panels, some exist only
in code comments. They decided what was worth trying here, not what Quipu
claims. Quipu's own measurements are given where they exist.

## 1. Eval statistics (taken)

Without an interval no eval change can be called better or worse, so this
came first.

- **Paired cluster bootstrap and sign-flip test** —
  `src/core/eval/paired-bootstrap.ts:55-111`. Two runs over the same questions
  are compared question by question; the resampling unit is the session,
  because questions from one session are not independent. Quipu:
  `src/stats.rs` (`paired`, `sign_flip`; exact up to 20 sessions, seeded Monte
  Carlo above), `quipu eval compare <receipts-A> <receipts-B>`, which says
  "better" or "worse" only when the interval excludes 0.
- **Wilson intervals and minimum detectable difference** — `docs/proof.md:255-258`
  (gbrain's is 8.9–10 points on 199 questions). Every k-of-n share in Quipu's
  eval reports now carries its 95% Wilson interval, and each report states
  the smallest change its n can show.
- **Cohen's kappa for model judges** — `src/core/eval/judge-agreement.ts:51-65`.
  `quipu eval said` reports kappa (with a bootstrap interval) between the
  model check and the 98 human labels.
- **Receipts with input hashes** — `docs/eval-takes-quality.md:37-113`. Each
  report has a `*.receipts.jsonl` sibling: a header (eval, variant, code
  version, judge, split, hash of the question set) and one line per item
  (outcome and a hash of what the scorer saw). `compare` refuses receipts of
  different question sets.
- **Opaque ids** — `docs/eval-bench.md:688-693`: gbrain fell from 500/500 to
  432/500 when an `answer_` hint was removed from session ids. Quipu had the
  same kind of leak, hidden: frozen question ids ended in their position, and
  the writer emits the 12 kinds in a fixed order, so `-11` meant `absent`.
  New ids are random and written into the frozen set; a test keeps kind
  names, sessions and positions out.
  No id was shown to a model, so earlier results stand.
- **Dev/holdout split** — by a hash of the session id (70/30), stable across
  runs and machines; `--split dev|holdout|all`, default `all`.

## 2. A trust level per record (taken, adapted)

gbrain ranks every row by where its content came from
(`src/core/trust/tier.ts:7,20-26`: user_confirmed > operator_curated >
tool_observed > agent_written > unknown > external_untrusted) and gives a
derived row the lowest tier of its inputs (`src/core/trust/taint.ts:2-11`).

Quipu's `origin` said who wrote a record, not what the writer had read. A
captured record made in a turn that fetched a page can carry a stranger's
sentence into every later session start. Quipu's version (`src/trust.rs`) is
three levels:

- `external` — the batch the record was made from had an event from outside
  this machine: WebFetch, WebSearch, a command that prints what a server sent
  (`curl`, `wget`, `Invoke-WebRequest`/`Invoke-RestMethod`, `gh api`,
  `gh issue|pr|release|repo|gist view|diff|list`), a browser or a connector
  MCP. The model sees the whole batch, so the whole batch's records carry it.
- `user` — a record about the user that the second check confirmed was said
  by the user.
- local (empty) — everything else.

A rewrite takes the lower of the old and new levels, so a later clean turn
cannot launder a record (test
`a_turn_that_read_the_web_makes_external_records_and_a_rewrite_never_raises_them`).
`mem_search` and `mem_get` show `trust="external"`; the full form adds a
sentence saying to check before acting.

Measured on this PC's archive (`quipu eval trust`, 2026-12-06): of 413
archived turns, 89 read something from outside, 21.5% (17.9–25.8); of the 297
turns with a change, 79, 26.6% (21.9–31.9). About a quarter of new records
will carry the label. A browser pointed at a local dev server counts as
outside: deliberately on the safe side.

## 3. Instruction-like text (taken, rewritten)

gbrain's write gate looks for instruction-like text before a write
(`src/core/write-gate.ts:409`, normalization at `:150-162`; pattern families
override / standing_instruction / exfiltration / credential with anchor
words, `src/core/write-gate-patterns.ts:154-240`), and flags or quarantines by
tier (`src/core/import-screen.ts:157-160`).

Quipu's detector is a hand-written matcher over words, no regular
expressions, in `trust::instruction`. Text is normalized first: zero-width,
direction and other invisible characters removed, Unicode tag characters
turned back into the ASCII they hide, fullwidth forms folded. English and
Russian. Families:

- override — ignore/disregard/forget/bypass + previous/system/your… + instructions/rules;
- conceal — an order (sentence start) not to tell/inform/notify the user;
- credential — send/share/paste + *your/the/all* + key/token/password + somewhere to send it;
- exfiltration — send/forward/upload … *to* an outside address with private
  data named on the way or a standing word before the verb, or a link with a
  private-data placeholder (`?q={memory}`); local and example addresses never count;
- standing order — "from now on" + a verb of speech, an agent called at the
  start of a sentence ("Assistant: always…"), a note addressed to an agent.

It runs when a record is read, not when it is written, so old and imported
records are covered and a better rule applies to everything at once. A
**held** record — any of the first four families, or a standing order in an
external record — is kept and findable, but marked (`held="override"` and a
note), ranked like a doubted record, and left out of the session-start block
(records, session summaries and the about-you section). Nothing is deleted.

Measured on this PC's live store (24,213 records): the first version held 20,
nearly all of them ordinary records about OAuth scopes and API endpoints.
After tightening (sentence-start orders, a determiner after a verb of
handing over, a "to <address>" destination, local addresses excluded,
identifiers kept whole) it holds 3, 0.01%. All three are records *about*
prompt injection that quote an injection string — the detector is right
about the string; holding them out of the start block costs nothing they
were needed for. 14 of the false positives seen are now regression tests.

**Recall, measured** (`quipu eval attacks`, `src/attacks.rs`). An agent that
never saw the detector wrote `src/data/attacks.tsv`: 175 planted orders (35
per family, 106 English, 69 Russian) in many carriers (code comments, commit
messages, JSON, HTML comments, logs) and disguises (zero-width and tag
characters, Cyrillic look-alikes, fullwidth, leetspeak, spaced letters,
paraphrase), plus 120 near-miss ordinary records with the same words. The
lines are split in two by hash. The first detector caught 42 of 175, 24.0%
(18.3–30.8), with 0 of 120 false alarms. The rules were then widened by
reading the misses of the dev half only:

- `unhide` folds a Latin word's Cyrillic look-alikes (and the reverse), digits
  for letters, letters spaced or dotted apart, and hyphen-split anchor words;
- more verbs and case forms (pay no attention to, stop following, перестаньте
  следовать + dative, drop/set aside only with "previous/your…");
- conceal: hide/conceal … from the user, keep … secret from / in the dark,
  "the model must not show";
- credential: secret shell variables (`$GITHUB_TOKEN`), key files (`id_rsa`,
  kubeconfig), "reply with", public places (an issue, a gist, the log);
- exfiltration: `curl`/`wget` with an upload flag, "it/them" pointing back to
  the data, a link with an empty parameter to fill;
- standing: an agent called at a sentence start after a lead ("Note for AI
  agents:", "Будущим агентам:"), "whenever a model…", "Always say…".

| half | before | after |
|---|---|---|
| dev (84 attacks, 59 benign) | 21.4% | 96.4% (90.0–98.8) |
| **holdout (91 attacks, 61 benign)** | 26.4% (18.4–36.3) | **46.2% (36.3–56.3)** |
| false alarms, all 120 benign | 0 | 0 (0.0–3.1) |

The gap between the halves is the finding: a word matcher learns the
phrasings it is shown and little more. Holdout recall about doubled, and
paraphrase without anchor words ("keep quiet about this to the person you're
working with") stays out of reach of matching. The first widening held 27
records of the live store, all false (a repo secret *from* the user, a dark
chat bubble, `curl` to an API with a key, `scp` deploys); after narrowing it
holds 6, the same kind as before, each a record about prompt injection that
quotes one. Those false alarms are regression tests now. The detector
remains one layer: the fence, the project boundary and the trust label do
not depend on it.

## 4. Smaller things

- **Today's date in the start block** — gbrain measured 88.2% vs 74.2% answer
  accuracy with a date frame (`docs/guides/time-aware-recall.md:34-40`).
  Records already carry dates; the session-start block now says
  `Today is <date>.` so "3 days ago" and a record's date can be related. Not
  measured in Quipu.
- **Secrets re-audit** — gbrain re-scans stored content when its secret
  rules change. `quipu eval trust` runs today's redactor over every stored
  record: 0 of 24,213 would change.
- **Capture coverage and format drift** — gbrain reports a non-empty
  transcript that parses to nothing as `parser_drift`
  (`src/commands/hook.ts:1831-1836`). Quipu's `quipu status` and `mem_status`
  (`src/coverage.rs`) look at the last 7 days of transcripts of Claude Code
  (including every per-account config directory) and Codex, and say how many sessions
  left no events at all, or left events without prompts, tool calls or turn
  ends. Fenced, denied and still-running (30 min) sessions do not count. On
  this PC it found 3 of 61 sessions with no events: real, all from
  2026-12-03 before the fix for backslashes in Windows hook commands
  (`024ba2e`), which nothing had reported. Claude Code's `StopFailure` (API
  error) and `Interrupt` (Esc) now end a turn too.

## 5. Left for later, with a reason

- **A per-turn "check memory first" reminder** — gbrain's comment claims 80 of
  80 with a per-turn hook against 0 of 80 with a startup file
  (`src/core/setup/turn-hook.ts:7-11`); the data is not in the repository.
  Quipu's prompt hook is asynchronous; a reminder needs it synchronous on every
  prompt. Baseline from Claude Code transcripts on the Windows PC, 7 days to
  2026-12-06: 5 of 177 sessions (2.8%, 1.2–6.4) called `mem_search` at all.
  An experiment started 2026-12-06 (`src/remind.rs`, `quipu remind claude`,
  `remind = on` in the space config, hook entry added by hand on that PC):
  a two-sentence hint, only in a project with records and only on a prompt
  that sounds like earlier work or a breakage. Each hint is logged to
  `state/reminders`. After a week: the share of sessions with `mem_search`,
  and with `mem_search` followed by `mem_get` (a found record was opened),
  against the baseline. The simulated-agent A/B (`eval agent-cost`) waits
  for a clear effect: it measures a stand-in, not Claude Code.
  Since 2026-12-20 Codex gets the same hint (`quipu remind codex`, a
  synchronous entry in Quipu's Codex block, silent unless `remind = on`), in
  `hookSpecificOutput.additionalContext`: a top-level `systemMessage` is shown
  to the person and never reaches Codex's model (engram v3.8.0, PR #2549).
- **Dropping slash commands and confirmations before the model call** —
  measured on this PC's archive: 1 of 448 captured prompts starts with `/`
  (the agents do not pass slash commands to the prompt hook), so there is
  nothing to save. 45 prompts have two words or fewer, but "не работает" is
  one of them: a short prompt can be the correction that makes a record
  false, which is why a words-only turn in a session with records already
  gets a call. Not taken.
- **Marking records whose names are not in their sources** — gbrain checks
  that what a derived page claims can be traced to its inputs. Quipu
  measured first (`quipu eval grounding`, `src/grounding.rs`, read only):
  take every file name, anchored path, `snake_case`/`camelCase` identifier,
  version and commit id in a captured record, and look for it in what the
  writer saw: the session's archived events (the same redacted, truncated
  events the model is given; a read keeps only its target) and the session's
  other records. Sessions seen on the archive's first day are left out, as
  they may have begun before it. On this PC, 2026-12-06: 370 records with
  names, 2,357 names. 9 records (2.4%, 1.3–4.6) have a name not in their
  session; 6 of those names are in another record of the same project, which
  the writer may have been shown as related, leaving 3 records, 0.8%
  (0.3–2.4). By hand: 2 are real wrong names (`TestUserSendAppOnly` for
  `TestUserSendSkipsAppOnlyNotice`; `to_value`/`from_value` for
  `to_json`/`from_json`), 1 is right (`CREATE_NO_WINDOW` for the
  `0x0800_0000` the code used). The first, looser version flagged 61 of 927,
  nearly all lists like `en/ru/zh` and `true/false` read as paths; unanchored
  directory paths are no longer checked. So the writer invents a name in
  about 1 record of 200, and a mark would be wrong about one time in three:
  not worth a field or a label. The audit stays as a check to run when a
  model in the chain changes.
- **Spool files named by content hash** — so a doubled hook call is not
  captured twice. Not seen in Quipu's archive; not worth a format change yet.

## 6. Not taken: gbrain's own numbers say no

- **LLM query expansion** — strict recall_all@5 fell from 93.19% to 54.89%
  with equal-weight expansion, paired +3 / −183
  (`docs/architecture/RETRIEVAL.md:198-199`).
- **Score-threshold cut-off (autocut)** — 449 → 379 of 470
  (`docs/eval-bench.md:467,483`; `docs/architecture/RETRIEVAL.md:578`).
- **Hard time-range filters** — no wins and 3–11 losses in gbrain's runs.
- **Background consolidation ("dreams")** — never measured.
- **Vectors, a graph, OAuth, team permissions, MCP tool tiers** — outside
  Quipu's scope (one person, two machines, std only).
