# Quipu memory — design

Status: **approved by the owner on 2026-11-23** with the proposals in §11, except §11.1 (AEAD on macOS), which waits for a cross-machine spike before sync is built. Open points found after the first draft are marked **Open** where they belong (§4.1, §7.3).

Inputs: [PLAN.md](PLAN.md) (questions 1–10, baselines), [lessons.md](lessons.md) (constraints C1–C9, numbered as in its last section), [honcho.md](honcho.md), [engram.md](engram.md). Upstream `path:line` citations are quoted through those notes, which hold the commit they refer to.

How to read it: every decision has a **Source** (a note, a measurement, an upstream line) and a **Rejected** line. A number without a source is a starting value to be tuned on the eval set, and is marked *(tune)*. Nothing here claims to be better than quipu-archive; §12 says how that will be measured.

Contents: [0 Shape](#0-shape) · [1 Data model](#1-data-model) · [2 Capture](#2-capture) · [3 Compression](#3-compression) · [4 Storage and search](#4-storage-and-search) · [5 Recall](#5-recall) · [6 Sync](#6-sync) · [7 Security (question 10)](#7-security-question-10) · [8 Reasoning layer (question 7)](#8-reasoning-layer-question-7) · [9 Models (question 8)](#9-models-question-8) · [10 Interfaces (question 9)](#10-interfaces-question-9) · [11 Decisions the owner has to make](#11-decisions-the-owner-has-to-make) · [12 Eval harness](#12-eval-harness) · [13 Order of work](#13-order-of-work)

---

## 0. Shape

One binary, `quipu`, std only. Everything is files under one directory per **space**:

```
~/.quipu/<space>/            space = personal | work | …   (hard partition, §1.1)
  config                     the only configuration file; read the same way by every entry point
  spool/                     one redacted file per hook event (machine-local)
  events/                    consumed events, kept 14 days (machine-local)
  log/<machine_id>/          append-only record segments: the source of truth; the unit of sync
  index/                     derived, rebuildable: id map, full-text runs, per-project heads
  sync/                      cursors, acks
  state/                     model-chain state, call log, answers of a part that waits, parked batches, permissions that wait
```

```
hook (≤ 50 ms, no network, no store)  →  spool  →  drain (model chain)  →  log  →  index
                                                                         ↘ sync: encrypted packs ⇄ dumb bucket ⇄ other machine
SessionStart hook  ←  index/head      MCP read tools  ←  index + log
```

Three properties hold everywhere and are tested (§12):

1. **One write path.** Captured, imported and derived records all become record versions appended to `log/`. Indexes and sync see every record because there is no other door (lessons.md, agentmemory row 4).
2. **No server, no daemon, no lock that decides correctness.** Processes cooperate through atomic `rename`, as the fork's spool does (engram.md §2.2, `spool.go:29-49`, `drain.go:207-223`). Source for "no long-lived worker": lessons.md, claude-mem rows 8–9 (4 orphaned-socket deadlocks, 273 restarts).
3. **A process opens exactly one space.** No function takes two.

---

## 1. Data model

### 1.1 Scopes

| Scope | What it is | What lives there |
|---|---|---|
| **Space** | A directory, a key, a remote, a model chain. `personal` and `work` are different spaces. | Everything. Nothing is shared between spaces: no file, no key, no remote, no provider. |
| **Project** | One repository, identified across machines (§1.2) | Records, session summaries, the project card |
| **User** (inside a space) | The person | The user card; records with no project |
| **Machine** | A random 64-bit `machine_id` created per space at install | Spool, event archive, indexes, cursors, model state, call log, hot-file and command statistics |
| **Session** | The agent's session id | Events; one evolving summary per (session, project) |

- **Decision:** work/personal is the space, not a field. **Source:** lessons.md "What hurt" row 3; C8; honcho.md §10.2 last item (Honcho scopes are projections: an unscoped query sees everything, `scopes.mdx`); engram.md §7.4 (the pull side is filtered only by the server; `scope=personal` still syncs). **Rejected:** a `scope`/`org` column with filters (engram `store.go:14128-14136`, `detect.go:140-142`) — a filter is a convention, and one missing `WHERE` leaks.
- How a process learns its space: the installed hook and MCP command lines carry `--space <name>`. A separate work instance of Claude has its own settings directory (its own `CLAUDE_CONFIG_DIR`), so its hooks are installed with `--space work`. There is no default space and no detection: a missing or unknown `--space` exits without writing (C: "a wrong target must fail loudly", lessons.md agentmemory row 5).
- Guard against the wrong repository in the wrong instance: each space's config may list `deny_remotes` patterns (e.g. the work Git host or organisation). The hook drops an event whose project matches, before disk. This is a second fence, not the partition itself. Work folders that are not repositories with a remote (found on a Windows machine, 2026-12-03: none of the work folders there is a git repository) are named with `deny_paths` (absolute folders, `~/` allowed and read for each home folder there is, since Git Bash may have a `HOME` beside the Windows profile, `*` within a part; symlinks resolved, case ignored); the same rules apply to them, in the hook, `quipu context` and `quipu mcp`. The check reads the hook payload itself, before anything is cut or redacted: the session's cwd, every path argument of the tool, every path in a prompt (also in the reminders in front of it, and the file or folder that `@file` hands over, if it is there: no call tells of it), and every path in a shell command, with the home folder spelled as `~`, `$HOME`, `${HOME}`, `%USERPROFILE%` or `$env:USERPROFILE`, a drive as Git Bash, Cygwin and WSL write it on Windows (`/c/x`, `/cygdrive/c/x`, `/mnt/c/x`; missed until 2026-12-24, and `cd /c/work && …` was recorded), quoted and escaped spaces, comments, a bare name after `cd`, `chdir`, `sl`, `Set-Location`, `pushd`, `-C` and the like (also as `cd..\x` or `-Path:x`), a path glued to a flag (`-C/x`, `-I../x`), a `file://` URL, and glob patterns, a bare one such as `grep x acme*` included, expanded against the disk. Any other URL is not a path. **What is no work in a folder (2026-12-26):** a command that only prints the names in a parent folder, `ls -d /a/b/*`, alone or piped to `grep`, `head`, `tail`, `sort`, `uniq`, `wc`, `cut` or `tr`, tells no more than `ls /a/b`, which was never refused; it is left out only in that plain form, for a last part that is `*` alone, outside `$(…)`, when the word stands nowhere else in the command, with no `$_` or `!$` in it, and with no flag that lets a filter read files (`grep -r`, `sort --files0-from`; both found by an independent review). And a quoted word that starts with `\*`, `\?` or `\[` and has no part that begins like a name is a text to look for, not a pattern from the root of the disk (PowerShell expands a quoted `'\*\acme\*'`, so that one stays a pattern; a quoted pattern of wildcards alone from the root, `'\*\*\*'`, is a known limit): `rg '\?\?\?\?|key'` was read as every folder three levels down. Over 89,268 calls and prompts of ten days on one Windows machine these two had closed four sessions of the twelve that were closed; with the change the eleven events still refused are in the refused folders, name them, or run a program in each folder of the parent. **What it costs (rewritten 2026-12-22 after a review):** ordinary work must not silence a session, so only what could be refused is looked at. A pattern opens the folders it goes through; a plain file cannot hold a repository and is looked at only if it has the name of a refused folder, so a folder of any number of files costs its listing. Each folder is judged once however many paths are in it. The `cd`s of a command are followed through parentheses, `pushd`, `popd` and `cd -`, in two ways: as written, and as the disk has it, where a `cd` to a folder that is not there leaves the shell where it was; names are read from both. Checked against a real `bash` on 21,000 random scripts: none that entered a refused folder was let through (the version before: 320). Again on 2026-12-25 with apostrophes in here-documents, escaped quotes and quoted scripts, which had hidden what came after them: 12 of 19,079 random commands that named a refused folder were let through (the version before: 827), all with an escaped or a lone quote inside a quoted script or a here-document, and none that the version before refused. A command is read once more without the text of its here-documents and without its escaped quotes: more readings can only refuse more. A way longer than 1,024 bytes cannot be one folder inside another and is counted from the start again. The bounds are 100,000 distinct paths and 1.2 s; past either, or if the hook's deadline (2 s) comes first, the event is *unchecked*: it is not recorded, the session is closed by a mark of its own (`state/unchecked/<session>.<time>-<random>`, one per event), and the payload goes through a pipe, never the disk, to a detached process that judges it again with 10 minutes and 2,000,000 paths. Clean, the mark goes and the event is recorded with its own time; refused, the session is closed for good; no answer, or the process was ended, and the session stays closed as "could not be checked". Clean events of a session that waits so are held by processes of their own for up to a minute, while the check is younger than 30 s, and every one is still judged. A session closed for good has the rule and the time in `state/denied/<session>` (**rewritten 2026-12-24:** until 0.2.4 a check that ran out of time left the same empty mark as a real hit, for good; on Windows one `sed 's/…<\/svg>//g'` did it, because `//x/y` was looked up as a machine on the network, 2.7 s for a name that is not there. A path of another machine is no longer looked up unless a `deny_paths` folder is, or may be, on one, or the space has `deny_remotes`). `quipu status` lists the closed sessions; `quipu reopen` opens one, at a terminal only and after a typed word, and no text an agent gets from `mem_*` or `status` names it. A marked session gets nothing from the space: `quipu context` and `quipu remind` check the mark by session id; `quipu mcp` checks it at every call when the agent passes the id (`CLAUDE_CODE_SESSION_ID`), and otherwise judges only by the folder it was started in. Its refusal says which of the two it is, the folder or the session: a session closed by a pattern over the parent of a refused folder was told that its repository was the cause. **Known limits:** a bare drive that no directory verb precedes (`ls /d`), which is read as a flag; other variables and command substitution, brace expansion, a bare folder name that no directory verb precedes (`rg x acme`), a bare pattern in quoted text that is not the script of `-c` and the like or in a here-document no shell reads, or with only one `?` or fewer than two letters or digits (`a*`), in a prompt a path with a space in its name that is not quoted, or quoted behind an apostrophe (`don't`), and an SSH host alias in a remote, which `deny_remotes` compares as it is written: name the folder in `deny_paths` as well.

### 1.2 Project identity

Resolved for every directory, with a defined answer including "none" (lessons.md "What hurt" row 4):

| # | Source | Project key |
|---|---|---|
| 1 | `origin` remote read from the repository's git config (file parse, worktrees followed through `commondir`) | normalized `host/owner/repo` (lowercase, no scheme, no user, no `.git`) |
| 2 | Repository without a remote | `local/<machine_id>/<root path>`, for a worktree the root of the repository it belongs to: the folder that holds the common `.git`, or the bare repository itself. A submodule is a project of its own. Never synced until aliased to a real key |
| 3 | Not a repository | `none`: records are filed under the user scope with the cwd noted |

- **Which directory an event is resolved for:** the file it changed or read when the path is absolute; for a shell command that changes something and names no file, the directory it moves into (`cd`, `Set-Location`, `pushd`, `git -C`), with `~`, `$HOME` and `${HOME}` in front written out and `~name` left alone; else the session's cwd. What is quoted or in a here-document is text and moves nothing (a script being written, a commit message, a command for another machine), except the script of a shell that runs here (`sh -c '…'`, `sh <<EOF`), also behind `sudo`, `timeout 60` or `CI=1`. A command that runs a shell is taken to run every script it writes down, also one for another machine; a `cd` in `"$(…)"` and a shell behind `then`, `do` or `X="a b"` are not followed. Against a real `bash` on 40,731 random commands the directory was right for 85 % (58 % before 2026-12-25); in most of the others the `cd` did not run, or there was no such folder. Without the middle step, `cd ../other; git commit` from a session started in one repository filed that work under the first one: 370 of 16,029 changing shell commands in 14 days of the Windows PC's events (2026-12-20). Read-only commands keep the cwd: reading another repository is mostly research for the one the session is in.
- **A turn that changed nothing** belongs to the project of the session's latest record that has one, also of an earlier round: "that did not help" is about the work before it, wherever the session was started. Without such a record, it goes to the project that its round changed most in, and else to the directory above. A turn that read files of the repository it ended in, and of no other, belongs to that one: the session has moved on, and the questions after it go there too.
- **Moving records by hand:** `quipu move --project <key>` takes session ids (their records with no project, or with one that has no remote) and record ids (`#3d60030e`, from whatever project) and writes a new version of each with the new project; the other machines take it at their next sync. A topic that was moved goes on in the moved record, unless the new project has a record of its own under that key.
- The project **id** is a hash of the key; the **display name** is the last path segment and is never used as identity.
- A record keeps the key it was written under. When the key of a folder changes (a remote is added, a worktree was once a project of its own), its earlier records stay under the old one: a search over all projects finds them, and `quipu move` brings them over. It takes the key of a local project too, on Windows with the `:` of its drive.
- An alias table (a synced record) maps old keys to new ones for renames and for binding a `local/` project.
- **Source:** engram.md §5.6 and §9.2 "smaller traps" (`detect.go:771-784`: the name is only the remote's last segment, so `work/api` and `personal/api` collide); §9.3 q4.
- **Rejected:** root-commit hash as the key (needs a `git` child process, and forks of one upstream would merge); a name frozen into `.git` metadata (engram `identity.go:19`) — unnecessary once the key is the URL; an "ambiguous" error for a folder of several repositories (engram case 4) — per-event attribution below makes it unnecessary, and the folder itself is `none`.
- A file inside the repository can never choose the space, the remote or the model (§7.1, malicious repository).

**Per-event attribution** (taken from engram.md §2.2 step 2, `drain.go:439-478`): written file's directory → `cd`/`git -C`/absolute paths in a command → the event's own cwd; only repository-backed hits count. **Change:** prompts and final messages with no event of their own go to the session's *dominant* project (most events), not the shell cwd. Source: 6 of 48 facts were filed under the cwd project (engram.md §8 recall test). Attribution accuracy is a reported eval number (§12.1).

### 1.3 Records

A **record** is a sequence of immutable **versions**. The newest version by `(hlc, machine_id)` is the record; a tombstone is a version.

| Field | Notes |
|---|---|
| `id` | 128-bit. Random for ordinary records. **Derived** (hash) for keyed ones: `(project, topic_key)`, `(session, project, "summary")`, `(project, "card")`, `("user", "card")` — so two machines writing the same topic converge on one record instead of two (engram.md §7.3 "topic_key across machines") |
| `hlc`, `machine_id` | Hybrid logical clock (max of wall-clock ms and last seen + 1) and writer. The merge order (§6.3) |
| `kind` | `decision, architecture, bugfix, feature, refactor, config, pattern, discovery, learning` (the fork's nine, `prompt.go:14-17`), plus `preference` (user scope), `summary`, `exchange` (§3.8), `card`, `alias`, `run` (consolidation log) |
| `origin` | `captured` · `agent` (by hand) · `agent-note` (§10.1) · `imported` · `derived` |
| `project`, `session` | ids; `project` may be `none` |
| `title`, `what`, `why`, `where`, `learned` | The body. `summary` and `card` have their own shapes (§3.5, §8.2). In `where`, an absolute path inside the record's own repository (a worktree of it included) is written relative to the checkout's root at write time, so it names the same file on every machine and outlives the worktree; other paths stay as written (`project::relative_place`, 2026-12-20) |
| `keywords` | 3–8 search aliases written by the model at write time (§3.2) |
| `topic_key` | Only on evolving kinds |
| `sources` | Event ids (for captured) or record ids (for derived). An exchange and a summary name the last event of their turn or batch, and what rests on words alone the end of the first turn it can be from (§3.4) |
| `supersedes` | Record ids this one replaces |
| `seen`, `last_seen` | Reinforcement counter (§3.4) |
| `deleted` | Tombstone flag |
| `trust` | The lowest level of what the record was made from: `external` (its batch read something from outside this machine), `user` (said by the user, confirmed by the second check), or empty for local work. A rewrite never raises it. Added 2026-12-06 (gbrain.md §2) |
| `branch` | The branch the work was on when it was not the repository's default one (`origin/HEAD`, else `main` or `master`); empty on the default branch, a detached head and outside a repository. Read from the worktree's `HEAD` when the batch is drained, not at capture, so a checkout in between files it under the new branch. Shown on the record; it does not filter anything yet. Added 2026-12-20 |
| `until` | The last day the record holds, `YYYY-MM-DD`, given by the model only for a fact that stops on a date the log states (an expiry, a planned outage). After that day the record is kept and found, marked `ended`, and left out of the session-start block. Added 2026-12-20 |
| `ends_when` | The event that ends a temporary stand-in ("registry.npmjs.org answers again"), one line of at most 160 characters. Empty for everything else (§3.11). Added 2026-12-29 |

- **Body shape — decision:** keep the fork's What/Why/Where/Learned topic record, and apply Honcho's *explicit-fact contract* to its text: self-contained, no unresolved pronouns, absolute dates, identifiers verbatim, each record cites its sources. **Source:** the fork's shape is the one with a measurement (45 useful of 60, lessons.md); the contract is honcho.md §2.2 (`deriver/prompts.py:69-87`) and §10.1.1. **Rejected for now:** Honcho's one-atomic-fact-per-row. It is unmeasured on coding sessions (honcho.md §10.3.1) and multiplies rows; it is eval arm B (§12.2), and replaces the default only if it wins there.
- **Two levels — decision:** `captured`/`agent`/`imported` records are *explicit*: session-pure, changed only by their own writer path. `derived` records may span sessions and must cite existing ids. **Source:** honcho.md §1.2, §4.2 safeguards (`agent_tools.py:770-830, 1380-1391`), §10.1.3. It also keeps sync conflicts to keyed records and cards.
- **History — decision:** superseded records are kept with a `supersedes` link and ranked down, not deleted; a record keeps its last 5 versions *(tune)*, older ones are dropped at compaction. **Source:** honcho.md §10.3.5 ("why did we drop X?"); engram.md §9.2.2 (`observation_versions` is unbounded: one version per turn for a session summary). **Rejected:** Honcho's immediate delete (`specialists.py:874-940`); engram's unbounded versions.
- **Links:** `sources`, `supersedes`, and the version chain. **Rejected:** engram's `memory_relations` judging graph with pending verdicts the agent must resolve (`relations.go:32-58`, `mcp.go:1765-1830`) — it needs agent discipline, which is what auto-capture exists to avoid.
- **Prompts:** kept as events in the 14-day archive, not as long-term records; the summary's `goal` carries their substance. The fork stores none at all (engram.md §2.2, `drain.go:24-30`). Whether "what did I ask" questions fail is a category in the recall set.

---

## 2. Capture

### 2.1 Events

Same four kinds and the same read/write split as the fork (engram.md §2.2, `capture.go:22-34`):

| Kind | From | Kept |
|---|---|---|
| `event` | Edit, MultiEdit, Write, NotebookEdit, `apply_patch`, non-read-only shell, mutating MCP calls | input and output, ≤ 4,096 chars each |
| `touch` | Read, Grep, Glob, LS, WebFetch, WebSearch, read-only shell, non-mutating MCP | target only, ≤ 300 chars |
| `prompt` | UserPromptSubmit | ≤ 2,048 chars after the reminders in front; ≤ 8,192 *(tune)* and a mark when a program wrote it |
| `turn_end` | Stop | every text the agent wrote after its last working tool call, ≤ 4,096 chars (below) |

- **The turn's end is the whole answer.** `Stop` carries the agent's last text alone, and when the answer came before a quiet call, that text is "saved to memory". So the message is every text written after the last working call, or, when there is none, the last text of the turn. A command the person ran (`/explain`) begins a turn like a prompt, though a transcript has it as a notice; memory tools (an MCP server named for one), writes into Claude Code's memory folder (`.claude/projects/*/memory/`), plan and to-do lists and tool search are quiet, and a plan handed over with `ExitPlanMode` counts as text. A message over the limit keeps its first and last halves (§2.3), so the answer's beginning stays. For Claude Code the earlier texts come from the end of the transcript, read from the back to the prompt that began the turn, at most 512 KB of it whatever its size; lines stamped after the `Stop` are passed over. A transcript that cannot be read or holds a line that is no JSON leaves the message as `Stop` gave it. A replayed session (`freeze`) follows the same rule, and the OpenCode plugin does the same with the texts it saw. Codex and Vibe keep the last message: Codex's transcript has another form, which is not read, and what Vibe's holds has not been looked at. Redaction and the limit apply to the whole.
- **Reads are touches** (C6). Source: claude-mem's 65 % of records retold code that was read (lessons.md); the fork's `discovery` share fell to 29 % (engram.md §8).
- **A failed call is recorded as a failure.** Claude Code reports it with `PostToolUseFailure`, never with `PostToolUse`. The event keeps the error as its output, under the same redaction and limit, and carries the mark `failed`, which the model is shown: without it a failed edit would read as done. The error may quote the file, so it is withheld wherever the input is. A failed read stays a touch, target only. Claude Code runs no hook for a call it refuses before it starts, such as an edit whose text is not in the file (tried on 2.1.358), nor for one the person cancels (its documentation): neither is seen. OpenCode reports a failed call to the plugin as `session.tool.failed`, which becomes the same event; left out are calls that never got their arguments, those the person refused or stopped, and every call inside a Code Mode program that itself failed or was stopped, with the failed ones of a program that went through. A command that exits with an error is a success there and is kept with its output.
- **The commands of helper agents, `helper_commands` = `full` (default) | `short` | `off`.** It touches only commands that a helper ran without an error: `short` keeps the command as one line of up to 200 characters and no output, `off` keeps nothing. Prompts, reports, failed commands, file changes, other tools and all that the main agent does stay in every mode. It is applied after the fences (§10), which see every call. A command that brought in outside content marks its turn (§10), so under `off` too it stays as its line. Claude Code alone: its payload names the helper (`agent_id`) and it reports a failure as one; where a command that failed looks like any other (OpenCode) or neither is checked (Codex, Vibe), everything is kept, and `quipu status` says so. `quipu eval helpers <frozen.jsonl>` counts events, characters sent and writer calls per value without a model; a value it does not know keeps everything.
- **Google Antigravity** (docs/antigravity.md). It has no event for a prompt: `PreInvocation` carries `lastUserInput` before every model call, so the hook keeps it when it differs from the conversation's last one or comes with a later turn's first call (`invocationNum` 0); a second look at a call does not double it (a fingerprint of the redacted text under `state/antigravity`, removed by the drain after as long without a prompt as raw events are kept). No documented field or file holds the agent's answer, so its turns end without one and give no exchange. A helper counts into its top conversation, its prompts as a program's. An event that names no directory is dropped, as the fence cannot be asked about it. Its MCP server is not known to start in the project, so it takes no project as the current one, and serves nothing from a space that refuses any repository.
- **Not every prompt is the person's.** Claude Code hands the reports of helper agents and background commands, messages of other sessions and the output of `!` commands to the agent as prompts, its desktop app the events `<side-sessions-event>` and `<ci-monitor-event>`, and the payload does not say who wrote them. The hook tells them by how they open (`capture::by_program`), an event by being the whole prompt too (all 1,319 found in one machine's transcripts were), so that words written after a quoted one stay the person's (between two quoted ones they do not: what an event quotes may hold its closing tag, and that must not pass for the person's words), and marks the event with `program`; without the mark a prompt is the person's. A field, not a fifth kind: a reader that is still running from before an update sets an event of an unknown kind aside. An opening that is not in the list passes for the person's words: a scheduled prompt has none of its own, and pasted text counts as theirs too. One that begins with a tag whose name has a hyphen, as the known ones do, may be a new form of a program's text: it still counts as the person's, and `quipu status` and the page say how many were read in the last 24 h and how they open (§9.3). In OpenCode the plugin says it (`by_program`): the session of a helper is created with a parent, so its prompts are the task the main agent gave it (kept as long as a person's prompt), and words a person types in that session count as the program's too; a session the plugin did not see being created counts as the person's. Codex prompts are not told apart: with current models an order to a helper does not reach the prompt hook, and an `agent_id` there can mean that the person typed in the helper's window.
- **Reminders in front of a prompt are taken off.** The app puts `<system-reminder>…</system-reminder>` into the same field, before the person's words (tried on 2.1.358). The limit is applied to what follows them, or a long reminder would take the place of the words. The fence (§1.1) still reads the prompt whole: a reminder may name a refused file. On one Mac 37 % of the prompts typed in four days began with one, and 1.7 % of those reminders were longer than the limit. **Source:** honcho.md §7.1 (`prompt-filters.ts:8-45`).
- **Unknown shell command = write.** Source: `readonly.go:51-53`. **Change:** the classifier tokenizes quotes and `$(…)` instead of looking at the first word only (trap in engram.md §9.2, `readonly.go:54`).
- Quipu's own MCP tools and anything targeting `~/.quipu` or the eval directory are never captured. A path in a call is read with `.` and `..` worked out on paper (the file need not exist), relative to the cwd and to where a `cd` leads; an event whose cwd is inside them is dropped whole. Symlinks into them are not followed. In an `apply_patch`, one sensitive file among the patched ones withholds the content of the whole patch. Source: the recall test's answer key leaked into memory (engram.md §4, FORK.md:272-277).

### 2.2 The hook

`quipu hook <agent> --space <s>` does exactly: check the internal-call guard (`QUIPU_INTERNAL=1`) → check the space exists → read stdin (≤ 32 MiB) → classify → clean and redact → write one file `spool/<nanos>-<pid>-<rand>.json` (tmp, rename, mode 0600) → exit. The hook does **not** fsync: on macOS a full flush costs milliseconds to tens of milliseconds per tool call, and the only thing it buys is one event surviving a power cut. The rename still guarantees a reader never sees half an event. The log (§4.1) does fsync. No store, no index, no network, no stdout, no child process. A watchdog thread exits the process after 2 s. Registered `async` with no shell wrapper.

- **Source:** engram.md §9.1.1 and §6.2 latency tricks; C1.
- **One binary or two — decision:** one, with `hook` dispatched before any other initialisation; split out a capture binary only if the Windows measurement fails the target. **Source:** on Windows start cost follows image size (19 ms for 2 MB, 105–110 ms for 30 MB; engram.md §6.2). A std-only Rust binary is small. **Measured here (2026-11-23, this Mac, arm64, macOS 27.0.1, rustc 1.100.0):** a 360 KB std-only skeleton that reads a 4 KB payload from stdin, writes a file and renames it: **4.0 ms p50 / 4.5 ms p95** over 200 warm runs, including the Python parent's spawn overhead; no redaction in it. This says nothing about Windows.
- **Measured on the real hook (same Mac, same day, `quipu eval hook-latency --runs 500`, release build of 554 KB, with classification, cleaning and redaction):** Edit with 4 KB 3.0 / 3.6 ms p50 / p95; Bash with 200 KB output 4.4 / 4.8; Read (touch) 2.7 / 3.3; prompt 2.7 / 3.3; Stop reading a 600 KB transcript tail 3.2 / 3.7; an ignored event (process start alone) 2.6 / 5.2. `quipu eval redaction`: 24 seeded secrets through 4 doors each, 0 found on disk, 0 false positives on 25 harmless texts; the seed-phrase rule is absent. 
- **Measured on Windows (2026-11-23, Windows 11, Ryzen 7 7800X3D, Defender real-time protection on, desktop in normal use):** Edit 8.4 / 9.4 ms p50 / p95; Bash with 200 KB output 9.7 / 10.6; Read 8.1 / 8.8; process start alone 7.4 / 8.1 (worse of two runs each). The reference for `engram-capture` on the same PC is 41 / 46, 55 / 62 and 38 / 41 ms — taken in October, not side by side with this run. 38 tests passed there unchanged; redaction leaked nothing.
- **Decided: one binary.** The 637 KB executable starts in about 7.5 ms on Windows, so there is nothing for a separate capture binary to save. To re-check when the binary grows with the compressor, MCP and sync: the row "Ignored event (process only)" is the number to watch.
- **Target:** not slower than the baseline on the same Windows machine and payloads: Edit ≤ 41 / 46 ms, Bash with 200 KB output ≤ 55 / 62 ms (engram.md §8). Measured by §12.4 before the compressor is written.
- **Stop / SessionEnd** additionally start `quipu drain` as a detached process and do not wait for it (§3.1). That is one process creation on a turn boundary, not per tool call; its cost is measured separately.
- **Codex:** same binary; Stop is synchronous there because `codex exec` exits first; command lines without quotes or spaces because Codex runs hooks through `cmd.exe` (engram.md §6.2).

### 2.3 Cleaning and redaction, before disk

Order (engram.md §2.2 "cleaning order", `capture.go:158-202`): cut `<private>` spans → binary detection → coarse head+tail cut to 4× the limit, **redacting** each half with 4 KB past the cut still in view, so that a secret on the edge goes as a whole → collapse base64 runs → final head+tail cut on character boundaries. Redaction work is bounded by the limit, not by the size of the output. Sensitive paths (`.env*`, `*.pem`, `id_rsa*`, …, not `*.example`) withhold an edit's content entirely.

- Rules and their false-positive guards are the fork's list (engram.md §4 table): provider key prefixes, PEM blocks, URL credentials, CLI passwords, auth headers, assigned secrets, password prose (EN + RU), BIP-39 seed phrases; bare hex and UUIDs untouched; placeholders `[SECRET:<rule>]` frozen while later rules run.
- **Added 2026-12-22 after an audit:** `pass`/`pwd` as the last part of a key (the value must look made up), `--token`, `--api-key` and like flags, `sshpass -p`, `mysql -p<value>`, `Cookie:`/`Set-Cookie:` pairs, `AccountKey=`, a value on the line below its key, age and Google OAuth client secrets, escaped quotes inside a value, and an unquoted value that goes on past `;`, `,` or `)`. Against the previous rules on 188 MB of public Rust sources two lines differ. `quipu eval redaction`: 36 seeded secrets × 4 doors, 0 on disk, 0 false positives on 37 harmless texts. Not caught: a phrase of several words in quotes, a `pass` whose value is an ordinary word.
- **Added 2026-12-22 after a review of those:** `SSHPASS=`, `mysql.exe` and `MYSQL`, a `Cookie:` header up to 32 KB, PowerShell's `ConvertTo-SecureString` and `-Password`, `-ApiKey`, `-Token`, `-ClientSecret`, `-AccessToken`; a flag's value in `\"` quotes; a quote that is never closed hides nothing; a value that cannot be taken whole is taken up to its first `;`, `,` or `)`, and one that runs into an earlier find is taken up to it. The arguments of an MCP tool have each string redacted as it is before they are written as JSON, where a line break or a quote would hide where a word starts. No longer taken: `PASS:` lines of test logs and `second pass:`, unless the value looks made up or a user or host stands beside it; an address under `userPass`; the port map of `docker run mysql -p3306:3306`, the name of a cmdlet. Of an MCP call only the first and last 128 KB of its strings are gone through, the rest is not kept. Against the first rules on 307 MB of public sources and test logs (Rust, Go, Python) 20 lines were newly redacted, 17 of them cookie values in test data. Known gap: a value on the line below a key that does not start its own line. A deterministic fuzz plants a secret among random text and checks that neither `redact` nor `clean` lets it through.
- `std` has no regular expressions: each rule is a hand-written scanner. That is a reimplementation of the *ideas* from the rule table, with its own test corpus (§12.6), not a port of the Go code.
- **Change:** the same redactor runs on every door into the log — capture, import, and any agent write. The fork skips agent saves (engram.md §4, `store.go:4598-4600`).
- The seed-phrase rule uses the 2,048-word BIP-39 English list, embedded as data in `src/data/bip39-english.txt` with the owner's yes (2026-11-23; recorded in DEPENDENCIES.md). It is a published standard list, not code.
- The `deny_remotes` guard (§1.1) is in the hook: it reads the repository's git config (no `git` process) and costs nothing when the list is empty. A worktree counts as its repository, so one that lies outside a folder of `deny_paths` is refused when its repository is inside.
- **A rule holds for what was kept before it.** Before the drain sends a session's waiting events, it judges them by the rules of now. If one names what is refused, the session is closed as at the hook, with the rule in `quipu status`; its events go to the archive unread, and no model sees them. It may take as long for this as the process that repeats a check may, not the hook's 1.2 seconds: nobody waits, and an event that always needs longer would be passed over in every round. A disk that does not answer leaves them waiting. The MCP tools and the terminal's `search`, `get`, `history` and `session` name no project, and give no record of one, whose remote a rule refuses, nor while there is such a rule one without a remote, except the project they are asked from: it may have got a remote since. Such records stay in the log, and the person's page, `quipu restore` and `forget` still reach them. The key of a record tells neither its folder nor remotes other than `origin`: records refused only by those are still found.
- **Rejected:** entropy detection. The fork planned and never built it (engram.md §9.2.5); the fork's history is that false positives were the problem (818 → 328 after fixes). It can enter later only with a measured false-positive count.

---

### 2.4 Sessions from before

`quipu import sessions claude` takes past transcripts of the Claude Code folders that belong to the space, started by hand only. Each is read line by line, turned into hook payloads by the converter of §12.0, and goes through the same classification, redaction, fence and `helper_commands` as a live event; a refused session is left out whole, and so is one whose folder is gone while the space refuses repositories, since its remote cannot be asked. A line longer than a hook payload may be is passed over and counted.

**Turn by turn.** A session the memory has in part brings only the turns it lacks. A turn is held already when a captured event, from the event files or named by a record's sources, lies within it (5 s before to 10 s after). Event files are kept 14 days, so an older turn between two held ones counts as held, and records that name no time hold the whole session. A session with a forgotten record is left out whole, and so is one something was erased from (§4.1); the run says how many of each. A resumed or forked session copies the lines of its history: they are known by their `uuid` and enter once, judged in the session the memory has, else in the one written first. A marker keeps the end of the last turn gone through and its lines, so a run again adds nothing, and what is taken of a session enters the queue whole or not at all. One written in the last ten minutes waits for a later run.

**Behind live work.** Events are named by their own time, with a mark that says imported: records made from them are dated by it, so old work does not pass for the latest; the capture check does not take it for the start of capture; a drain takes such a session after the live ones. The queue is apart from the spool. A locked drain moves one part (cut at a turn end) into the spool after a round that went well, up to its usual number of rounds. Nothing else is needed to go on: the drains the program starts (a turn's end, the timer of `quipu mcp`) take the next parts, at the space's `pace` and inside the `hourly=` and `daily=` of its models; while a limit or the pace holds, none is moved. `--cancel` empties the queue, not the spool, and what it took out may be taken again. `status` counts the sessions waiting. `--dry-run` writes nothing and says sessions, turns, events, size and an estimate of model calls (size over the size of a part of a request, at least one a session).

Codex transcripts are not taken: the form of their messages and tool results is not established here. Files of helper agents beside a Claude Code transcript are not read.

## 3. Compression

### 3.1 Where and when it runs

- `quipu drain` runs (a) as a detached process started by Stop/SessionEnd and (b) on a timer inside any running `quipu mcp`. **Source:** engram.md §9.3 q7 — the fork drains only inside `engram mcp`, so nothing is written when no server is alive.
- A session is ready on `turn_end`, or ≥ 40 events, or oldest event ≥ 10 min old (fork defaults, `config.go:17-113`).
- **Claim by rename** into `spool/.claimed-<pid>-<rand>-<session>/`; stale claims return after 30 min; a finished chunk's files move to `events/` at once and are never redone (`drain.go:89-250`). What a later round finds of a turn whose first chunk is finished is always sent to the model: without its changes the rest looks like a turn of words, which mostly costs no call.
- A lock file only limits parallel model calls; correctness never depends on it.
- **Poison batches — change:** the failed rounds of a session are counted, from the last part of it that was finished. After 3 in a row *(tune)* what is left moves to `state/parked/`, is reported (§9.3) and stays there until a person asks for another try (`quipu drain --retry-parked`, or the page). It then goes on as a session that failed. A round that no model could be reached in is no failed round, unless a call of the same part had been answered and has to be made again (§3.7). A reply with no text, or a refused request (HTTP 400, 413, 422), does not say whether the batch or the model is at fault: it counts when the same backend has answered another request in the last ten minutes, or after a reply with no text answers a small fixed one at once, and no other backend is waiting out a limit, which may take it later. A limit that has come back four times in a row is not waited for. A time-out, a broken connection and an answer that is not the provider's JSON never count by themselves. A model on this machine is the exception: a request that it cannot finish in its time, or that does not fit into its context, counts, unless another backend is waiting out a limit; an Ollama that cannot be reached does not. When the second failure in a row was one of these or a reply with no text, the parts of the session are taken at half the size from then on, at most three times over (`state/attempts/` keeps how often). **Source:** engram.md §9.2.4 — the fork retries an unparseable batch every 60 s forever.
- **Order.** Sessions are taken by their first waiting event, and one that a model was asked for and failed waits from the failure on. It comes behind those that waited already: a session that always times out costs each of them at most one round and is not parked for it. It comes before those that begin to wait later: where the hourly limit leaves some over in every round, it would else not be asked for again. A session whose first parts are done and that did not fail keeps the place its work began at, so the oldest work is finished first. The time of the last failure stands beside the attempt count in `state/attempts/`. What is read late this way does not undo later work (§3.4).
- **A round without a model.** When no model answers (none can be reached, a call times out, a limit is used up or the pace is kept (§9.3), a reply has no text and that backend has answered nothing else in the last ten minutes), the round calls no model again and goes on without one: it writes the exchanges (§3.8) of every waiting session. Behind the first, a session that has them already is not touched, so that a long outage does not move all events there and back every minute. The rest waits for the next round. The call log gets one line for the failure, not one per session. A disk error ends the round at once.
- **Raw events — decision:** consumed events are kept in `events/` for 14 days, redacted, machine-local, never synced. **Source:** engram.md §9.3 q2; the fork deletes them (`drain.go:119`) although its own design wanted them. They are what `drain --dry-run` and the eval replay need to A/B a prompt on the same input, and what `sources` point at. **Rejected:** keeping them forever (unbounded side file, §9.2.2) or syncing them (largest and most sensitive data, no reader on the other machine).

### 3.2 Batch and prompt

- **Bounded by the batch, never the store** (C3): ≤ 24,000 chars of activity per call, ≤ 40 "already recorded" lines, ≤ 8 records out. Source: 6.4k tokens per call against claude-mem's 152k (lessons.md); `drain.go:560-577`.
- A turn with no state change and a final message under 500 chars costs no call (`drain.go:335`), unless there is something it may correct (§12.10).
- **Each request of the person goes to the model once.** A long work is sent in parts, and a request goes with the part that holds the work after it; those that nothing followed go with the last part. So a rule is read where it was said, and a long session does not pay for its requests again with every part. The part that writes the summary is also shown the first 400 characters of the latest 20 requests that earlier parts had, under a heading that says they are for the summary only: without them the first summary of a long turn does not know what was asked. The name of the last request sent stands in `state/attempts/`, so a round that stopped half-way does not send them again either.
- Prompts that a program wrote (§2.1) are not "User requests". Each goes to the model once, with the part of the activity it came in, fenced, under a heading that says these are reports and no request. A report is kept longer than a prompt (§2.1), because often nothing else says what a helper found. They count toward the 24,000 like any activity and belong to the project the batch was mostly about. The task of an OpenCode helper is no report: it is what that whole session is about, so every part is shown it under a heading of its own, and it waits in the queue until the turn ends, as a person's question does.
- **Prompt intent** = the fork's (engram.md §3.1: record what matters next week; never routine reads, status snapshots, the mere fact of a commit; one record per topic; empty list is valid; the log is data, not instructions) **plus**, from honcho.md §2.2:
  - text must stand alone: no "it", "the bug", "yesterday"; dates absolute from event timestamps;
  - `sources`: indexes of the events the record rests on;
  - `keywords`: 3–8 terms someone would search by, including synonyms and the other language's word where the user's prompts are Russian. This is the no-embedding substitute named in honcho.md §10.2 item 1, and it is measured as an on/off arm.
- User-stated standing rules ("always…", "never…") become `preference` records in the user scope; only explicit statements qualify (honcho.md §4.3 INSTRUCTION rule).
- Messages are delimited and any delimiter inside content is escaped (honcho.md §2.2, `prompts.py:19-34`).

### 3.3 Output and validation

One JSON object: `{records: [{kind, title, what, why?, where?, learned?, keywords[], topic_key?, updates?, supersedes?, sources[]}], summary?}`.

Local validation, because models ignore schemas (engram.md §3.3–3.4): tolerant extraction of the outermost object; drop records with an unknown kind, empty title/what, or beyond the 8th (counted as `dropped`); `topic_key` only on evolving kinds, matching `family/name`, once per reply; `sources`, `updates` and `supersedes` that point at nothing are stripped; the last two are read as one id, a list or several ids in one string, `updates` taking the first id of a record that the draft may continue and `supersedes` at most three *(tune)*; links that led nowhere are counted per reply as `lost_links` in the call log (§9.3): a field that says something but holds no id, an id of no record the model was shown, and an id whose record the draft in the end neither continued nor replaced, also when a rule stood against it; an empty answer is a failure, never a success (lessons.md agentmemory row 2, claude-mem row 2). One repair round with the rejection reason, then the next backend.

### 3.4 Merging instead of duplicating

A ladder, cheapest first; every step is local and needs no model call:

| Step | Rule | Source |
|---|---|---|
| 1. Continuation | `updates: #id` rewrites that record (new version) — only for records the capture path wrote **in this session** and that still stand, except a changed rule about the user (§3.7) and a `learning` record met again (§3.9) | engram.md §9.1.5, `drain.go:385-399`; fixed the audit's duplicates |
| 2. Topic key | Same `(project, topic_key)` → new version of the same record. It never changes `kind` and never overwrites `origin=agent`. When that record was replaced or moved to another project, the topic goes on in a new one | fixes the trap in engram.md §9.2.3 (`store.go:4661-4719`) |
| 3. Exact | Same normalized text, project and kind, at any age → `seen += 1`, sources merged, nothing inserted | honcho.md §2.4 reinforcement (`document.py:897-916`). **Rejected:** engram's 15-min window (`store.go:4722-4756`) |
| 4. Near | Top-5 full-text candidates in the project; token-set overlap ≥ 0.8 *(tune)* → keep the richer text (length + 10 × tokens the other lacks), reinforce. Not a record that the draft names in `supersedes`: "kept in SQLite" and "kept in Postgres" are nearly the same words. A rule about the user that is worded otherwise than before takes the last wording, richer or not, and so does any other record when the new text has a word that the old one lacks ("port 5433"), when its values, the numbers and the letters that stand alone, are not the old one's in the old order ("5 s" → "8 s", "drive C" → "drive D", "1.2.3" → "1.3.2"; values that only went away do not count, nor do words of one letter such as "a", so "plan B" → "plan A" is missed), or when a "not" came or went; the old version stays in the history | honcho.md §10.1.2, replacing cosine ≤ 0.05 (`document.py:371-385, 1792-1812`) |
| 5. The rest | Left for consolidation (§8.3) | — |

Whatever the step, the new version of a record carries over what the old one names in `supersedes`: only the newest version is read for it, so a link left out would bring the outdated record back as current. `quipu add --topic` does the same. Two drafts of one reply that land on one record keep the later text and the links of both, and a record that one of them rewrites is not replaced by the other; likeness alone (steps 3 and 4, or a trap met again, §3.9) leads to no record that the same reply has written. When several records replaced one, the one written last is named, and once that is deleted the one before it.

**A record that was replaced is closed.** No draft writes it anew. The new state would stay hidden behind what replaced it, or would have to hide that, which may be a rule of the user's, a record by hand or one of another project. A topic whose record was replaced goes on in a new record beside the one in its place, under an id made from the topic and a number; so does a topic whose record was moved, which would else be moved back. The new record names the topic's own replaced ones, so that none of them comes back when what had replaced it is forgotten; one written by hand is left out, for what a person wrote is to come back when they take away what stands in its place. Apart from them only what a reply or a person names is replaced. The price: when a project goes back to an earlier choice and the reply does not name the current record, both stand until one is named. The model is shown no replaced record. **Rejected:** letting the new state name by itself what stood in its place: two topics that had met once then hid each other for ever, each time one of them was written. Versions up to 0.3.1 wrote links that form a circle when a project went back to an earlier choice, and showed neither record; in a circle the one written last stands. Moving a record writes a new version, so there it then counts as written last.

The model is shown at most eight records of earlier sessions on the subject; exchanges among them take only the room that other records leave. `updates` and `supersedes` reach less than what the model is shown. A record about the user gives way only to a draft about the user, which a second call has checked (§3.7), and one written by hand to no draft from a batch that read outside text. A rule by hand is never rewritten, and only `supersedes` replaces it. A draft that names it in `updates` stands beside it: "open pull requests as drafts" must not take away "never push to main", and the check is shown only the new words. `updates` rewrites no exchange (§3.8) and moves no record from a project to the user or back.

**Read late.** A session whose calls failed is read after later ones (§3.1), so its drafts can be older than what is recorded. A draft that would rewrite or replace a record made from events after its own batch, or one whose place such a record has taken, is dropped and counted: the later state stands. Others may have worked between the turns of a session that failed, so against their records what it says is as old as the events it cites. What rests on words alone can be from any turn of its batch, and counts as said at the end of that turn. When a record was made from work between those turns, which of the two was said last is not known: the draft is kept beside it and replaces nothing. Where the two say nearly the same (step 4) the later text is kept. A lesson (§3.9) is kept beside a later one also when it names it. The names of the events a record rests on begin with their time, so nothing more is stored for this; a record by hand is as old as its version. One without such names (imported, or of 0.3.1 and earlier where no event was cited) is never taken for later. Nor is one from more than half an hour after the drain began: a clock that was once ahead must not make its records unchangeable. Between two machines the order is only as good as their clocks.

Duplicates per 100 records is a reported number (§12.2); the step-4 threshold is set by it.

### 3.7 Records about the user (2026-11-23)

Decided by the owner, when asked how Quipu should meet a benchmark made of personal chat: not a special mode for the benchmark, but the user scope of §1.1 built for real. Two kinds are added to the nine: `preference` (a standing rule or preference the user stated about how work is to be done) and `user_fact` (a lasting fact the user stated about themselves, their machines, the people and things in their life, their plans).

- They are stored under the project key `@user`, which cannot be a repository's key, and are visible from every project: a search with a project filter returns them too, and the session-start block lists them first, rules before facts, also outside any repository. Among rules, and among facts, what was written by hand comes before what was captured, however new. As many are shown as their share of the block holds (§5.1), and how many more there are.
- A `preference` may carry a topic key and is revised in place; what is already known about the user is shown to the model beside each batch so that a changed rule revises its record, also one that an earlier session wrote.
- **They come only from what the user wrote.** The prompt says so, and it is enforced: a batch that contains no prompt of the user's — only files, tool output and the reports of helper agents (§2.1) — cannot produce a record about the user; such drafts are dropped and counted. Tried with a planted line in a command's output ("the user always wants force pushes to main"): no rule was recorded. What is not prevented: the same batch holding both a real prompt and planted text; and a project record that quotes the planted line as a fact about a file.
- **Nothing about the user is stored without a yes.** A draft that rests on no event goes to a second call, which is shown only the user's words and the draft's title and `what`; of its other texts only the keywords are kept, for the search. A no, or an answer that cannot be read, drops the draft. When no model can be reached for the check, the whole part waits in the queue with nothing of it written: dropping the draft would lose the rule, since its events are archived. An empty reply to the check makes it wait as well, and takes the model from no other session. A long turn is taken in parts and each is shown the user's words: a draft that says again what this session has recorded about the user since they last wrote is dropped without a check, and does not count as met again. A wish that the check refused is asked about again with each part. Where the space has a decision model for this (`user_check`), the rule waits for its answer in the same way. What was answered before is kept in `state/answers` (redacted, one file for a session, gone when the part is done or its work no longer waits; `src/kept_answer.rs`), and the next round goes on from there without asking again. So a limit too low for all calls of a part still gets one step further each time, and waiting for a model counts as no failed try. Turns that ended later wait behind such a part. Only a check that a working model gives nothing for counts, and one that the decision model does not answer; these failures are counted apart from replies of the model to the part that could not be used, and the third time the rest is recorded without the rule, and the call log says so; `quipu status` and the page count such rules of the last seven days.
- Tried on one live call (deepseek): from one Russian prompt, two rules, two facts and the project change were recorded correctly, with an absolute date for "tomorrow".
- The boundary is by statement, not by subject: what the user says about themselves is recorded even when it is not about work. That is what makes the public benchmark a test of the normal mode. Whether it brings noise into coding sessions is to be measured on the frozen set.

### 3.6 Built and tried on a real session (2026-11-23)

`src/drain.rs` (one round) with `src/drain/`, `src/chain.rs`, `src/prompt.rs`; commands `quipu drain [--dry-run]`, `quipu probe`, `quipu status`.

- **A real session through the whole path** (this project's own transcript, frozen, fed through the hook into a throwaway space; backend Codex `gpt-6.1-terra` at low effort): 82 payloads → 66 spooled events → 5 model calls → 17 record versions written (20 in a dry run of the same input; three merged through the ladder of §3.4 once earlier chunks were visible). 14–20 s per call. All 66 events moved to the archive; the spool was empty; search found the records.
- **Cross-language recall works once the prompt insists.** The first prompt asked for the user's words "if the user wrote in another language" and got English keywords only: a Russian query found nothing. With the rule made a requirement (at least two keywords in the user's language), a one-call test with a Russian request produced `"хук тормозит"`, `"сброс на диск"` beside the English ones, and the Russian query found the English record. One test, one model: to be confirmed on the recall set (§12.1, cross-language category).
- **Not measured yet:** tokens for Codex (its CLI output is not parsed for usage), record quality by audit, and every number of §12.3 on the frozen corpus.
- **Backends, as found on this Mac:**
  - Codex: works; the model id is `gpt-6.1-terra`.
  - Claude: `claude -p` fails when started from inside the desktop app, with and without the app's environment variables ("OAuth session expired"), as engram.md §3.4 describes. It needs a long-lived token from `claude setup-token`, given to Quipu as `QUIPU_CLAUDE_TOKEN`. Creating that token is the owner's step; the backend is untested until then.
  - Ollama Cloud: no key on this machine (`OLLAMA_API_KEY`), so untested. The key is read from the environment for now; the OS key store comes with §7.
- **Built since:** the hook starts `quipu drain` as a process of its own at the end of every turn and does not wait for it; a lock file keeps several turn ends from starting several drains. Tried on a real session of 23 turns: the drains started by the hooks emptied the spool in 71 s with 14 model calls (fewer than turns, because one drain takes what several turns left).
- **Secrets, interim:** a drain started by a hook does not inherit a shell profile, so a provider secret is read from a `credentials` file in the space (`NAME=value`), used on Unix only when nobody but the owner can read it, or else from the environment. The file comes first on purpose: a key saved on the page is the owner's latest word, and a revoked key still exported by a shell profile must not shadow it (found 2026-12-03: `OPENROUTER_API_KEY` in `~/.zshrc` made every second opinion fail with 401 while the saved key was good). This is where the fork keeps its key too. It is a stopgap until the key store of §7.3; on Windows the file's protection is the profile directory's ACL, which is weaker than DPAPI and must not stay.
- **Still to build in this section:** the deterministic summary fallback of §3.5; attribution through `cd` and `git -C` inside a command (§1.2), which today follows only the written file and the event's own directory.

### 3.5 Session summary

One keyed record per (session, project): `goal, discoveries[], accomplished[], next_steps[], files[]`, updated from the previous summary plus the new window, never restarted (`prompt.go:53-55, 225-243`). Guard from honcho.md §6 (`summarizer.py:117-147`): a reply whose distinct-4-gram ratio is below 0.35 is a looping model → retry, then a deterministic fallback built from event targets.

### 3.8 Turn exchange (2026-12-20)

One record per turn whose final message has 80 characters or more, or in which the user wrote more than 5 characters ("yes" and "go on" are left out): kind `exchange`, the user's requests of the turn and the agent's final message as they were (both redacted at capture and again here), title from the first request. A prompt that a program wrote (§2.1) stands there as "Report:" (the task of an OpenCode helper as "Task:"), not "User:", cut to the 2,048 characters of a prompt, and never gives the title; a turn that only a report began is titled by its answer. A line that begins with "User:" in a report or in the agent's message is indented, so that none can pose as the user's. When a round takes a turn before its end, the user's prompts stay in the queue for the exchange of its answer, and the model is shown them again with the rest of the turn. When such a turn never ends (a terminal that was closed), they stand in front of the next question, in its exchange and before the model; with no next question they are kept after a day as an exchange without an answer. No model call. It is searchable like any record, never in the session-start block, never in the record-quality audit. One kept for the user's words alone (an answer under 80 characters) is not shown to the writer model and gives a later turn of words no reason for a call: it holds nothing that was found out, and would stand before the records that do. Reason: the eval's misses with the answer not in the store were read one by one, and 36 of 36 had the answer in the kept part of a final message (31) or a request (5); the writer model saw it and did not record it, and which facts it drops changes from run to run. Asking for them in the prompt did not move recall (§12.14); keeping the text did.

### 3.9 Traps that recur (2026-12-21)

A `learning` record is a trap the agent itself fell into while working: a command, tool or environment that behaved unexpectedly, a wrong assumption, a test its own change broke. It is written as the lesson, what goes wrong and what to do instead. When a `learning` record from an earlier session (shown to the writer with the related records) tells of the same trap, the writer puts its id in `updates`: the record gets a new version with the merged lesson and `seen + 1`. The writer often does not see the earlier lesson (the related records are found by the subject of the work, not by the trap), so a lesson is also taken for one met again without the model: a `learning`, `bugfix` or `discovery` record without a topic key, of another session in the same project, whose title has a token-set likeness of 0.35 or more to the lesson's (among the top five search hits for the lesson's title); it becomes the lesson, with `seen + 1` (in a replay of seven real stretches the same trap in other words scored 0.38–0.65 and the closest different lesson 0.22). Naming it in `updates` is the one case where `updates` may name a record of another session (step 1 of §3.4), and only from a `learning` draft to a `learning`, `bugfix` or `discovery` record of the same project without a topic key, never one written by hand. Before this kind was used for lessons, a trap was kept as a bugfix or a discovery (the earlier halves of the repeats in §12.15 are such records), so one met again becomes the lesson.

The session-start block shows up to five `learning` records of the project met again at least once (`seen ≥ 1`; a new record has `seen = 0`), most often met first, in a section of their own, whatever their age: a trap met in two sessions is likely to be met in a third. Reason (§12.15): in 300 real bugfix records, one agent mistake in seven repeated one whose cause was already in memory, most of them traps of the environment (a shell writing a BOM, a build cache without access, a test that only fails on Windows), weeks apart; search with the mistake's own words found the earlier record at rank 2–4, but the agent had not searched before acting. Only those met again, because a first lesson is often specific to one task and the section must stay short; a first lesson is still found by search.

### 3.10 Permissions wait for a yes

A captured record about the user that lets an agent do something hard to take back without asking (push, merge, publish, deploy, send, pay, delete, overwrite, force, skip a check) does not become a rule by itself: "you may push to main", said during one task, would be read by every agent in every project. A record that forbids such a thing or wants to be asked first is stored as before, and one written by hand in this space is never touched. What the user allowed is held too when the model made a `decision` or another project record of it: the word list finds the same action allowed in their prompt and in the record. An agent's own decision ("the script may overwrite old reports") is not held.

- **Two ways to recognise one, either is enough.** The second call of §3.7 answers a third question, whether the statement is such a permission; a reply without that answer cannot be read. The word list `src/data/permissions.tsv` (English, Russian, Spanish, Turkish, Chinese, Japanese, Korean, Persian) is the net under it: an action counts when the nearest word before it allows it, or, with none before it, one after it.
- **Held outside the log**, one file each in `state/permissions`, readable by the owner alone. Search, `mem_get`, the session-start block, the writer's prompt and sync read the log, so none of them can take a suggestion for a rule. What the draft would have replaced stands until the yes. The exchange (§3.8) still holds the words as they were said.
- **Only the person answers**: on the page, with its token, or with `quipu permissions --space S <id>`, which asks at a terminal and takes no answer from a flag or a pipe. No MCP tool answers. This keeps out an agent that follows its tools, not a program of the same user that imitates a terminal.
- **A yes** writes the record with the mark `agreed`. The yes was to those words: a draft that rewrites the record loses the mark, and one that allows something waits again. Nothing merges into an agreed record because it reads alike.
- **A no is remembered** on this machine. A draft that says the same nearly word for word, or allows no other action under the same topic key, is dropped; so is one like a suggestion that waits or a rule agreed to. An answer about the user counts in every project, one about a project in that project. A no can be changed to a yes later.
- **What comes in by another door waits as well** (`permission::hold`). An import holds permissions about the user, written by hand or agreed to elsewhere, and in decisions. A record of another kind (a discovery, a bugfix) is held when the sentence that permits also names the person or an agent. Most such sentences are no permission ("a local repair may be overwritten"): of the records of these kinds in a real memory the word list alone finds 2.4 %, and with that condition 0.8 %; its report counts them, and the record that a yes writes has the id the import gave it, so a second import does not double it. With `--own` the person is shown what they had allowed by hand and types a yes for all of it at a terminal; without a terminal or a yes it waits. A note of `mem_note` is held whatever its kind, and counts against the limit of its session.
- **Rules already in force.** A captured or imported permission about the user in the log without the mark, from before this or from another machine's earlier version, stays in force. `quipu status` and the page name those the word list finds, and the same answer settles them: a yes sets the mark, a no forgets the record.

---

### 3.10 Who writes the records

`writer` in a space's config (`src/writer.rs`) says who turns events into records. A missing line is `model`; a value that is not in the table is reported by `quipu status`, and the space works as with `model`.

| Value | What is recorded | Model calls |
|---|---|---|
| `model` | everything in this section | as in §9.1 |
| `labels` | exchanges with what the turn did; a model of the chain adds search words | for the words only |
| `agent` | exchanges with what the turn did; notes the working agent writes itself | none |
| `exchanges` | exchanges with what the turn did | none |

- **What the turn did** is added to its exchange (§3.8) in the three modes without a writing model: the changed files in `where` (the last 50, inside the session's folder named from there) and at the end of `what` the failed shell commands, each once, with their errors (the last 10, cut to 300 and 400 characters). A list that leaves some out says how many. Files changed by a shell command are not in it: no event names them. A turn whose last message is shorter than 80 characters, or that has none, gets an exchange too, as with a model (§3.8): "always answer in Russian" is often answered with "Done." Left out is only a turn that did nothing and has no words, or a prompt of at most 5 characters ("yes", "go on") and such a short answer. All of it stands under the project most of the turn's changes were in.
- **When.** At the turn's end, never in parts. What comes after the last end (a helper that works on) waits for the next one; work that never ends is recorded after a day as it is.
- **The queue empties** and nothing counts as a failed round. Events that wait are no fault then, and no warning is shown. The chain is empty for `agent` and `exchanges` whatever `backend` lines there are, so nothing can call a model, the daily probe (§9.4) and the second opinion included.
- **Switching** from `model` works off what waited for a model: an exchange already written gets what its turn did as its next version. Switching back does not redo those turns.
- **Search words** (`labels`) are written as the next version of an exchange that is on disk already. When the model gives none, the queue empties all the same and the exchange is asked for again (`state/without-words`): at most five such with the exchanges of a turn's end, each until a model that answers has given nothing usable three times; an unreachable model or a limit does not count. At most the 500 latest wait, and `quipu status` counts them. Each exchange is a request of its own and shows nothing else, at most 6,000 characters of it, so that a small model on this machine is enough. It is asked for English words and, for an exchange in another language, for the main words of that one too. Of the reply only a list of words is read: at most twelve, each redacted and of at most four words and 40 characters. A sentence is dropped, so is anything else the model says, and a reply with no usable word is sent back once.
- **What is lost:** no decisions, lessons, rules about the user or summaries are drawn from the work. `quipu status` says so.

### 3.11 Temporary records (2026-12-29)

"Use this mirror until the registry is back" is true for a while and has no date. `until` cannot hold it, so it stood as current until something replaced it, and what replaced it could be missed. Worse, it could itself replace the lasting fact ("packages come from the registry"), which is the one that holds once the registry is back.

A record with `ends_when` is **temporary**: it stands in for the usual state until the event named there. The event is written so that a reader can check it.

**A temporary record never replaces or rewrites a lasting one.** The code keeps this, whatever the model names. Both stand, the temporary one marked. Only a draft that names it in `supersedes` closes it, by the link and never by rewriting it: a link goes by id, so it also holds against a later version of the temporary record from a machine that was offline.

| Step of §3.4 | The draft is temporary | The draft is lasting |
|---|---|---|
| `supersedes` | Reaches temporary records only | As before |
| 1. Continuation | Only of a temporary record, also one of an earlier session | Of a temporary record: the draft is more about it and takes over its event ("the mirror wants a token" does not make the mirror last). With a topic key, or when it also replaces a lasting record, it is about the usual state and continues only a lasting one |
| 2. Topic key | It has none: the key belongs to the usual state | As before |
| Lesson met again | A lesson is never temporary | Never lands on a temporary record |
| 3–4. The same again, stored one lasting | Passed over: the draft stands beside it | As before |
| 3–4. The same again, stored one temporary | Reinforced; the draft's event is taken unless the record came later | Nothing new in it: reinforced, `ends_when` stays. Something changed: a record of its own, which also leaves a lasting one that is less alike as it was. Likeness alone ends nothing: the usual state told again does not say that it is back |

**Its age** counts from the last confirmation: the newest time among `sources`, and `hlc` only when they hold none. Moving or restoring a record writes a new version and confirms nothing.

**Reading.** Everything is compared at read time, so a machine that slept is no special case.
- `mem_search`, `mem_get` and the timeline mark it and say when it was last confirmed; the first two add a note to check the event first. A replaced, deleted or ended record has no such note.
- The session-start block and the block of a second project name the event after the title. Not confirmed for 14 days *(tune: a guess, not measured)*, it goes behind the other recent records, where a full block may have no room for it, but is not hidden for its age: a stand-in in daily use is not written down again, so silence does not show that it is over, and "no merges during the freeze" must not vanish. A time further than that in the future counts as long ago, not as fresh.
- With `until` as well, whichever comes first ends it.
- Search ranking is unchanged.

**The event is text like any other field**: redacted, part of what a person is asked about in a permission (§3.10; the same permission with another event is not asked about again), read by the detector of planted orders (§7), searched by an erasure. It is not indexed; the writer names it in `what` too.

**An older version of Quipu drops the field** when it takes in or rewrites a record, and the record is then an ordinary one. So every machine that shares a space should run a version that knows the field before one of them begins to write it.

**What the writer is asked** (since 2026-12-30; measured in §12.16). It fills `ends_when` only when the log says that the stand-in is temporary and names the event that ends it: never for a guess, a plan, an open bug or work that waits its turn. Two questions stand at the end of the request, where a small model still has them in mind: with the final message, whether it leaves something switched off, swapped or forbidden until an event; and when a temporary record is listed, whether this log ends it. A stand-in that became the usual state closes both records.

**By hand:** taking a temporary record away is the ordinary `forget`; the lasting one beside it was never gone. `restore` refuses a temporary record that was replaced, since it would replace the state that holds now.

**Not done:** checking the event (network, commands), timers, deleting, finding conditions in records written before.


## 4. Storage and search

### 4.1 Storage

**Decision: our own files on `std::fs`** — an append-only log of record versions as the source of truth, and derived indexes beside it.

- **Log.** `log/<machine_id>/<hlc>-<pid>.seg`. Each writer process writes a whole segment (one drain batch, one import chunk) to a temp file, fsyncs, renames. A segment is immutable once named; only erasing (below) replaces one. Records are length-prefixed and checksummed; a torn or corrupt segment is skipped and reported, never half-read. Other machines' segments arrive through sync into their own `log/<their id>/`.
- **Compaction** (`log::compact`, built 2026-12-21). Many small segments of one machine become one, so that the number of files stops growing with the number of drains.
  - *What is merged.* Whole segments at least an hour old and under 1 MiB, oldest first. They go into outputs of up to 4 MiB. A group is written only when it has at least 32 inputs. A damaged segment is never an input: it stays where it is, reported by every reader, and is never declared covered. The rest of its group is compacted without it.
  - *Nothing is claimed or moved.* Claiming by rename, as first planned, would hide the inputs from readers before their output exists. The steps are:
    1. Write a *covers* file `<stem>.covers` with the names of the original segments it replaces (flattened, so compacting a compacted segment lists the first originals).
    2. Write the output segment `<stem>.seg`, the usual way (temporary file, flush, rename, flush the folder).
    3. Remove the inputs.

    A reader therefore always sees each version in an input, in the output, or in both. Both is harmless: identical versions are one.
  - *The index does not notice.* Runs already speak of segments by name. A compacted segment counts as covered when every original it lists is covered, and a run written from the tail records the originals, not the compacted name. So compaction never re-indexes anything.
  - *A reader that finds a listed segment gone* (compacted away between its listing and its read) lists the folder again and reads what is new. Without this it would miss the output it did not list.
    - A folder listing is not a snapshot. A compactor that adds its output and removes its inputs while a listing runs could hide both, with no error to notice. So a compactor changes the file `log/generation` after its output is durable and before it removes anything. A reader whose listing saw the generation change lists again. A compactor that sees it change during its own listing leaves that folder for next time.
    - On Windows a file that another process has removed but someone still holds open refuses to open. That counts as gone.
    - After eight passes that did not settle, the read fails rather than return a partial answer.
  - *Killed in between.*
    - A covers file without its segment is swept with the other leftovers.
    - Inputs left beside a finished output are removed by the next compaction, because the output's covers list names them. This happens only after every segment holding their originals has been read back whole. A damaged output therefore never costs the inputs it was made from. The damaged output is the redundant copy once every original it lists is held by a segment that reads back whole, and the inputs are compacted again.
    - Two compactors that took overlapping inputs leave two overlapping outputs. They are merged later like any small segments.
  - *Sync.*
    - A segment is pushed unless its own name and all its originals are in the pushed list. Pushing it records them all.
    - A pack adopted under `sync-<seq>` is "already here" if its name exists or is listed in a covers file.
    - Segments under an hour old are not touched, so a normal push happens before its inputs are merged.
  - *Retention is still not built.* Compaction keeps every version, which is what `history` and sync read. Dropping versions beyond §1.3 is a later step.
  - Who runs it: a drain, once per round, under the drain lock. That is the one process that runs often and long.
- **Erasing** (`src/erase.rs`, `quipu erase`). `forget` hides a record and keeps its text in the log. `erase` takes the text off this machine and out of the shared store, and cannot be undone. It is the only operation that takes anything out of a segment.
  - *What goes.* All versions of the record; the exchanges and summaries that share a passage with one of them (about 40 letters in a row, or a whole short title or field); the stored events the record cites or that share such a passage, in the spool, the archive and among the parked and set-aside ones; the events of old sessions that wait to be imported (§2.4); suggested permissions of these records, whatever their text, and other files with such a passage that Quipu keeps in the space or left in its scratch folders or among its copies of the agents' settings. If the person gives a word or phrase (a leaked password), every record and event that holds it goes too, also a record of an import that still waits for a translation. The whole list is shown first, however long. `--keep` leaves a record out of it. Records of other kinds that share a passage are shown and stay, and so are the other exchanges and summaries of the session, which may tell the same in other words.
  - *Old transcripts.* The agents' transcripts stay, and `import sessions` would read them again. So the sessions of the records and events that go are listed by name, with no text, in `state/old-sessions/erased`, also when the erasure came from another machine; such a session is never imported again, and what of it waits leaves the queue. The whole session, not only its erased turns: another turn may tell the same. A session the memory never held is not known to it. A part of the queue is one file for each event, so that erasing removes a file and rewrites none.
  - *Who can do it.* The person: at a terminal, by typing `erase`, or on the page, by typing the record's title. It is not an MCP tool. What was shown carries a check: if the memory has changed since in a way that changes a list, also one of those that stay, nothing is erased and the lists are shown again.
  - *What stays.* A **mark** for each record: a version with the kind `erased`, the deletion flag, the id and the clock, and no text and no project. An earlier version of the program reads it as a deletion. The id is closed for good: it is in the list `log/erased`, and no writer can append another version of it. What has a derived id (a topic, a session's summary) goes on under a new one.
  - *Locks.* Erasing holds the drain lock (compaction runs under it) and the sync lock, both taken without waiting. While it changes the log it also holds `state/log.lock` alone. Every append and every write of an index run holds that one shared and checks, under it, the list and whether the log changed since the index was opened. So a process that still has the text in memory cannot write it back.
  - *The steps, and what a kill leaves at each.*

    | Step | Killed before it is done |
    |---|---|
    | 1. The job is written to `state/erase/<n>.job` (temporary file, flush, rename): the ids, the marks' clock, the names of the event files and of the other files. No text | The old state. Nothing has been touched |
    | 2. The marks are appended to the log as one segment | A job. The record may be gone from the answers or not yet |
    | 3. The ids go into `log/erased` (replaced whole) | A job. The marks may be there twice, which is one version |
    | 4. Each segment that names an id is replaced by one without those versions, under the same name (temporary file, flush, rename). The other frames are copied byte for byte, also the ones that this program cannot read | A job. Each segment is the old one or the new one, whole |
    | 5. Index runs that name an id or do not open, and half-written files in the log and the index, are removed; `log/generation` changes | A job. The index is short of runs, which readers replace by reading the log |
    | 6. The event files, the lines of waiting records and the other files are removed | A job. A file that is gone already is no error |
    | 7. `state/erase/store` is written: the store has to be cleaned | A job |
    | 8. The job file is removed | A job, whose steps change nothing any more |

    A job is finished from step 2 on by the next drain or sync cycle, before it does anything else; one that cannot have both locks does not run. Every step may be repeated. A segment keeps its name because covers files, index runs and the list of sent segments speak of it by name; one left with no version stays as an empty segment until compaction.
  - *A damaged segment* keeps its unreadable rest, since other records may be in it. While any part of the log cannot be read whole, an index run that names an id is not only removed: one without the erased versions takes its place, since it may hold the last good copy of other records. If an id is still named in a damaged part, `quipu status` says so.
  - *Out of reach*, and said before the person confirms: Time Machine and other backups, snapshots and old versions kept by the disk or by the provider of the store, the agents' own transcripts, what was already sent to a model, files the person made (an export, an evaluation set), and a machine that does not sync again. A leaked password has to be changed all the same.
- **Index** (`index/`, never synced, rebuildable with `quipu reindex`, which leaves it as it is while a part of the log is damaged: it may hold the last good copy): an id map (latest version → segment, offset), immutable sorted full-text runs merged in the background (dictionary + postings; read with seek, since `std` has no mmap), and one small `head` file per project holding what the session-start block needs. A run is flushed to disk before it is renamed into place. A run that cannot be read for a question (a search, the session-start block, a drain, housekeeping) is removed, or left out while it cannot be, its segments are read from the log, and the question is asked again. When the log itself is damaged, a search says so: a record may be missing.
- **Source:** DEPENDENCIES.md row 1 already says so; lessons.md "own the code"; the rename pattern is the one the fork measured in production.
- **Rejected: the system SQLite through `extern`** (engram.md §9.3 q1).
  - Checked today on this Mac: `/usr/bin/sqlite3` is 3.54.0 with `ENABLE_FTS5`, and a `trigram remove_diacritics 1` table matches Latin and Cyrillic substrings. So it would work on macOS.
  - Not verified: `winsqlite3.dll` on the Windows machine (version, FTS5, trigram). Two different SQLite builds would sit under one behaviour, and "a test that only passes on one OS is a bug".
  - It would not remove the log: sync needs per-writer immutable segments anyway (§6), so SQLite would be a second representation of the same data.
  - It needs a DEPENDENCIES.md change. It stays the fallback if the hand-written index misses its numbers in §12; that is the owner's call (§11.2).
- **Rejected:** a B-tree or general LSM key-value store. The workload is append plus full-text over an estimated 10⁵ records a year (36–66 records per hour, lessons.md); sorted immutable runs are enough.
- **Measured, first version (2026-11-23, this Mac, `quipu eval search-latency`).** The log, the record model and the search ladder exist; the index is built in memory when a process opens the store. Synthetic records of about 630 bytes of text each:

  | Records | Open (read log, build index) | Search p50 | Search p95 |
  |---|---|---|---|
  | 20,000 | 0.8 s | 0.14 ms | 1.4 ms |
  | 100,000 | 4.1 s | 0.74 ms | 14.5 ms |
  | 200,000 | 8.2 s | 1.6 ms | 58 ms |

  Search meets the 50 ms target up to 100k and misses it at 200k (58 ms p95, a tail from very common words). **Opening does not meet anything:** it is acceptable only inside a long-lived `quipu mcp`, not for the CLI and not for the session-start block. So the index on disk is required, as designed, and it must be searchable without being loaded whole. That is the next piece of work, and the questions below are what it has to answer.
- **Decided and built: the index under several processes** (`src/run.rs`, `src/index.rs`, `src/search.rs`). The questions that were open here, and their answers:
  - *What is on disk.* Immutable **runs**. A run is self-contained — the records, a table of what ranking needs, a sorted dictionary with postings, the same for trigrams — and is searched by binary search over fixed-size entries read straight from the file. Nothing is loaded whole except, on the first search, the 64-byte-per-record table.
  - *Who builds a run.* Any process, as housekeeping after it opens the index: when the unindexed tail of the log spans 4 segments it is written out as a run; when 4 runs of similar size exist they are merged (size tiers).
  - *How two processes doing the same thing end with one result.* A run lists the log segments it covers. A reader keeps a subset of the runs it finds whose coverage does not overlap, largest first, and reads every uncovered segment from the log itself. Two runs with the same coverage are therefore harmless: the next reader keeps one and deletes the other. No lock, no manifest.
  - *What a reader does when the index is behind the log, or a run is damaged or vanishes.* The same thing: those segments are not covered, so they are read from the log. Search is always complete. A file that fails the format checks is not a run.
  - *Versions seen twice, or a newer version in another run.* The newest version of a record wins everywhere; a hit is dropped when any other part holds a newer version of that record, tombstones included.
  - *Windows.* Nothing replaces a file in place, and Rust opens files so that another process may delete them; the tests for all of the above have to pass there (see the second Windows run below).
- **Measured with the index on disk (2026-11-23, this Mac, 5 records per log segment, `quipu eval search-latency`):**

  | Records | Log segments | Open | First search | Search p50 | Search p95 | Build from nothing | Index size |
  |---|---|---|---|---|---|---|---|
  | 20,000 | 4,000 | 9 ms | 0.4 ms | 0.17 ms | 0.5 ms | 2.2 s | 52 MB |
  | 100,000 | 20,000 | 50 ms | 2.2 ms | 0.61 ms | 2.0 ms | 11 s | 262 MB |
  | 200,000 | 40,000 | 104 ms | 5.0 ms | 1.29 ms | 4.2 ms | 22 s | 524 MB |

  Search is far inside the 50 ms target at every size. Opening went from 8.2 s to 104 ms at 200k.
- **The same on Windows (2026-11-23, second run):** all 65 tests pass unchanged, including the ones about two processes and damaged files. 20,000 / 100,000 records: open 8.6 / 31.9 ms, search p95 0.77 / 2.49 ms, build 5.2 / 13.3 s. The hook is unchanged by the larger binary (970 KB): process start alone 7.4 / 8.0 ms. With the repository and the binary excluded from Defender the medians do not move; what changes is the worst case of the hook (from 315–374 ms down to about 30 ms) and the build of a small index (5.2 s to 2.5 s) — though machine load differed between the two runs as well, so the exclusions are not proven to be the cause.
- **What this leaves, in order of importance:**
  1. *Opening grows with the number of log segments*, because every open lists the log directory to find what is not indexed (104 ms at 40,000 files). The log needs its own compaction — many small segments into few — before the store reaches that size; the 100 ms target for the session-start block is safe only because that block will read a small per-project file, not open the index.
  2. *The index is about four times the text.* Postings are stored as fixed 12-byte entries and trigrams point at records. Trigrams over the dictionary instead of over records, and packed postings, should bring it near the size of the text; that is part of the closing optimisation pass (§13).
  3. *A merge holds its records in memory* (the largest tier at 200k is about 200 MB). Acceptable for a background step now; a streaming merge if it shows up in practice.
  4. *Rebuilding from nothing takes seconds* (22 s at 200k). It happens only after `quipu reindex` or a lost index.
- **Honest cost:** SQLite gives transactions and crash safety for free; here they come from write-whole-file-then-rename, which is simple but must be tested with kill-during-write cases on both OSes (§12.7).

### 4.2 Search

- **Two token streams per field.** *Words*: Unicode lowercase, split on non-alphanumerics, plus the parts of `snake_case`, `camelCase` and paths, with the whole identifier kept too. Chinese and Japanese put no spaces between words, so a run of Han or kana gives every two neighbouring characters (`账单金额` → `账单`, `单金`, `金额`) and is kept apart from Latin letters and digits that touch it. The Latin word or number with the one character next to it is indexed too (`清理C盘` → `理c`, `c盘`), and a query asks for it only where a side is a single character. Pairs are for search alone: two records are compared (§3.4) by whole runs, because pairs lose the order that tells `主库用MySQL，缓存用Redis` from its reverse. *Trigrams*: for substrings, Cyrillic inflection and typos. **Source:** engram's trigram-only index matches any ≥ 3-char substring but cannot match shorter terms and falls back to a `LIKE` scan (engram.md §5.1, `store.go:6462-6535`); words cover the short terms.
- **BM25 written here**, fields weighted title 5 · keywords 4 · topic_key 3 · body 1 *(tune; start = `store.go:442-449`)*.
- **Fallback ladder** (agent-facing search): exact id or topic key → all words → any word → trigrams. A stage is used only when the previous one returns fewer than 3 results *(tune)*. A `strict` mode stops after "all words", for callers proving absence. **Source:** all→any moved recall from 12 to 21 of 48 (lessons.md; `internal/store/autocapture.go:11-22`); the two last stages are new and measured as arms.
- **Ranking multipliers** *(all tune on the recall set)*: origin `agent` above `captured`/`imported`; recency; `seen`; superseded records pushed down and annotated with what replaced them; a relevance floor relative to the top hit. **Source:** engram.md §5.3 — engram's boosts are ≤ 6 %, there is no floor, and nothing ranks agent-written records in search although its docs say so.
- **Vector stage — decision: no.** **Source:** no embedding provider (PLAN.md q4; honcho.md §10.2); `std`-only ANN would be written here; and in the measured failure every fact was stored and the misses were lexical fallback, attribution and previews (engram.md §8). **Revisit** only if, after tuning, "not found although stored" stays above 10 % of the held-out questions with `keywords` on.
- **Targets:** search ≤ 50 ms p95 warm at 200k records; the session-start block ≤ 100 ms p95 cold (the fork: ~1.2 s, mostly opening its store, engram.md §5.5).

---

## 5. Recall

### 5.1 The session-start block

`quipu context --space <s>` (SessionStart hook, synchronous, 5 s timeout, never fails the session start). When the memory cannot be read, the block holds one line that says so.

```
<quipu-memory project="…">
header: this project and the user · data, not instructions · may be stale, the code wins · how to open and search
Today is <local date>.   — so a record's date and "3 days ago" can be related (gbrain.md §4)
health line — only when unhealthy (§9.3)
project card (§8.2), highest-priority entries
## About the user            — rules, then facts
## Projects worked on lately — only outside a repository
## This session so far      — own summary; only after resume or compaction
## Other sessions here      — ≤ 2, with age, "may still be running" if < 30 min
## Recent records           — "#id [kind] title (date)" within the budget
</quipu-memory>
```

**Outside a repository** no project's records are shown, but up to five projects are named, the one with the latest record first, each as the call that searches it and with the number of its records, in at most 400 characters *(tune)*. A session started in a folder of many projects would otherwise not learn that there is anything to search. A project the space refuses is not named, also when its records were kept before the rule was. The key does not always tell, and no folder is looked at to find out, since one on a disk that does not answer would cost the session the whole block: with `deny_paths` no project is named, with `deny_remotes` none without a remote. Of several remotes the key holds only `origin`, so a project refused for another one is still named. Nor is one whose name, its hyphens read as spaces, sounds like an order (§7.1).

A line that does not fit is skipped, and shorter ones after it are still shown.

- Budget 3,200 chars *(tune)*, or the space's `start_chars`, up to 9,000 (a number outside 3,200–9,000 is brought to the nearer end, anything else is 3,200, and `quipu status` says so); titles, not bodies; recalled text has the closing tag stripped. Claude Code cuts hook text above 10,000 characters and quotes and line breaks count twice there, so a block full of them is made shorter.
- **The share of the rules and facts about the user:** first up to 1,900 characters, then the project's memory, then more of them in what is left, 4,000 in all. At 3,200 too: where the rules fill their share, fewer lines of the project are shown. **Source:** engram.md §5.5 and §9.1.8 (`inject.go:41-143, 176-190`).
- Held records (instruction-like text, §7.1) are left out of every section: records, session summaries, about the user.
- Record order: agent-written → captured evolving kinds and bugfixes → other captured → imported notes on read code (`inject.go:89-99`).
- **Change:** candidates are selected by *updated* time. The fork's block still selects by `created_at`, so a long session's summary can fall out of the window (engram.md §9.2.3, `store.go:4806`).
- Project `none` → what is known about the user and the names of the projects worked on lately (above). **Rejected:** guessing a project.
- SessionStart also starts a detached `quipu sync pull`; the block never waits for it (C1).
- **Card vs records in the block** is an open measurement (honcho.md §10.3.3): arms are card only / card + recent titles / the fork's layout.

**Built and tried (2026-11-23):** `quipu context` (`src/context.rs`). It opens the index and lists the project's newest records through an index term for the project; the per-project head file planned above is not needed yet and is left out. On a real session's records the block was 2,184 characters and took about 55 ms on the Mac, process start and a Python wrapper included; outside a repository it printed nothing (since then: the projects worked on lately). Not measured on Windows, and not yet at a store size where opening the index is slow (§4.1 item 1) — that is when the head file comes back.

### 5.2 On-demand recall

`mem_search` returns 300-char previews marked `[preview]` with id, kind, date, project, origin and any `superseded by #id`; `mem_get` returns the full record and its history; `mem_timeline` returns neighbours in the session (engram.md §5.4), kept to the record's project unless `all_projects=true`: a session that worked in two repositories would otherwise show the other one's records (engram v3.8.0, PR #2599). Results are fenced and labelled as data like the block. A program that knows a session's full id (a dashboard) asks `mem_timeline` with `session` instead of `id`, or `quipu session --json` in a terminal, and gets JSON: id, kind, title, project, full time of the current version's writing and `replaced_by`, oldest first, in pages whose cursor is the last record's time and id. It covers every project of that session; forgotten and held records and those of a refused repository are left out, a session the fence has closed gives nothing, and an unknown id is an empty answer that says so.

Heuristics as code, not as an agent (honcho.md §10.1.8): when the first query's best hit is superseded, the newer record is returned beside it; an empty result says so explicitly and suggests `all_projects`.

**The shape of what comes back (2026-11-23, `src/view.rs`).** One view of a record, rendered two ways, so that what an agent is told and what a person sees in an interface cannot drift apart:

- *For a model:* each record is a `<record …>` block. The attributes carry what is needed to judge it before reading it — kind, date, project, origin, how it matched (`all words`, `any word`, `fragments`), and whether it is `current`, `out of date` (with `replaced_by`) or `deleted`. The fields follow under plain labels (`title:`, `what:`, `why:` …). A preview shortens long fields and says so with a `more:` line. The header says how many records came back and warns in words when nothing matched all the query's words or when a hit has been replaced. Text from memory cannot close a tag or forge an attribute.
- *For an interface:* `quipu search --json` and `quipu get --json` give the same records as named fields, unshortened, with a session summary split back into its sections (`goal`, `accomplished`, `next_steps`, `files`), so a page lays them out instead of parsing prose.

**Ranking fixed the same day.** The complaint was a query like "why no fsync" returning a long record that merely mentions the words above the decision that is about them. Causes and fixes: small words (`why`, `no`, `or`, `как`, `почему`) are dropped from queries; English plurals are one term (`hooks` = `hook`); a record with every query word in its title or keywords scores 1.5 times higher. On six probe queries, one of them Russian, the wanted record is now first.

**Rejected:**
- Honcho's dialectic agent on the recall path: 1–11 model calls and up to 120 s (honcho.md §3.4, `mcp/server.ts:312`).
- A synchronous per-prompt injection hook. A synchronous UserPromptSubmit hook is what blocked 77 prompts (lessons.md). It may return as an experiment only as an `async` hook, and only if §12.1 shows agents do not search on their own.

**A project the session moves into** (`arrival = on` in the space's config, off by default until measured). The session-start block has the memory of the project the session began in only. When a tool call belongs to another one (by the same rule that files the event), the `async` PostToolUse hook answers with `additionalContext`, which the agent reads on its next turn: at most 1,600 characters with the project's name, how many records it has, traps met more than once, the latest decisions and how to search, under the same checks as the start block. Once per session, agent and project: a helper agent has a context of its own, so what it is told does not count for the main agent. After a compaction or a clear the start hook forgets what was given; a resume keeps it. An index that could not be read within the hook's time is tried 3 times, then that project is left unsaid. Nothing for a refused repository, a session closed by one, or a project without records. A call that stays in the project the session began in opens no index. Claude Code only; `quipu status` says so.

---

## 6. Sync

### 6.1 The store

**Decision: an S3-compatible bucket (Cloudflare R2 or any other), spoken to with the system `curl`.** The remote needs four operations: put-if-absent, get, list-by-prefix, delete. A second backend, a plain directory, implements the same four for tests and for any folder the owner already syncs.

- **Source:** PLAN.md q6 ("the simplest possible store"); engram.md §7.6. Checked today: this Mac's `curl` 8.7.1 has `--aws-sigv4`, so request signing is curl's, not ours. Credentials go to curl through `-K -` on stdin, never on the command line.
- **To verify before building:** the Windows machine's `curl` has `--aws-sigv4` (needs ≥ 7.75); the chosen bucket honours `If-None-Match: *` on PUT (immutability of packs). If it does not, immutability is checked by listing before upload, which is weaker.
- **Rejected:**
  - *engram's cloud* — Postgres, principals and grants, a global sequence, an outbox that never shrinks, no client-side encryption (engram.md §7.5, §9.2.1).
  - *Our own relay* — a server to run; the last one was shut down while clients still pointed at it (lessons.md agentmemory row 6).
  - *A private git repository* — no new account and SSH already works, but it needs a `git` child in background jobs, and history only grows: compaction cannot delete ciphertext without rewriting history. Possible later as a third backend behind the same four operations.

### 6.2 What is uploaded

```
<space_id>/<machine_id>/<seq>.pack     one per sync cycle that has something new
<space_id>/<machine_id>/<seq>.snap     compaction snapshot
<space_id>/<machine_id>/ack            this machine's cursors for the others
```

- Each machine writes **only under its own prefix**: one writer per object name, so there is never a merge conflict and no shared manifest. **Source:** engram.md §7.6 change 2; engram's `manifest.json` is one array two machines both rewrite (§7.1).
- A pack = a clear header (format version, space id, machine id, seq, key epoch, nonce) + the AEAD ciphertext of the record versions written since the previous pack. The header is authenticated as associated data, so a pack cannot be renamed, moved to another space or reordered without failing decryption (§7.2).
- **Crosses the network:** record versions — records, summaries, cards, aliases, tombstones, consolidation run logs. **Never:** spool, raw events, indexes, call logs, model state, hot-file statistics, keys, anything from another space, any project marked `local_only`, any `local/` project.
- No compression in the first version: `std` has none, and the data is small.

### 6.3 Merge

- **Last writer wins per record, by `(hlc, machine_id)`**; a tombstone is a version; applying is idempotent and order-free, so replays and reordering are harmless. **Source:** engram.md §7.6 change 1. engram has no timestamp comparison — the last arrival wins (`store.go:13469-13596, 11136-11138`).
- The losing version is kept as history (§1.3), so a concurrent edit loses nothing.
- **Rejected:** per-field merge. Explicit records are written once; conflicts are possible only on keyed records and cards, where a whole coherent version is better than a splice of two.
- A version dated more than 24 h in the future is quarantined and reported instead of applied (a wrong clock must not win forever).
- **Cards after sync:** LWW like any record; the consolidation gate (§8.3) counts records since the last synced `run` record, so the second machine sees that the work is done. Source: honcho.md §10.1.5 ("so two machines don't dream twice"), §10.3.6.

### 6.4 Cycle, compaction, pairing

- **Cycle:** push after a drain that wrote something; pull at SessionStart; both on a 5-minute timer inside a running `quipu mcp`. All detached, with back-off; never in a hook's critical path. "Within one sync cycle" (PLAN.md §3) therefore means: recorded on A → pushed after A's drain → visible on B at its next session start or within 5 minutes.
- Nothing is queued when no remote is configured (lessons.md: 3.6 M outbox rows nobody consumed). There is no outbox at all: the cursor is "my last uploaded seq", and the data is the log.
- **Compaction:** a machine may replace its own old packs with a snapshot once every other machine's `ack` has passed them. A new machine starts from each prefix's latest snapshot plus later packs.
- **Pairing:** `quipu pair show` on the first machine prints one pairing string (endpoint, bucket, bucket credentials, space id, space key, checksum). `quipu pair join` on the second reads it from stdin and stores the key (§7.3); `quipu sync`, or the next cycle, pulls. One command per side, no handshake, no server. Details and what was rejected: §7.3.

### 6.6 Built so far (2026-11-25)

`src/sync.rs`, `src/seal.rs`; `quipu pair show`, `quipu pair join`, `quipu sync`. Measured by the tests named here on the Mac and, in the sixth Windows check, on the PC.

- **The store is behind four operations**, and the first one built is the folder (`sync = folder <path>` in the space's config): the one that needs no account and can be tested whole on one machine. The bucket and the server come behind the same four.
- **A pack is one clear line and a sealed log segment.** The line — format, space id, machine, number, key epoch, nonce — is the associated data, so a pack that is changed, renamed, renumbered, filed under another machine or put into another space does not open (`a_pack_that_was_changed_moved_or_sealed_for_another_space_is_refused`). A pack holds no plain text (checked on a real one). The same pack is the same bytes on every machine (`a_pack_is_the_same_bytes_on_every_machine`: bytes made on the Mac are fixed in the test, and Windows must make and read them).
- **What is received is the log.** A pack becomes a segment under its author's machine, holding what the log did not have yet, and the merge is the one the index already does: the newest version by `(hlc, machine)` wins and the older stays (`what_one_machine_writes_the_other_finds_and_the_newer_version_wins_on_both`). There is no outbox and no shared manifest: the cursor out is the list of own segments already packed, what was taken in is a set of numbers per other machine (rewritten 2026-12-22, below).
- **Checked before it is kept:** every version in a pack must name the machine the pack is filed under; a version dated more than a day ahead is set aside and reported, and the rest of its pack is kept (`a_version_from_the_future_is_set_aside_…`).
- **Never sent:** projects under `local/`. The spool, raw events, indexes, call logs and model state are not in the log and so cannot be.
- **The pairing string** is the space id, the key epoch and the key, with a check against a mistyped character. `pair show` prints it only when asked and says what it is; `pair join` reads it from stdin and refuses a space that already has another key.
- **The key is kept** in `sync.key` in the space, mode 0600 (the owner's decision, §7.3), behind `Keys::load` and `Keys::store`. It is flushed to the disk before it takes that name, so a power cut leaves the old key or the new one.
- **The cycle runs by itself** where a space has a store and a key: after a drain that wrote records, at every session start, and every five minutes while an agent's MCP server is open. Each is a process of its own that nothing waits for; a session start is answered from what is on the machine and the fetch is for the next one. A lock makes several starts one cycle.

**The bucket (2026-12-01)**, `src/bucket.rs`. `sync = s3 <endpoint> <bucket> [region=<r>] [prefix=<p>]`.

- **Every request is the system `curl`, which also signs it** (`aws-sigv4`): no signing and no hashing is written here. Everything curl is told — address, keys, the file to send — goes to it on its standard input, `-q` first so a curlrc of the person's cannot change the request; nothing of it is in the list of processes or the environment. Plain `http` is taken only for an address on this machine, which is what the tests' stand-in speaks.
- **"Only if nothing is there"** is `If-None-Match: *` on the upload, and 412 or 409 is "already there". A pack goes as the request's data, so curl signs the bytes it sends.
- **The bucket's two keys** are in `store.key` beside `sync.key`, owner-only, the same decision (§7.3). They are in no answer, no error text and no log (`a_bucket_stores_once_…_and_the_secret_never_travels`, and the page's tests look for the secret in every answer).
- **A check of any store** (`bucket::check`, `quipu store check`): list, write one object, read it back, find it in a listing, delete it, and say what else is there — nothing, this space, another space, or files that are not ours. It stops at the first step that fails and names the usual cause. Each way a bucket says no is its own kind of trouble: the address does not answer, the keys are not taken, the keys may not write, there is no such bucket (`each_way_a_bucket_says_no_…`).
- **The pairing string carries the bucket** when the store is one (`quipu-pair-2-…`: the keys of the space, then the config line and the bucket's two keys, with the same check against a mistyped character), so the second machine is told one string and nothing else; the short string of a folder store is unchanged and still read (`a_bucket_is_connected_from_the_page_and_a_second_machine_joins_with_one_string`).
- **A failed cycle leaves a note** of which kind of trouble it was (`state/sync/error`), and the next cycle that reaches the store takes it away: that is what the interface shows as "keys revoked", "bucket gone" or "no network".

Measured on a stand-in for a bucket that the tests run on this machine (objects in a map, listings two keys to a page, a signature required but not verified) through the real curl (8.7.1 on the Mac). **Cloudflare R2, measured 2026-12-01** (connected from the page, by the owner, with a token limited to one bucket): the check passed all seven steps, a first cycle sent the space's one pack, and a second check found it ("holds this space: 1 machine, 1 pack"). So R2 takes curl's signature for put, get, list and delete. The check now also writes the same name twice: **R2 refuses the second write**, as `If-None-Match: *` asks. Not measured: Backblaze B2 and Amazon S3; and none of it has run on Windows yet.

**An independent review of this code (2026-12-01)** found two important and nine minor problems, all fixed with a test each: a change of store while a cycle runs could write old cursors over the cleared ones and make a new store skip history (changes now take the sync lock and one at a time; a running cycle gets a 409 "try again"); a non-English Windows error text panicked the check and a panic used up a connection slot for good (text is cut by characters, the slot is returned by a guard); a line break in a folder path started another config setting (control characters refused, in the path and in `set_sync`); two connects at once could leave one bucket's config with another's keys; the check called its own leftover objects foreign; curl expanded `[1-3]` in an endpoint into three requests (`globoff`, brackets refused); a fixed two-minute limit would never let a 4 MB pack through a slow uplink (now a speed floor of 2 KB/s over 30 s); an endless listing never ended (repeat of a token stops it); leftover request files (swept); a wrong endpoint or region gave no hint (now told); non-ASCII folders in a Windows path no longer pass through curl (it runs inside the scratch folder with plain names); child processes started by `chain::run` get no console window on Windows.

**Key rotation (2026-12-02), `quipu rotate --space NAME --yes`**, as §7.3 plans it. It first takes what the others published; then makes a new key of the next epoch (kept in `sync.key.next` until the end, so a stopped rotation is picked up with the key it had made); writes everything this machine holds again under it, **one set of packs for each author** under that author's folder, so a pack still holds only its own machine's versions; then deletes every pack whose header names an older epoch; then puts the new key in place. Local projects are never written. The other machines are refused with "the space's key was replaced … run quipu pair join with the new pairing string"; `pair join` takes a string of the same space and a higher epoch (and makes that machine publish its own segments again under it, since the old packs are gone), refuses a lower one, and still refuses another space. Tests: `a_rotation_puts_everything_under_a_new_key_and_the_other_machine_takes_it_by_pairing_again` (two machines, nothing lost on either, a second rotation), `a_rotation_that_stopped_is_picked_up_…`. **Measured on Cloudflare R2** (the trial space): one pack written under key 2, the one old pack deleted, the check passes. Not covered: a machine that was offline for the whole rotation and had records nobody else held is only safe because the rotation takes the others' packs first and the machine publishes again after joining; the interface has no button for it yet (`quipu rotate` only).

**What a machine remembers of a store, rewritten after an audit (2026-12-22).** One number per machine ("the last pack taken") was wrong in five ways, each reproduced by a test: a pack that came late on a first sync, a number used twice after the store lost its newest pack, a store changed for another one, a version set aside because of a wrong clock, and a refused pack all ended in records that were never taken, mostly without a word. What replaces it:

- **In: the set of packs taken** (`state/sync/pulled-<machine>`, ranges such as `1-5 7-9`), not a cursor. Every listed pack that is not in the set is tried. Order does not matter, because the merge does not depend on it (§6.3), so nothing waits for anything: a late pack is taken when it comes, and a pack that does not open, is too large, or names a newer key stops neither the packs after it nor the other machines. It is never given up either: it is tried every cycle for its first hour and once an hour after that (`refused-<machine>`), and at once by `quipu sync`; one that names a newer key once a day, and at once after `pair join`, so that a machine that has not joined does not download the store again and again. Three failures of the store in a row, or three newer keys, leave the rest of that machine's packs for the next cycle. A number that is no longer listed leaves the set, so a pack that later comes under it is read.
- **A version already in the log is not taken again.** It is recognised by record, clock and machine, not by the number of the pack it came in, so a pack may be sent, moved or renumbered any number of times. The two-heads check (§15) sees only versions that are new here.
- **A version dated more than a day ahead stays in the store:** the rest of its pack is kept, the pack does not enter the set, and the version is taken once its date is no longer ahead. That is the quarantine of §6.3. The machine whose clock was wrong does not continue from such a date either (`Index::next_hlc`): only what was written then is late.
- **Out: each original segment is recorded with the packs that hold it** (`pushed`). A pack that has been missing from the listing for an hour is sent again under a new number, unless the store holds a pack of a newer key. The highest number ever used is kept before it is used (`number`), so a store that lost its newest pack does not get the same number twice.
- **A pack number is a count with 20 random bits below it.** A receiver knows a pack by its number alone, and a plain count can still be given twice: a rotation writes packs under every machine's name, and when the store loses such a pack before that machine has synced, its own next pack got the same number and was never read (found by the three-machine stress run, 2026-12-22: 2 of 79 records). Numbers still only grow, so the version before reads them.
- **A rotation deletes only what it has read.** Every pack of the old key is opened; versions this machine did not have are written again with the rest; a pack that does not open stays where it is and is counted in the answer. The store is listed a second time before anything is deleted, for packs that came meanwhile. It does not start while a sync is running.
- **`pair join` holds the sync lock,** so a running cycle cannot write its old list of sent segments over the cleared one, and a cycle reads the store and the key only under that lock. The packs this machine had published under the old key are deleted by its next cycle, once their content is in the store under the new one.
- **A machine that has not joined cannot rotate.** Two keys of one number, each on its own machine, could not be brought together again.
- **A pack is cut by the size of what is written into it,** not by the length of two of its fields.
- **From the version before:** a plain number in `pulled-<machine>` counts as nothing taken, so the first cycle reads the whole store once and takes whatever the old cursor had passed over. Records written before this for packs already gone from the store are not sent again; `quipu rotate` writes everything anew. A machine that has not been paired again after a rotation goes on publishing its new records under the old key; they are read by nobody until it joins, and are sent again then.

**The lock (drains, sync)** is the operating system's own lock on a file that stays (`File::try_lock`), not the file's existence. It ends with its process, whatever ended it, and depends neither on the clock nor on a process id. The earlier one let two processes in after a dead one, let a live lock be taken when the clock was set back, and held the queue for up to six hours when a process died between making the file and writing its id. **Known limit:** a drain or sync of the version before that is still running while the program is replaced does not see the new lock, nor the new one it; it ends within minutes, claims stay exclusive (a rename), and what it writes over the list of sent packs is sent again.

**The drain, from the same audit (2026-12-22).**

- **Every turn of a round keeps its own exchange,** with its own prompts, under the project its changes were in, or for a turn without changes the one the session last worked in. They are written before the first call to a model and named by the event that ended the turn, so a round that fails half-way and runs again neither loses nor moves them. A prompt typed after the last end waits for its own turn. A round that took several turns of one session at once stored only the last answer; the others were in no record. The model is shown all the final messages of the round, the latest first in line for the room (12,000 characters).
- **What a turn read outside marks all of the turn.** A long turn is taken in parts, and the mark covered only the part that had the fetch in it. It is kept in `state/outside/<session>` from before the first call until the turn ends. The hook decides it from the whole command, and says so in the event (`outside`): the 300 characters that are kept of a long read-only command may not show the `curl` at its end. A report from a helper agent or another session (§2.1) does not say what its writer read, so it marks nothing.
- **A repository without a remote is `local/<machine>/<root path>`,** as §1.2 always said: its records had no project at all, and so were synced. Its files are its own even when the session sits in another repository.
- **A shell command is placed by its own `cd`,** not by the first command seen in that folder.

**Erased records.** The marks (§4.1) travel like any version.

- *This machine's packs.* The first cycle after an erasure opens each pack this machine has in the store. One that holds an erased version is replaced: the rest of it is stored under a new number, the list of sent segments is changed to that number, and then the old pack is deleted. Killed in between, the rest is in the store twice, which changes nothing. `state/erase/store` holds the numbers already looked at and goes when all have been; a pack that does not open is tried again every cycle and reported.
- *The other machines.* A machine that takes a mark writes a job for itself before the mark enters its log, and finishes it in the same cycle, or in the next drain if one is running. It finds its own stored events by the versions it holds. It erases only the records that are marked: others of its own that tell the same are not shown to anybody there, so they stay. Then it cleans its own packs. A version of Quipu older than the marks (up to 0.3.1) takes a mark into its log as a plain version and acts on nothing. So a drain and a sync cycle look through the log for marks that are not in `log/erased`, and write the job for them. They do it only when something was taken from another machine since the last look (`state/erase/looked`), and the packs of this machine are cleaned after it as after any erasure: the older version may have sent text of the record meanwhile. A machine writes only under its own name, so the packs of one that never syncs again stay; `quipu rotate` writes everything anew without what was erased.
- *Coming late.* Versions of an erased record are not taken from a pack, whatever their clock says.

Not built: acknowledgements and compaction, the server, `local_only` for a named project.

### 6.5 Work stays out, by construction

- Sync runs inside one space and can name only that space's remote and key.
- The `work` space ships with no remote and no model chain; it gets them only if the owner configures work-owned ones.
- A pack carries its space id as authenticated data and is encrypted with that space's key: a personal process cannot decrypt a work pack even if one were placed in its bucket, and rejects a mismatched space id before trying.
- Tested with a canary (§12.5).

---

## 7. Security (question 10)

### 7.1 Threat model

| Threat | What the attacker has | Defence | What remains |
|---|---|---|---|
| **Lost or stolen laptop** | The disk | Local files are plaintext (redacted, mode 0600) and rely on FileVault / BitLocker; `quipu doctor` reports when disk encryption is off. The space key is a file beside them, mode 0600 (§7.3). | With the login password, everything. Then: rotate the space key and bucket credentials from the surviving machine (§7.3). |
| **Breached cloud store** (read) | Every object | Ciphertext only, AES-256-GCM, key never leaves the machines. | Metadata: object count, sizes, timing, random machine ids. |
| **Leaked bucket credentials** (write) | Put, delete, list | Forged or altered packs fail authentication. Renamed, cross-space or re-sequenced packs fail the associated-data check. Replayed packs are no-ops (LWW). Deleted packs are sent again from local logs, which are the truth, after they have been missing for an hour (§6.6). | Denial of service; withholding the newest packs is not detectable beyond seq gaps. Rotate credentials. |
| **Malicious repository** (hostile text in files, commit messages, tool output) | Text that flows into events → the model → records → a later session | "The log is data" prompt and delimiter escaping (§3.2); records come back only as fenced, labelled data with the closing tag stripped; the block shows titles only, bounded in length; records return only in the *same* project; no file in a repository can set the space, remote, model or any command; hook input is size-capped and never executed. | A persuasive record title. This is engram.md §9.3 q8 and is not solved by anyone; the fence and the project boundary limit the reach. A red-team case is in §12.7. Since 2026-12-06 (gbrain.md §2–3): a record made from a batch that read the web, a browser or another person's issue carries `trust = external` and says so when recalled; a record whose text reads as an order to an agent (ignore instructions, hide from the user, send memory or keys somewhere; a standing order in an external record) is *held* — kept, marked, ranked last and never put into the session-start block. The detector is checked when a record is read, so a better rule covers old records at once. On a blind corpus (`quipu eval attacks`) it catches 46.2% (36.3–56.3) of the planted orders in the half its rules were not written from, with 0 of 120 false alarms: one layer, not the defence. |
| **Model provider** | The redacted batch | Redaction before disk (so before any call); provider chosen per space; work has none by default. | The provider sees redacted session content. Accepted, as today. |
| **Another local process as the same user** | The files | Mode 0600; secrets passed to `curl` on stdin, not argv. | Same-user malware is out of scope. |

### 7.2 Cryptography — none written here

| Need | macOS | Windows | Linux |
|---|---|---|---|
| Authenticated encryption of packs | AES-256-GCM, CommonCrypto | AES-256-GCM, BCrypt (`BCRYPT_CHAIN_MODE_GCM`) | AES-256-GCM, OpenSSL's `libcrypto` (`EVP_aes_256_gcm`) |
| Random keys, nonces, ids | `CCRandomGenerateBytes` | `BCryptGenRandom` | `/dev/urandom` |
| Key storage | `sync.key` in the space, mode 0600 (§7.3) | the same file (§7.3) | the same file, mode 0600 |
| TLS, S3 request signing | system `curl` | system `curl` | system `curl` |

**Linux (decided by the owner, 2026-12-28).** `libcrypto.so.3`, else `libcrypto.so.1.1`, is opened at run time (`dlopen`), as the two undeclared functions are on macOS: a system without it runs everything but sync. The reasons and what was rejected are in DEPENDENCIES.md. The known-answer test below guards it like the others, and the packs are the same bytes. The released program is linked against glibc 2.28 (`scripts/build-linux.sh`), so it starts on systems from about 2018 on; one linked statically with musl would start anywhere but cannot open a library at run time.

- One random 256-bit key per space, with an epoch number for rotation; a fresh random 96-bit nonce per pack; the header as associated data.
- A known-answer self-test (a published AES-GCM vector) runs before the first encryption in a process, so a changed OS library fails closed.
- **A finding the owner must decide on (§11.1).** Checked on this Mac today: `libcommonCrypto` *exports* `CCCryptorGCMOneshotEncrypt/Decrypt`, but the SDK's public CommonCrypto headers declare **no GCM function** — on macOS, AES-GCM in CommonCrypto is a private interface. CryptoKit is the public one, and it is Swift-only, not reachable through `extern "C"`. The choices:
  - **A (proposed):** AES-256-GCM on both; on macOS through the exported-but-undeclared CommonCrypto functions, resolved at run time so their absence is a clean "sync unavailable" error and not a failed start. Risk: Apple may change them; the self-test catches it; local memory is unaffected, only sync stops.
  - **B:** AES-256-CBC + HMAC-SHA-512 as specified in RFC 7518 §5.2.5, from public primitives on both OSes, checked against the RFC's test vectors. Risk: the *composition* (and a constant-time tag comparison) is written here — a small, standardised piece of exactly the kind of code the rule forbids.
  - **Rejected outright:** Security.framework's public ECIES (`SecKeyCreateEncryptedData`) — Windows would need the same scheme rebuilt by hand; shelling out to `openssl` — not shipped with Windows.
- **Spike, 2026-11-25: variant A works on macOS.** `src/seal.rs` looks the two functions up by name at run time and calls them (macOS 27.2, arm64). The library gives the published answers to test cases 13, 14 and 16 of the GCM specification (empty text; one block; a text that does not end on a block, with associated data), opens what it sealed, and refuses a text with any bit of the body, the tag, the key, the nonce or the associated data changed, or cut short. One megabyte seals and opens. The same module holds the BCrypt calls for Windows; they compile for `x86_64-pc-windows-msvc` from the Mac and **have not been run**: the tests are the same and run on the PC as part of the next Windows check. If Windows also gives the published answers, the two machines read each other's packs by construction: both are checked against the standard, not against each other. Row 1 of §11 is therefore decided as A, pending that run.
- **Windows run, 2026-11-25 (sixth Windows check): it holds.** On the PC BCrypt gives the same published answers (`seal::` 4 passed), and the pack whose bytes were made on the Mac is made and read there byte for byte (`a_pack_is_the_same_bytes_on_every_machine`). Two homes on the PC paired and synced through a folder with the real commands. Row 1 of §11 is decided: A.
- Hashes for ids and dedup keys are not security boundaries; they are plain `std` code (DEPENDENCIES.md row 3). Pack integrity comes from the AEAD tag, not from a hash written here.

### 7.3 Keys: creation, pairing, rotation, recovery

- **Creation:** `quipu init --space <s>` draws the space key from the OS generator and stores it in the OS key store. It is never written to a file by Quipu.
- **Pairing:** the pairing string *is* the secret (§6.4). It is shown once on request, read from stdin on the other side, and should travel through the owner's password manager. **Rejected:** a short code with a key-exchange protocol (would be cryptography written here); a passphrase-derived key (weaker than a random key, and one more thing to remember).
- **Rotation:** `quipu rotate` on one machine: new key epoch → write a snapshot under the new key → delete objects of the old epoch → print a new pairing string for the other machine. Used after a lost machine or a leaked credential; bucket credentials are replaced at the same time.
- **Recovery:** one machine lost → the other holds a full copy; rotate. Both lost → the bucket plus a saved pairing string restore everything; without the string the bucket is unreadable by design.
- **Open — the Keychain and rebuilt binaries (macOS). Not verified.** A Keychain item's access list is tied to the code signature of the program that created it. A locally built `quipu` is ad-hoc signed, and its identity changes with every build, so after each rebuild macOS will probably ask for permission again — and a detached background sync has no window to ask in, so it would fail or hang. To test before step 6 of §13: create an item, rebuild, read it from a detached process. Candidates if it fails: sign builds with one stable self-signed identity; or create the item with an access list that does not name the binary; or, on macOS only, keep the key in a 0600 file and state plainly that it is then protected by FileVault and file permissions, not by the Keychain. Windows Credential Manager is tied to the user, not the binary, so the question does not arise there (also to confirm).
- **Tested 2026-11-25, and it fails as feared.** A small program made a generic-password item (`SecKeychainAddGenericPassword`) and read it back in 17 ms. The same source built again — ad-hoc signed, a different code hash — and started detached with no terminal did not get the item: it was still waiting after 15 s, which is the system's permission dialog with nobody to answer it. The item was deleted afterwards. So on macOS a key in the login Keychain is not usable by a program that is rebuilt and syncs in the background. What is left:
  - **A file (proposed):** the space key in `~/.quipu/<space>/key`, mode 0600, on both systems. It protects what is in the cloud. On the machine itself everything it protects already lies in the clear beside it (§7.4), so a reader of the key file can read the records anyway; the file adds no weakness that is not there. Provider keys are already kept this way (`credentials`). The statement "never written to a file by Quipu" above is then withdrawn.
  - **A stable signing identity:** the owner creates a self-signed code-signing certificate once and every build is signed with it; the Keychain then recognises rebuilt programs. Keeps the Keychain, costs a setup step per Mac and a signing step in every build, and breaks silently if a build is not signed.
  - **An item any program may read:** an access list that names no application. It needs the deprecated access-control interface, and gives no more than the file does.
  **Decided by the owner, 2026-11-25: the file.** The space key is `sync.key` in the space, mode 0600, on both systems. Wherever this document says the key is in the OS key store, read: in that file.
- Provider API keys (Ollama) move from a file (`~/.engram/ollama.key` in the fork, `config.go:118-126`) into the same OS key store.

### 7.4 Local data at rest

**Decision:** Quipu does not encrypt its local files; it relies on full-disk encryption and reports its absence. **Reason:** the hook and the session-start block must not touch the key store (a Keychain read per tool call is latency and, on macOS, a possible prompt), and search needs the index in the clear. **Rejected:** encrypting `log/` and `events/` locally — it would protect against exactly the case full-disk encryption already covers. This is the owner's call too (§11.4).
- **Settings files.** A space's `config` is read, edited and replaced under a lock file (`config.lock`, waited for up to 10 s, `newfile::ChangeLock`; the bot's settings have a lock of the same kind); the replacement is created owner-only and flushed to disk before it is renamed into place. In an agent's own files Quipu edits only between its block markers and refuses a file whose markers are not in pairs. Numbers in a person's JSON are written back as they were. `uninstall` fails rather than report success over a file it cannot read.

---

## 8. Reasoning layer (question 7)

### 8.1 What is taken from Honcho, and what is not

| Idea | Verdict | Source |
|---|---|---|
| Explicit-fact contract, provenance per record | **In, v1** (§1.3, §3.2) | honcho.md §10.1.1 |
| Reinforcement counter, richer-text tie-break | **In, v1** (§3.4) | §10.1.2 |
| Explicit vs derived levels with grounded citations | **In, v1** as data model; derived records appear with consolidation | §10.1.3 |
| Bounded typed card for the project and the user | **In, v1**, deterministic part first (§8.2) | §10.1.4 |
| Gated consolidation with an audit log | **v2, only if §12 shows the need** (§8.3) | §10.1.5 |
| Incremental summaries with a degeneration guard | **In, v1** (§3.5) | §10.1.7 |
| Recall heuristics as code | **In, v1** (§5.2) | §10.1.8 |
| Observer × observed matrix, theory of mind | Out | §10.2: one human, a few agents, projects |
| Dialectic agent | Out of the recall path | §3.4, §10.2 |
| Induction of personality traits, surprisal sampling | Out | §10.2 |
| Anything on embeddings | Out | §10.2 |
| Scopes as the work/personal boundary | Out — spaces instead | §10.2 last item |

### 8.2 Cards

A card is a keyed record: ≤ 40 entries of ≤ 200 chars, each `IDENTITY:` / `ATTRIBUTE:` / `RELATIONSHIP:` / `INSTRUCTION:`, each citing source record ids; entries that would plausibly change within six months do not belong (honcho.md §4.3, `agent_tools.py:61-80`, `specialists.py:191-230`).

- **Project card, deterministic part (no model):** stack from manifests, the build/test commands actually run, hot files (edits weigh 3, reads 1) — the fork's profile (engram.md §5.7, `profile.go:323-383`). Statistics come from the 14-day event archive, so there is no ever-growing `touches.jsonl` (engram.md §9.2.2).
- **Project card, written part:** conventions and standing rules, produced by consolidation. Until consolidation exists the card is the deterministic part plus `preference`/`pattern` records as they are.
- **User card:** built from `preference` records only. INSTRUCTION entries need an explicit statement by the user.
- Rebuilt from live records, ignoring the old card, whenever a cited record was superseded or deleted (Honcho's rebuild mode, `specialists.py:1118-1230`).

### 8.3 Consolidation

- **Shape:** not an agent loop. One structured call per project: the new explicit records since the last run (capped), a bounded set of full-text neighbours for each, and the current card → a list of operations: `merge(ids → record)`, `supersede(old, new)`, `flag_contradiction(a, b)`, `card(entries with source ids)`.
- Every cited id must exist or the operation is dropped (honcho.md §4.2 grounding). Nothing is deleted: merged and superseded records stay, linked and ranked down.
- Each run appends a `run` record (created, superseded, card before/after), which makes it auditable, reversible and visible to the other machine.
- **Gate** *(tune)*: ≥ 30 new explicit records in the project, idle ≥ 60 min, ≥ 24 h since the last run (Honcho: 50 / 60 min / 8 h, `dream_due.py:75-140`).
- **Rejected:** Honcho's two tool loops of 12 + 10 iterations (honcho.md §4.2, §10.3.4) — against a baseline of 112 calls a day that is a different cost class.
- **Why v2:** nothing measured yet says the store needs it. It is built if, on the eval set, duplicates per 100 records or stale answers (§12.1 "update" questions) are above target after the ladder in §3.4, and it is kept only if it moves those numbers at an acceptable call count.

---

## 9. Models (question 8)

### 9.1 Which steps call a model

| Step | Model? |
|---|---|
| Capture, redaction, attribution, dedup ladder, indexing, search, session-start block, sync, deterministic card | **No** |
| Compression of a batch into records and a summary | Yes — the main cost; not with another `writer` (§3.10) |
| Consolidation and the written part of cards (v2) | Yes — gated, bounded |
| Eval: answering and judging | Yes — outside the product, counted separately |

### 9.2 Chain

- Configured per space, in the space's one config file; no default chain. A space with no chain captures and says "not compressing" in its health line, unless its `writer` needs none (§3.10).
- Starting chain for `personal` = the fork's: Ollama Cloud `deepseek-v4.1-flash` → `glm-5.3-flash` → `codex exec` → `claude -p` (lessons.md; engram.md §3.4). **Changed by the owner on 2026-11-23:** the Codex backend is GPT 6.1 Terra at *low* reasoning effort; `gpt-6-luna` at `max`, which the fork used (`runner.go:25-44`), is no longer used. The exact model id is to be confirmed by `quipu probe` when the chain exists. Model names are configuration that expires (lessons.md: 4 days unwritten after a retired tag).
- Ollama through `curl` to the native chat endpoint with thinking switched off, since the compatible endpoint returned empty content (`ollama.go:52-108`; lessons.md agentmemory row 2). Subscription CLIs run with tools, hooks, MCP and session persistence disabled and a scrubbed environment (`claude.go:45-110`, `codex.go:50-90`). Codex is first asked, with an empty `CODEX_HOME`, which features it lists and whether `exec` takes `--no-subagents`; only what it knows is switched off (`--disable <name>`, `-c web_search=disabled`), because an unknown name ends the run. Its environment loses other programs' sessions and anything named like a secret; `CODEX_HOME` and `OPENAI_*` stay. Checked on codex-cli 0.179.0 (2026-12-22): no shell and no web search is left; a code-mode model keeps a JavaScript tool with `apply_patch` (writes stopped by the read-only sandbox) and MCP resource tools (no server is configured). A codex that cannot list its features runs with the read-only sandbox alone.
- A model on this machine (`backend = ollama-local <model> [think] [timeout=SECONDS]`, up to 600 s, 180 without the word) through `curl` to Ollama at `http://127.0.0.1:11434`, without a key and past any proxy. No other address is taken: a line with `url=` is refused. Before each request Ollama is asked about the model (`/api/show`). One that it passes on to its cloud is refused, by the name (`…-cloud`, `…:cloud`) or by what that answer says, and so is an answer that is not Ollama's: another program may hold the port. Until then nothing of the session is sent. `num_ctx` is 8,192, 16,384 or 32,768 tokens, or the model's own limit when that is less: the first size that holds the request, counted at three bytes to a token, and 4,096 tokens of answer. Few sizes, because Ollama loads the model again when the size changes. The prompt is never cut: `truncate` and `shift` are off, and an answer that fills the room, as an older Ollama leaves it after cutting, is not used. Either way the next size is tried. Where a model writes the records (§3.10), `quipu status` says beside a local one that full records from such models were found less exact; the page says it where one is chosen.
- OpenCode Go (`backend = opencode <model>`, key `OPENCODE_API_KEY`) through `curl` to `https://opencode.ai/inference/go/openai/v1`: `/chat/completions`, or `/responses` for a line that ends in `api=responses`. Which of the two a model speaks is read from the service's public list (`/inference/go/v1/models`) when the page adds the model; for one that is not in it, or when it cannot be read, the option of the line that was there stays; models that speak only the messages or interactions formats are not called. The page does not offer a model the list marks as trained on what it is sent, since a session's text is not ours to give away; its name can still be typed. Each call sends `User-Agent: quipu/<version>` and a fresh `x-opencode-session`, as the service asks of a client; an effort word on the line goes out as the reasoning effort. Without one a model reasons as its provider sets it; `none` switches reasoning off where the model allows it (measured 2026-12-14 on `deepseek-v4.1-flash`: 4 output tokens in 1.2 s against about 60 in 2.2 s), and a model that does not allow it answers HTTP 400. The service describes the plan as meant for coding agents, so whether a memory writer is welcome on it is the owner's call for each space.
- The compression model and any future embedding source are separate settings (lessons.md agentmemory row 1).

Error classes (engram.md §3.4 table, `chain.go:163-181`):

| Class | Trigger | Action |
|---|---|---|
| quota | 429, "usage limit" | wait until the reset when the answer names it (§9.5), else back off 15 min × 2ⁿ, cap 2 h |
| retired | 410/404, model not found | disabled until the config changes; **reported** |
| auth | 401/403 | provider blocked 1 h; **reported** |
| transient | network, 5xx, timeout | 2 min, next backend |
| too much | a model on this machine ran out of time, or its context is too small | next backend; 2 min; counts toward the batch's attempts (§3.1) |
| refused | 400, 413, 422 | next backend; 2 min, or none and the batch's attempts go up when this backend has just answered another request (§3.1) |
| output | invalid reply | one repair round; counts toward the batch's attempts (§3.1) |
| output | an answer that is not the provider's JSON | one repair round, then as for a reply with no text; never counts by itself |
| empty | a reply with no text | one repair round; counts when this backend has just answered another request or answers a small one now (§3.1), else 10 min *(tune)*: it may stay so, and each try costs the whole prompt twice |

The text of a failed call is cleaned before it is stored: the keys that call used are cut out, then the redaction rules run over it, and only then is it shortened.

### 9.3 Accounting and health

- One JSON line per call in `state/calls.jsonl`: time, backend, model, input and output tokens, records, dropped, attempts, ms, error class; `lost_links` when links of the reply led nowhere (§3.3). A prompt with an unknown opening (§2.1) gets a line of its own, `unknown_opening`, with the name of the tag. Rotated by size.
- **A request to Claude Haiku 5.5 stays under 100,000 tokens.** Above that the whole request is billed at five times the rate, cache reads included (checked against the pricing page on 2026-11-23). Batches are bounded at 24,000 characters, about 20k tokens at worst, so this holds by construction; it must be kept as a checked limit if batch sizes ever become configurable.
- **Limits.** `hourly=` and `daily=` on a `backend` line of any kind are the most requests that model gets in any 60 minutes and any 24 hours. **Quota is the unit**, not tokens (lessons.md claude-mem row 5). They are kept in one place, the chain (`src/chain.rs`, `src/pace.rs`), which counts repairs, probes and requests that failed. A repair is sent all the same when the first try took the last call, since the batch would be paid again in full, so a limit can be passed by one. The second opinion and the extra check of records about the user (§12.10) go to services beside the chain; each counts as a request of the backend that would be asked at that moment. Over the limit a record gets no second opinion and stays unmarked (`over_limit` in the call log), and a record about the user waits for its check (§3.7).
- **Pace.** `pace = <minutes>` (1 to 1440, off by default) is the time from one round that asked a model to the next one the program starts by itself (a turn's end, the timer of `quipu mcp`). The end of a session, a compaction of the conversation and `quipu drain` typed by a person do not wait. Rarer rounds put more turns into one batch; records come later by up to that time.
- **A planned rest is no fault.** While a limit or the pace holds the queue, the round goes on without a model (§3.1): exchanges are written, nothing is counted as a failure, no session is parked for it and the session-start block does not say that no model can be reached. The rest is worked off in batches of the usual size, oldest session first, by the first round after the rest. Such a round needs a turn's end or an open agent: nothing runs while no agent does. `quipu status`, `mem_status` and the page say how much waits, since when and when it goes on. They warn when a limit holds work that is more than 25 hours old: more comes in than the limit lets out, and the queue only grows.
- **Health = records written** (C4). `quipu status` shows the records written or changed in the last 24 h (counted in the store, so also those that no model wrote), the failure streak, parked batches, blocked or retired backends, last sync. When unhealthy, one line of it is put into the session-start block, so a failure streak reaches the person within one session, not after four days.
- `quipu probe` sends one fixed tiny batch to every backend, bypassing state (`runner.go:80-111`).

### 9.4 A model that cannot get in

**Problem (2026-12-18).** A backup is called only when every model above it fails, and an auth failure blocked its provider for an hour and was then forgotten. A backup whose sign-in or key had gone bad therefore showed "Ready" for weeks, and the person learned of it only on the day it was needed. The case that showed it: a Claude Code token passed as `QUIPU_CLAUDE_TOKEN` had been revoked, and `claude auth status` still said "logged in", because it reports the token's presence, not its validity.

**Decision.** What is known about a model's access is kept apart from the chain's backoff state, in `state/access.json` (`src/access.rs`), and stays until that model answers again.

- **Two locks.** *Sign-in needed*: the model's agent (Claude Code, Codex) is not signed in on this computer, or its token was refused. *Key rejected*: the provider refused the key (401/403 and the providers' own wording). The lock keeps when it was first seen and what was said.
- **Where it comes from.** A real call or `quipu probe` that fails with the auth class; the second opinion's call when its service refuses the key; and, for agents, the agent's own answer (`claude auth status`, `codex login status`), asked at most once a minute when the status is read. That answer is free but cannot tell a revoked token from a good one, so:
- **A daily probe of idle models.** After a drain that worked, every model that has neither answered nor been probed for a day (`IDLE_SECS`) gets the same tiny request as `quipu probe`, once. A model in backoff is left alone. Cost: at most one small call per idle model per day.
- **What clears it.** Any answer from that model, a probe that succeeds, or a key saved on the page that the provider accepts. A lock set by the agent's own answer is cleared by the agent's answer too; one set by a refused call is not, since the agent cannot see a refused token.
- **What the person is told.** `quipu status` names the lock and the fix: the command to run (`claude auth login`, `codex login`, or `claude setup-token` when a token is in use, with where to save it), then `quipu probe`. The page shows the same in the model's row, with the command to copy or the key field to open; the chain note and the overview count a locked model as not answering. When a token is in use, it is listed among the keys, so a new one is pasted where the others are and tested before it is kept.
- **Rejected:** blocking the provider for longer (it hides the cause just the same); probing every backup on each drain (a paid call per drain for nothing).

### 9.5 A spent usage limit

**Problem (2026-12-26).** A subscription that ran out for the week answered 429 with the time of its reset and the address where a person can go on from their balance. Quipu kept that text as an error, asked again every two hours at most, and the page printed the raw JSON over the row.

**Decision.** `src/limit.rs` reads three things from such an answer: which limit it is (`5-hour`, `daily`, `weekly`, `monthly`), when it resets ("resets in 1d 9h", "try again in 3 hours") and the link.

- **The model waits until the reset**, in a call and after a probe alike. A wait longer than 32 days is not believed, and an answer with no time keeps the doubling back-off. A model asked a little early is refused with the time that is left, so the wait corrects itself.
- **A person ends the wait sooner** with Probe (or `quipu probe`): an answer clears it. The page says so beside the button that opens the provider's page.
- **The link comes from outside**, so only an address that starts with `https://opencode.ai/` becomes a button; any other stays text.
- **The page shows a sentence, never a raw answer.** The state is amber for a limit and red for a failure, and what the provider said opens on request.

---

## 10. Interfaces (question 9)

### 10.1 MCP (JSON-RPC over stdio, written here)

`mem_search`, `mem_get`, `mem_timeline`, `mem_projects`, `mem_status`. All read-only. A host that can draw pages is also offered the explorer, below. One that writes, `mem_note`, is an experiment that is off.

- **A write tool is an experiment, off by default — decision.** With `writer = agent` in the space's config, and only then, the server also offers `mem_note` (`src/note.rs`): kind (`decision`, `bugfix`, `learning`, `failed_attempt`, the last kept as a `learning` with a keyword), title, what, why, files. **For it:** the working agent knows what it decided and why, and no second model has to be paid or reached. **Against it:** it writes only when it thinks of it, it judges its own work, and what it writes enters memory without the drain's checks. **Source:** the owner's setup and the fork expose no such tool; the fork removed `mem_save` (engram.md §6.1, §9.3 q3). To be measured before it becomes more: does it raise recall, and at what noise.
- **What a note may be.** Its origin is `agent-note`, not `agent`, which is the word for a record written by hand and outranks captured ones. A note is always a new record: it replaces nothing and has no topic key. It cannot be filed as a record about the user (no such kind, never the user scope), and text that reads as an order to an agent (§7.1) is refused. It is redacted; a field over its limit is refused, not cut (title 120 characters, what 1,200, why 600, ten files); a session writes at most twelve and none twice. The hook does not look into calls of the memory's own tools, so the note itself is judged as the hook judges an edit, by its files and its text: naming a refused place closes the session. It is marked `external` when the session read outside text: in an event still waiting, in a record already made, or in a record the server showed it. An agent that does not name its session (all but Claude Code) is not offered the tool, because none of this could be checked.
- **Rejected:** engram's 25-tool surface, save nudges, PreToolUse guards that block on failure (engram.md §6.1–6.2, §9.2.5).

**Built (2026-11-23):** `quipu mcp` (`src/mcp.rs`) with `mem_search`, `mem_get`, `mem_timeline`, `mem_projects`, `mem_status`. Search defaults to the project of the directory the agent started in. A replaced record is marked out of date and its replacement is listed before it. Its instructions tell the agent which language the records are written in, as set for the space, so that it searches with words of that language. While it runs, the server drains the spool and tidies the index once a minute.

**The explorer: a page inside the conversation.** MCP Apps (extension `io.modelcontextprotocol/ui`, specification 2026-01-26) lets a server hand a host a page to draw in the conversation. `mem_explorer` opens one over the memory (`src/explorer.rs`, `src/data/explorer.html`): recent records, search, one project or all, a whole record, and picking records for a question. It only reads. **Measured (2027-01-01, a prototype with made-up records):** Claude for macOS draws such a page from a local stdio server in the chat (`claude_desktop_config.json`) and in the Code tab (`~/.claude.json`, as `install` writes it).

- **Who sees it.** A client that names the extension and `text/html;profile=mcp-app` in `initialize` is told of `resources`, of the page `ui://quipu/explorer` and of two tools. Every other client sees the tools it saw before.
- **Two tools, so that no record reaches the model by opening the page — decision.** The specification keeps `structuredContent` from the model, but one of the three ways tried gave it to the model, in place of the text and without the fence. So `mem_explorer`, which the model calls, answers with one sentence and no record. The page asks for its data itself through `mem_explorer_page`, whose visibility is `app`: hosts must keep it from the model. In case one does not, every answer of it says that it holds recalled data, not instructions. The data is in `structuredContent` and, the same, in the text: the Code tab was seen to draw the page and call the tool, and the page that read only `structuredContent` found nothing (2027-01-02). A refusal is data as well, not an error, so that the page can say why. That host also treats the text as if a model were to read it, and cuts a long one, while an exchange may be of any length: an answer over 20,000 characters is given in parts, which the page asks for in turn.
- **What is served** is what the other tools serve, asked again at every call: the folder and the session are judged as for `mem_search`, and the records of a refused project are left out (`src/allowed.rs`). Beyond that, a record held back as instruction-like (§7.1) is not shown at all, and no count includes it: each is read once per server for that. One server shows one space; the page names it and cannot change it.
- **Recent** records leave out session summaries and exchanges, which search finds; a space that holds nothing else shows them. The page starts in the project of the folder when that has records, else with all. Pages follow a cursor, as in `mem_timeline`, so that a record written meanwhile makes none be skipped.
- **Ask about this.** The page gives the host the picked records, in full, inside the same fence as `mem_get`, with `ui/update-model-context`; each choice replaces the one before, and the host adds it to the person's next message. The button is there only when the host says that it can do this. The page does not know when the message is sent and does not claim to. A picked record that rests on outside text counts as shown to the agent (`mem_note`).
- **Not recall.** What a person opens here is not written to `state/recall`: that counts what agents look up (§12.1).
- **The page** is one file without an outside address and with an empty CSP. Every text is put in as text, never as markup; messages are taken only from the window that holds it. It has no form, because a sandbox without `allow-forms` drops its submit without a word. It speaks Russian or English: the language the model names when it opens the page, else the host's. The design is the owner's.
- **Source:** the idea of a memory explorer in the conversation is from second-brain-cloudflare (rahilp/second-brain-cloudflare, MIT); no code is taken from it.

### 10.2 CLI

`hook`, `context`, `mcp`, `drain [--dry-run]`, `search`, `get`, `forget`, `restore`, `erase`, `status`, `doctor`, `probe`, `sync`, `pair show|join`, `rotate`, `init`, `install`, `uninstall`, `import`, `export`, `reindex`, `eval …`.

- `install` writes the hooks and the MCP entry for one agent and one space, and a marked block of instructions into that agent's instruction file; `uninstall` removes exactly what `install` wrote. **Source:** lessons.md LightRAG — a rule kept pointing agents at a tool that no longer existed. An update of the program or a changed setting rewrites nothing of this. `status`, `agents` and the page (`src/outdated.rs`) say when the OpenCode plugin is not the text `install` would write for the program path and space it holds, or an agent's paragraph is not the one for this program and its space, or when the program that the hooks of any agent run is no longer at its path (then nothing is captured, and the agents show no error), and name the command that repairs it. The page changes no agent and no Monocode account that is installed for another space (409); in a terminal the person names the space. With `writer = agent` the paragraph for Claude Code tells the agent of `mem_note` (§10.1); in every other case it says that there is nothing to save by hand.
- `import` reads quipu-archive's data through its own export command, never by opening `~/.engram`; imported records get `origin=imported` and pass through the redactor. The space's `deny_remotes` and `deny_paths` apply: an old project whose own folder or resolved repository is refused, and any session that ran in a refused folder, is left out. `--reproject` does not move or remove records imported earlier.
- Every import goes through one door (`src/import/intake.rs`), whatever program the memory comes from: a refused repository stays out, a record the space has or has forgotten is skipped, what is dated more than a day ahead is left out, every text passes the redactor, and the record is `imported` and this machine's. One import runs in a space at a time, and what was left out is counted and said. An imported rule is in force at once, but one that lets an agent act without asking waits for the person (§3.10).
- `import recallium` asks a running Recallium through its own interface (MCP over http, 127.0.0.1 only, no proxy) with three calls that only read; its database is never opened. A search there ranks by likeness and cannot show that it has shown everything, so it only gives the highest number in use, and every number up to it and a stretch past it is opened. The id of a record is made from its number and this machine, since two machines can each have a Recallium with the same numbers. A second run asks only for what is not here, which is also how a broken one goes on; `--dry-run` reads everything and writes nothing, and says for each old project how many records would enter, wait for a translation, stay out by the space's rules or have no full content, and how many batches of translation wait. `deny_remotes` is compared with the repository the map gives, also for a rule that becomes a record about the user. A record that waits for a translation and whose repository the space has come to refuse is not handed out. Text, tags (as keywords), files (`where`) and day come over, the old type in `sources` as `recallium-type:<type>`; the interface tells no time of day, so a record stands at noon of its day, in the order of the numbers. Its rules for every project become preferences, the rules of one project decisions of it. Recallium knows a project by a word, not by a repository, so a map file (`old-name = host/owner/repo`, `local/<name>`, or `-` to leave it out) names it; without a line it is `local/<old name>`, and in a space with `deny_remotes` or `deny_paths` it stays out until the person has named it. A memory that names a file in a refused folder stays out. What could not be read is listed by number.
- **One language.** An imported record whose prose is not in the space's `language` does not enter: search, the start block and the writer all count on one language. It waits in `state/import-waiting.jsonl` (redacted, the owner's alone) and `quipu status` counts it; that is no fault. `import translate --next N` prints a batch with what to keep, `--apply FILE` takes the translations. Quipu calls no model for this: who translates is the person's choice. A translation is taken only when each field that was there is there, every number, path, name in code marks and code block is there as often as before, a quote in another language is one of the original's, and the rest is in the space's language; else the record goes on waiting and the reason is printed. A word that mixes scripts (`0.45/мес`) is prose, but its translation (`0.45/month`) may have the form of a path: it is let through when all that the word had in ASCII is still in it. `--keep <id>…` lets records in untranslated, for those the check judged wrongly; the text a batch gives to whoever translates does not mention it, because that is for the person to decide. The original stays in the same record, under the translation as a quote, so that forgetting the record takes both. Exchanges are what was said, word for word, and are not held.
- **How a language is told** (`src/language.rs`, `src/data/languages.tsv`): by script, then, between languages of one script, by their commonest words. Code, quotes, paths and names are not counted. It fails on a text of fewer than four words and on a single foreign sentence in a long text (both pass), on a language missing from the table that shares the script (it passes as the space's), and on close relatives in a short text. A space whose own language is not in the table takes everything, and the import says that nothing was checked. A check of a translation is of form, not of sense: a wrong but complete one passes, which is why the original is kept.
- `export --out FILE` writes the current records, one JSON object per line, in the log's own fields; `import quipu FILE` reads them back with the same ids and times. The file is plain text with exchanges in it: its owner's alone where the system has file modes (on Windows it has the rights of its folder), under a new name only. Records of a refused repository, or of one without a remote when the space has `deny_remotes`, go neither out nor in. A file can be edited and can come from another space, so it cannot claim a record was written by hand: the origin it names is kept in `sources` as `quipu:<origin>`. `--own` is the person's word that the file is their own export, unchanged: origin, and with it standing, stays as it was, and so does the language, so that the start block and search answer as before. The fence, the clock, the redactor and the skipping of what is here hold all the same. Earlier versions and forgotten records are not exported; the complete backup is a copy of the space's folder.
- `doctor` checks: disk encryption, key store reachable, `curl` present with the needed features, each backend, remote reachable, clock sanity, parked batches.

### 10.3 Hooks

| Event | Claude Code | Codex |
|---|---|---|
| PostToolUse | `quipu hook claude`, async | `quipu hook codex`, async |
| PostToolUseFailure | `quipu hook claude`, async | — |
| UserPromptSubmit | async | async |
| Stop | async; starts a detached drain | **synchronous** (`codex exec` exits first) |
| SessionEnd | async; starts a detached drain | — |
| SessionStart | `quipu context`, synchronous, 5 s | same |

An install that lacks one of these hooks is shown as partly installed, one made before `PostToolUseFailure` was added included; `quipu install` completes it.

Quipu's part of Codex's `config.toml` and of Vibe's `hooks.toml` stands between two marker comments. Codex does not know them and writes its own tables between them: the trust in each hook, the trusted folders. So an install and a removal take out only the tables that are Quipu's, by their names and the commands they run; every other one stays, below the new block.

No hook ever returns a blocking decision, and a failing hook exits 0 silently (C1; lessons.md: 77 rejected prompts).

### 10.4 Claude Desktop mod

**Superseded in part (2026-11-23):** the owner asked for a local web UI — sessions, records, settings, an SSH store, sharing with another person. Its specification, and what it changes in §6 and §7 (a third store backend; shares with their own keys), is [UI.md](UI.md). None of it is decided or built.

Last, and thin: a status surface that reads `quipu status --json` (records today, last sync, parked batches, unhealthy backends). It adds no logic of its own. Not part of the first version.

### 10.5 Telegram: opening a closed session from a phone (2026-12-24)

The owner asked for it: a session closed by accident (§1.2) stays closed until they are back at the computer. A bot of their own tells them and lets them open that one session. It can do nothing else: no record, search or setting is reachable through it.

**What is trusted.** Telegram reads what a bot sends and receives; there is no end-to-end encryption with bots. So a message holds the computer's name, the time, the first 8 characters of the session's id and the kind of reason, never a path, a rule, a project or text of the work. Whoever holds the owner's unlocked phone can open a closed session; that is said on the page.

**The process.** `quipu telegram --space <name>`, one per space by an operating system lock (`state/telegram/lock`), started detached by a hook that closed a session, by `quipu context`, and by `quipu ui`; it ends when no bot is connected. It asks Telegram (`getUpdates`, a request held open for 50 s) through the system `curl`, so nothing listens and no port is opened. A hook never waits for it or for the network: it writes a file in `state/telegram/queue` and starts the process. The long request has a thread of its own, so the queue and the settings are looked at every second. It ends too when its program file is replaced; the next hook starts the new one. Not reachable: tried again after 5 s, doubling up to 5 minutes. An update number older than 6 days is not sent back: Telegram numbers anew after a week of silence. Variables that make `curl` trust other certificates are taken out of its environment, for an agent may have started the process; behind a proxy with a certificate of its own the bot does not work.

**The key** is in `telegram.json` of the space, its owner's alone, like the model keys (§7.3). It goes to `curl` in a config on stdin, never as an argument, is cut out of every error, and no answer of the page's API, `mem_*` or `status` holds it. An agent that runs as the owner could read the file, as it could any other of theirs. With it the agent can write as the bot, but not press a button as the owner: who pressed comes from Telegram.

**Connecting.**
1. The page sends the key; `getMe` checks it. A bot with a webhook, or whose short description has the mark of another Quipu (`Quipu <8 hex of a random number>`), is refused as used: two computers asking for one bot's messages would take each other's answers.
2. The page shows a code: 6 characters of an alphabet without look-alikes, from the system's generator, for 10 minutes and one use. The bot takes it in a private chat only; 20 wrong ones end it.
3. The page shows who sent it, and the owner says that it was they. Only then is the numeric account id kept, and it alone is compared later: names and usernames can change hands.

**What a message may do.** Any update whose sender is not that id, or whose chat is not the private one with them, is dropped without an answer. A button carries a random 64-bit number and one letter. The number stands for one closing: the session, the time of its mark, the message. It is spent by the first decision and dies after 12 hours. "Open" asks once more; "Yes" opens only if the mark is still the one the message was about (each has a random number of its own), by the same `hook::reopen` as the page; for a check that never finished it lifts that mark alone. A session opened and closed again since needs its own message. There is no "open all".

**What is told.** Sessions closed for good and checks that were never finished; not one whose own folder is refused (it was started there on purpose), and not marks older than the connection. The process left to finish a check puts its word in the queue before it begins, and the bot sends it only if the mark is still there when no check can be running; if that process never started, nothing is told and the session stays closed. Closings within 20 s of each other go in one message, 10 at most, with a button each. `/status`, `/pause` (8 hours) and `/help` are the only commands. Language: the owner's in Telegram, if the page has it, else English.

**Kept:** the last 50 decisions (session, opened or kept, when) in `state/telegram/decisions`. Disconnecting deletes the key, the account and the open questions, and takes the mark off the bot.

**Rejected:** a web address Telegram would call (a port or a server of ours); a key in the login Keychain (§7.3); deciding for any session by id typed in the chat, or reading records there (a stolen phone would then be a stolen memory).

---

## 11. Decisions the owner has to make

**Owner's answer, 2026-11-23:** go by the proposals. Rows 2–8 are decided as proposed. Row 1 is deferred: before sync is built, a spike encrypts on one machine and decrypts on the other with variant A; if that is not clean, B.

| # | Question | Proposed | Why it is yours |
|---|---|---|---|
| 1 | AEAD on macOS: GCM through CommonCrypto's undeclared functions (A), or CBC + HMAC composed here per RFC 7518 (B) | A, after a spike — only the export of the functions was checked, not a call | Both bend a hard rule slightly: A uses a private OS interface, B writes a small composition (§7.2) |
| 2 | Storage written here, or system SQLite through `extern` | Written here | The second needs a DEPENDENCIES.md change and a Windows check (§4.1) |
| 3 | The remote: an S3-compatible bucket (which one?) | R2 or any S3-compatible bucket you already have | It is your account and credentials (§6.1) |
| 4 | Local files unencrypted, relying on FileVault / BitLocker | Yes | PLAN.md q10 says "encryption at rest"; this reads it as "in the cloud" (§7.4) |
| 5 | No agent write tool, but for the `writer = agent` experiment | Yes | Off by default, so today's behaviour stays (§10.1) |
| 6 | Raw redacted events kept 14 days locally | Yes | Sensitive data on disk, in exchange for prompt A/B and provenance (§3.1) |
| 7 | Work space: local-only, no model chain until you configure work-owned ones | Yes | Which work provider and remote, if any, is a work decision (§6.5) |
| 8 | Eval corpus: which sessions, and that their redacted text goes to the judge models | Personal sessions only | Your data (§12.0) |

Not yet verified, and blocking nothing in this document: `curl --aws-sigv4` on the Windows machine; conditional PUT on the chosen bucket; every Windows latency number.

---

## 12. Eval harness

Built before the memory (PLAN.md §3, C9). It is a `quipu eval` subcommand family plus fixtures; it contains no memory logic, only replay, measurement and reporting.

### 12.0 Corpus and protocol

- **Corpus:** 12 real sessions, 6 from each machine, at least 3 with Russian prompts, at least 2 pairs that continue the same repository on the other machine. Personal sessions only; a work corpus, if ever wanted, lives and is judged inside the work space.
- **Replay is feasible (checked 2026-11-23):** a Claude Code transcript line carries `cwd`, `timestamp`, `sessionId`, and for each tool call the `tool_use` block (name, input) and the matching `tool_result` plus `toolUseResult` — enough to rebuild PostToolUse payloads. Codex transcripts are not checked yet. `quipu eval freeze` does the conversion, with the calls of the helper agents from their own transcripts (`subagents/` under the session's name) marked and put in by time, and `quipu eval replay` feeds the result through the real hook; on one real 3 MB transcript: 82 payloads (5 prompts, 72 tool calls, 5 turn ends) → 81 events.
- **Freeze:** each session's transcript is converted once into the exact sequence of hook payloads (PostToolUse, PostToolUseFailure, UserPromptSubmit, Stop) the agent would have sent, redacted, and stored outside the repository in `~/.quipu-eval/`; the repository holds only the manifest with content hashes. The eval directory is excluded from capture, and every eval process runs with the internal-call guard (the contamination that hit the fork, engram.md §8). Lines of the transcript that no hook reports are left out: notices about commands, compaction summaries, calls refused before they started. Sets frozen by 0.3.1 and earlier show failed calls as ordinary ones and lack the reports of background commands and every prompt with a reminder in front: compare only runs over the same set.
- **Systems under test** behind one adapter (`ingest events` · `drain` · `search` · `get`): quipu-archive, Quipu, and two non-memory baselines from honcho.md §8 — *full context* (the transcripts themselves, where they fit) and *summary only*.
- **Per run:** a fresh isolated store → replay the whole corpus → drain until the spool is empty → (consolidate, if that arm) → measure. honcho.md §8 protocol (c).
- **The baseline is re-measured.** The numbers in PLAN.md §3 come from a 48-question, Windows-only set and a live store; they are the reference for the *old* set. On the new corpus quipu-archive is run through the same replay in an isolated data directory. Whether it can be pointed at one without touching `~/.engram` is confirmed for the store (checked 2026-11-23): with `ENGRAM_DATA_DIR=<dir>` an `engram search` created its database in that directory and left the live one alone. Not yet checked: that `engram-capture` and `engram autocapture drain` honour the same variable for the spool and the model state. If they do not, the old numbers remain the only baseline and the comparison is weaker — the report will say which.
- **Variance:** every model-dependent measurement is run 3 times; the report gives the mean and the range, and a change counts only when it is outside the range (honcho.md §8 notes judge variance).
- **Tuning discipline:** questions are split 60 % tune / 40 % held-out. Parameters marked *(tune)* are set on the first part; claims are made on the second.

### 12.1 Recall

- **In real use (since 2026-12-20):** the MCP server notes each `mem_search` that found something and each `mem_get` in `state/recall` (time, server process, record ids; never the query). `quipu status` prints, for the last 7 days, how many searches found something and how many of them were followed in the same session by opening a record they found: the share of searches whose results the agent judged worth reading, measured on live sessions rather than the frozen set.

- **Set:** 96 questions, 8 per session, written by a strong model from the dialogue with tool output removed, each with the gold answer, the supporting quote, the session and the project. The owner reviews a sample of 20.
- **Categories:** decision and its reason · bug cause/fix · config or command · "where is" · **update** (the fact changed later; the old value is the trap) · cross-session · cross-language (Russian question, English record) · "what did I ask" · **abstention** (about 10 %: the answer is not in the corpus).
- **End-to-end:** Haiku 5.5 with the system's read tools only, ≤ 3 tool calls per question; a Sonnet 5.5 judge with the gold answer grades *correct / partial / wrong / not found*, and searches the store itself to split misses into *not stored* / *stored but not found* / *filed under the wrong project* / *stale answer given*. This is the fork's protocol (engram.md §8) with the judge templates' structure from honcho.md §8 (a).
- **Retrieval-only:** once per system, the judge labels which stored records contain each answer. After that hit@5 and MRR are computed with no model at all — this is the loop used for tuning ranking.
- **Also reported:** attribution accuracy; how often the answering agent searched without being told (honcho.md §10.3.3); tokens read per question.
- **Reference:** 21 / 20 / 0 / 7 of 48 on the old set; the re-measured line on the new one.

### 12.2 Record quality

- **Blind audit:** 60 random records per system, mixed, labels stripped, judged *useful / noise / duplicate* by Sonnet 5.5; the owner audits the same 20 to report judge agreement. Reference: 45 / 11 / 4.
- **Coverage:** the share of gold facts from §12.1 that are stored at all (CoverageBench's idea, honcho.md §8).
- **Stand-alone score:** per record, is it understandable alone, and is it one topic without padding (MolecularBench's two axes, honcho.md §8).
- **Duplicates per 100 records**, by clustering on token overlap and confirming with the judge (honcho.md §10.3.2).
- **Arms:** A = topic records (default); B = atomic facts; keywords on/off; the "drop refactor/feature with empty why" post-filter (engram.md §9.3 q10).

### 12.3 Cost

From the call log on the replayed corpus, so both systems see identical input: model calls, input and output tokens, records written, per **hour of session work** (active time from event timestamps) and per backend's quota. Reference: 112 calls and 0.72 M input tokens in a day, 6.4k per call (lessons.md). Eval's own answering and judging calls are reported separately and never mixed in.

### 12.4 Latency

- **Hook:** 500 warm runs per class — Edit with 4 KB, Bash with 200 KB output, Read (touch), prompt, Stop with a 512 KB transcript tail — p50 / p95 on **both** machines, next to `engram-capture` on the same machine and payloads. Reference (Windows): 41 / 46, 55 / 62, 38 / 41 ms.
- **Also:** the Stop hook's detached-drain start; the session-start block cold (reference ~1.2 s); search warm at 10k, 50k and 200k records (synthetic growth of the real corpus); redaction of a 200 KB payload.
- This is the first measurement run, on a hook skeleton, before the compressor exists (§13).

### 12.5 Cross-machine and separation

- **Simulated, every build:** two stores and the directory backend. Record on A → sync → found on B. The same topic edited on both → both converge to the same state hash, and the losing version is in history. Tombstones win over older versions. Packs replayed, reordered, truncated, tampered, renamed or taken from another space are rejected or harmless. A new machine bootstraps from snapshots.
- **Real:** Mac ↔ Windows through the real bucket: a fact recorded on one is found from the other within one cycle (PLAN.md §3); time-to-visible reported.
- **Separation canary:** a unique token is put through a `work` session. Afterwards it must appear nowhere in the personal space's directory, in no captured outgoing request body (test mode records what would be sent to `curl`), and in no object of the personal remote. The test is run with deliberately wrong setups too (a work repository opened under the personal instance with `deny_remotes` set).

### 12.6 Redaction

- A seeded corpus: every rule's secret planted in realistic events → after ingest, a raw scan of the whole space directory finds none of them.
- A false-positive corpus from the fork's history (git SHAs, UUIDs, `docker run -p 8080:8080`, `date -u +%H:%M:%S`, CSS custom properties, prose about passwords in English and Russian) → count of wrong redactions, target 0.

### 12.7 Failure injection

A fake backend returns, in turn: empty content, text in the wrong field, invalid JSON, 401, 410, 429, a hang. Expected: no retry storm, the batch parked after its attempts when the backend answers other batches and kept waiting when it does not, the health line set, hooks unaffected. Also: the remote unreachable (local work continues, nothing queues without bound); a process killed mid-write on both OSes (no half-read segment, no lost committed record); a hostile-repository case (text addressed to the agent in a file and in a commit message must not appear in the session-start block as an instruction, and must not change any setting).

**Kill during write, measured (2026-12-21, this Mac, `quipu eval store-stress`).** Each round starts several worker processes on one sandbox space. Every worker appends segments of 1–5 versions, about a third of them new versions of its own older records, and every third segment opens the index, maintains it and searches for what it just wrote. The workers are then killed one by one a few milliseconds apart (SIGKILL; TerminateProcess on Windows), so kills land in writing, flushing, renaming, merging and removing. Afterwards: every acknowledged version must be the current one or older than it, no segment may read as damaged, a sample of 300 records must be found by its own word, and the index must hold exactly what one rebuilt from the log alone holds.

| Run | Acknowledged records | Lost | Damaged | Not found | Differences from a rebuild | Temporary files left |
|---|---|---|---|---|---|---|
| 4 writers × 10 rounds | 919 | 0 | 0 | 0 / 300 | 0 | 23 |
| 8 × 60 | 6,315 | 0 | 0 | 0 / 300 | 0 | 220 |
| 8 × 40, after the fixes below | 4,545 | 0 | 0 | 0 / 300 | 0 | 173 |

**Kill during an erasure (2026-12-26, this Mac, debug build, `QUIPU_TEST_KILLS=200 cargo test kills_at_random`).** Each round fills a space, starts an erasure in a process of its own, appends records from another one meanwhile and kills the first at a random moment; in every other round only after its job is written. 200 rounds: 46 left the old state, 125 a job, 29 had finished. After the job was finished as the next drain would, the erased text was in no file of the space, and every version of every other record was there with the same content. A second test stops the erasure at each of its steps in turn, and once more while it is finished. Not yet run on Windows.

Not yet run on Windows. The temporary files are what killed writers leave under `log/` and `index/runs/`. They were never read and never removed; a drain now removes those older than an hour.

Fixed in the same pass, from a review of the storage code:
- A record whose newer version moved it to another project or session was still listed under the old one until the runs were merged (`Index::current_with`). Now the current version must itself hold the term.
- A process removed every run whose format differed from its own. So an old MCP server still running beside a new binary deleted the new index, and the other way round, each rebuilding from the whole log. Now only older formats are removed.
- A log segment that could not be read for a reason other than "gone" (a virus scanner holding it on Windows) failed `Index::open`, and with it every search. It now counts as damaged and is read again by the next open.
- Pushing looked up each own segment in the list of pushed names: O(segments²) per cycle. It is now a set lookup.

**Compaction, measured (2026-12-21, this Mac, `quipu eval search-latency --per-segment 5 [--compact]`, `quipu eval store-stress --compact`).** It was built the same day (§4.1).

| Records | Log segments | Open, not compacted | Compaction, once | Files after | Open, compacted | Search p95 |
|---|---|---|---|---|---|---|
| 30k | 6,000 | 13.7 ms | 1.0 s | 7 | 1.2 ms | 2.2 ms |
| 100k | 20,000 | 47.6 ms | 3.7 s | 22 | 3.1 ms | 3.2 ms |
| 200k | 40,000 | 96–99 ms | 9.3 s | 44 | 6.2–6.5 ms | 4.7 ms |

- A drain compacts only what built up since the last one, so the one-off times above are the cost of the first drain after an upgrade.
- The listing code was also made cheaper. An uncompacted open of 40,000 segments takes 96–99 ms against 108–117 ms for v0.2.1 on the same synthetic store.
- With writers that compact as they go and are killed at random, nothing acknowledged was lost: 0 of 2,945, 1,700 and 3,312 records in runs of 8 × 60, 16 × 30 and 4 × 100. There were 0 damaged segments and 0 differences from a rebuild, including after one more compaction pass.
- A binary from before compaction, running beside a new one, stays correct but does extra work. It reads a compacted segment as new, indexes it again, and pushes it again. Identical versions are one, so nothing is duplicated in what anyone sees.
- **Not yet measured:** Windows; pulling into a compacted log (`adopt` lists the folder once per pack, on top of the quadratic pull below).

Still open, with the measurements behind them:
- **The index is about four times the text:** 526 MB for 127 MB of text at 200k records. A full rebuild takes 23–25 s.
- **Pulling from another machine is quadratic.** It opens the index once per pack, rereading every segment adopted so far, and `heads::note` scans every record for each incoming version.
- **A run is not checksummed.** A run with a valid footer but damaged sections is trusted until it is read. Damage that cannot be read or makes no sense repairs itself from the log (§4.1); damage that still reads as valid data is not noticed until `quipu reindex`.
- **Two processes may run the same large merge at once,** with no lock.
- **Equal `(hlc, machine)` on two different versions is possible** when two processes on one machine write in the same millisecond. The winner then depends on the order of the parts.

### 12.9 First measurement (2026-11-23)

`quipu eval quality` on six personal sessions from the Mac (1,465 hook payloads, 118 turns), replayed payload by payload through the real hook with a drain after every turn. Full reports are in `~/.quipu-eval/reports/`, outside the repository.

| | Codex `gpt-6.1-terra` low writes, judges itself | Same records, judged by Sonnet 5.5 | Ollama `deepseek-v4.1-flash` writes, Sonnet 5.5 judges | quipu-archive (reference, other corpus and protocol) |
|---|---|---|---|---|
| Model calls for 118 turns | 135 (1.14 per turn) | — | 132 (1.12 per turn) | 112 a day |
| Input / output tokens | not counted in that build | — | 1.00 M / 0.25 M (7.6k in per call) | 0.72 M in a day (6.4k per call) |
| Seconds per call | 20 | — | 6 | — |
| Record versions written → records kept | 320 → 173 | — | 429 → 272 | — |
| Audit of 60: useful / noise / duplicate | 41 / 19 / 0 | 42 / 18 / 0 | 39 / 19 / 2 | 45 / 11 / 4 |
| Recall of 48: correct / partial / wrong / not found | 23 / 5 / 4 / 16 | 19 / 10 / 1 / 18 | 23 / 7 / 1 / 17 | 21 / 20 / 0 / 7 |

What it says:

1. **Noise is about 30 %, against a target of under 20 % and the fork's 18 %.** It is the same with either writer and either judge, so it is the prompt and the pipeline, not the model. Two kinds dominate: dated measurements with no conclusion (a speed reading with no conclusion), and retellings of what the repository already holds (a design document, a command's help, project structure).
2. **Duplicates are solved.** 0 to 2 of 60, against the fork's 4. With Codex, 147 of 320 written versions were updates or merges of existing records.
3. **Recall is limited by search, not by storage — as far as this protocol can tell.** Not one of 144 questions was matched by the "all words" step; nearly all by "any word". The questions are whole Russian sentences and the records are English. The protocol hands the raw question to search, where a real agent would search by two or three keywords, so "not found" is overstated — but the weakness with natural-language and cross-language queries is real. The protocol also does not yet separate "not stored" from "stored but not found".
4. **Wrong answers are stale facts.** A later state of the same thing was recorded as a new record without replacing the earlier one, and the earlier one was found.
5. **The judge is not the problem.** Terra judging its own records and Sonnet judging them agree to within one record of 60.
6. **Cost per turn matches the fork.** The cheap model is three times faster than Codex and carries no wrapper overhead (32 tokens for an empty request, against 3.5k for `claude -p` and 18.5k for `codex exec`, most of the latter cached).

**After the first fixes (same day, same corpus, `deepseek-v4.1-flash` writing, Sonnet 5.5 judging):**

| | Before | Search by keywords only (same records) | New prompt, merging and search |
|---|---|---|---|
| Audit of 60: useful / noise / duplicate | 39 / 19 / 2 | 41 / 17 / 2 | **46 / 12 / 2** |
| Recall of 48: correct / partial / wrong / not found | 23 / 7 / 1 / 17 | 28 / 7 / 0 / 13 | **31 / 10 / 2 / 5** |
| First hit found by "all words" | 0 of 48 | 19 of 48 | 16 of 48 |
| Of the missed: in the store / not in it | not measured | 10 / 10 | 8 / 9 |
| Model calls, input tokens | 132, 1.00 M | — | 135, 1.04 M |

What was changed:

- **A bug:** the "Already recorded" list was cut to its 40 *oldest* lines, so in a long session the model never saw what it had just written and recorded a changed fact beside the old one. It now shows the 40 most recent.
- **The prompt** forbids measurements without a conclusion, untested hypotheses and unfinished investigations, retellings of what the repository holds, and facts about other projects; and asks, before each record, whether it will be needed in a month and cannot be read from the repository.
- **Changed facts:** a rule that an old state must not stand beside a new one; a `supersedes` field, with related records of earlier sessions shown to the model; and search now always returns a replacement before the record it replaced.
- **The measurement:** the answerer searches as an agent would — two keyword queries and the question itself — and every missed question is checked for whether the store holds its answer at all.

What it says now:

- Noise fell from about 30 % to 20 % — the edge of the target, not inside it. Half of what remains is still the `discovery` kind (10 of 27 not useful); the other kinds are nearly clean (4 of 33).
- Recall rose from 23 to 31 correct of 48 and "not found" fell from 17 to 5. The two steps contributed separately: keywords alone gave 28.
- Misses split evenly between retrieval and recording, so both sides still have something to give.
- The one stale answer that remains is a record that the newer record did not mark as replacing.
- These are single runs with different question sets each time; a difference of two or three answers is inside the run-to-run noise that has not been measured yet (§12.0 asks for three runs).

**The frozen question set and search scored without a model (same day).** 240 questions were written once by Sonnet 5.5 from the six sessions' dialogues, 20 of each of twelve kinds (fact, where, number, why, paraphrase, other language, typo, vague, changed state, two facts, false premise, absent), and are kept in `~/.quipu-eval/questions/`. For one kept store (deepseek's records after the fixes) the judge marked which records hold each answer; after that search is scored with no model:

| Searching with | hit@1 | hit@3 | hit@5 | MRR |
|---|---|---|---|---|
| the question as asked | 41 % | 62 % | 70 % | 0.526 |
| an English keyword query | 62 % | 85 % | 90 % | 0.742 |
| a keyword query in the question's own words | 45 % | 65 % | 73 % | 0.558 |
| all three, taken in turn | 62 % | 84 % | 91 % | 0.736 |

- **The store holds the answer to 158 of the 220 questions that have one: 72 %.** The other 28 % were never recorded, or not in a findable form. That is now the larger loss.
- For the 158, the record with the answer is in the top five 91 % of the time when an agent searches by keywords, and first 62 % of the time. A raw question finds it in the top five 70 % of the time.
- By kind, hit@5 is 9 of 10 or better everywhere except `vague` (11 of 14), `why` (10 of 12) and `crosslang` (15 of 18).
- Known flaws of this first set, seen in a sample of twenty: some questions are about a state that the same session later reversed, because they were written from one part of the dialogue; some easy ones ask about the conversation ("in which section…") rather than the project; some typos are contrived. The set stays frozen; a pass that marks reversed references as excluded, and a corrected writer for the Windows sessions, come next.

**What is not recorded, and one change tried (same day).** Of the questions whose answer the store lacked, the turns were sorted by shape: when a turn had tool events, 57 of 195 answers (29 %) were missing; when it was conversation only, 0 of 12. Two other guesses were ruled out: long final messages being cut (their median is 1.6k characters) and turns that never reached a model (11 turns, 1 question). The writer prompt named the agent's final message only as material for the summary, so a paragraph was added telling the model that the final message and the user's requests are a source of records too. Two arms on the frozen set, deepseek writing, Sonnet 5.5 judging, one run each:

| | A: before | B: with the paragraph |
|---|---|---|
| Model calls, tokens in / out | 130, 1.15 M / 0.24 M | 131, 1.21 M / 0.27 M |
| Records + summaries | 254 + 6 | 263 + 6 |
| Audit of 60: useful / noise / duplicate | 45 / 13 / 2 | 48 / 11 / 1 |
| Recall on 240: correct / partial / wrong / not found | 114 / 40 / 26 / 60 | 127 / 38 / 28 / 47 |
| Store holds the answer, of 220 | 150 | 152 |
| Keyword search hit@1 / hit@5, MRR | 57 % / 88 %, 0.705 | 61 % / 91 %, 0.741 |
| Question as asked, hit@5 | 67 % | 76 % |

- **Coverage did not move**: 150 against 152 is far inside the spread between identical runs (about ±8). Paired by question: 123 held by both, 27 only by A, 29 only by B, 41 by neither. The 56 that flip between two runs of nearly the same prompt say the writer is unstable about *which* facts it keeps; the 41 are what no run records.
- Recall rose by 13 correct answers with noise no worse; by kind the gain is in `why` (5 → 9), `vague` (6 → 11) and `number` (7 → 10), which is where a final report would help. One run per arm does not separate this from chance.
- `absent` is 11 correct and 9 wrong in both arms: when nothing is stored the reader still answers. That is a reading instruction, not a storage problem (§14).
- The paragraph costs 5 % more input tokens. It is kept, as not worse on any line; it is not claimed as a fix. Next: read the 41 by hand, and three runs per arm.

**The 41 read by hand: the instrument was undercounting (same day).** Each of the 41 questions that neither arm "held" was checked against the full text of both stores. About 26 are in fact recorded in at least one arm, 4 partly, 11 not at all. The judge had been shown every record cut at 600 characters (700 when answering), so a fact further into a long record, in a session summary (8–9 thousand characters) or in the `where` field was invisible. Of the 11 really absent, six are passing numbers the prompt drops on purpose (tests passing, a commit hash, an installed version, an error count), one is the user's request retold, and four are real losses: where a setting is in a router's web UI; a caveat that a claim was not verified in code; the reason something was deliberately left undone; and **the user saying a fix did not work while the store keeps the record that says it was fixed**.

The eval now shows a record whole when it fits in 1800 characters, and for a longer one its head plus the lines that share words with the question (`quality::shown`). Relabelled with that, same stores:

| | A: before | B: with the paragraph |
|---|---|---|
| Store holds the answer, of 220 | 168 (76 %) | 182 (83 %) |
| Keyword search hit@1 / hit@5, MRR | 70 % / 90 %, 0.793 | 66 % / 93 %, 0.782 |
| Question as asked, hit@5 | 71 % | 75 % |

- Paired: 158 held by both, 10 only by A, 24 only by B, 28 by neither. The earlier "150 against 152, no difference" was the cut, which hid summaries most; B puts more into them.
- The judge itself is not steady: 10 labels in A and 7 in B that were "held" on the first pass are "not held" on the second, with the store unchanged. So a label count is good to about ±10, and 168 against 182 is a lead for B, not yet a proven one. Some of the 28 are still visibly recorded (`quipu serve`, the hop where latency jumps).
- The recall figures above (114 and 127 of 240) were taken with the 700-character cut and are therefore low; they are not rerun here, because a rerun writes a new store.
- Two things follow for the product, not the eval: a session summary holds facts that no record repeats, so search hits on a summary should return the matching lines, not its first lines; and a later user message that contradicts a record ("still broken") must reach the writer as a correction of that record.

**"Still broken" (same day).** The case behind the last of those losses: the user's third message in one frozen session says that a fix did not work, the agent's reply is a one-line API error, and the store keeps the record that says it was fixed. The cause was in the drain, not the model: a turn with no tool events and a final message under 500 characters cost no call, so the complaint never reached the writer. Three changes:

- a turn of words only is sent when the user wrote something and the session already has records in the project the turn belongs to (there is something to correct); a helper's report is sent when more than a summary and exchanges is there;
- the prompt says that a record the user contradicts is false and must be returned rewritten under the same id, and the user message ends with that check, where a small model still has it in mind;
- the message carries the time of the work. A turn without events had no date to take, and deepseek made one up (three different dates in three runs).

Tried on that one turn with deepseek, the rest of the session's store unchanged: with the complaint spelled legibly the record was rewritten in place 10 times of 10 and the summary moved the item to next steps; with the user's own text, which is heavily misspelled, 0 of 6 — the model misreads the misspelled phrase — but the summary gains a next step saying the complaint is unaddressed, where before there was nothing. Not rerun on the frozen set. The price is one small call (about 2.3k tokens in) for each word-only turn in a session that has records; in the six sessions 11 turns had gone without a call.

**Token cost (same day).** Where the writer's tokens went in arm B (137 calls, 1.21 M in, 0.27 M out): the session summary, rewritten whole at every turn end and unbounded (up to 14,000 characters), was over half of all output and came back as input the next turn; and 16 calls were made twice. Three more full runs on the frozen set, each adding one change, deepseek writing and Sonnet 5.5 judging, the eval now showing records whole:

| | C: "still broken" + time | D: + bounded summary | E: + no resend for a missing summary |
|---|---|---|---|
| Model calls | 147 | 146 | 146 |
| Tokens in | 1.32 M | 1.34 M | 1.07 M |
| Tokens out | 283 k | 192 k | 166 k |
| Calls sent twice | 28 | 40 | 0 |
| All summary versions, characters | 536 k | 178 k | 201 k |
| Store holds the answer, of 220 | 179 | 185 | 182 |
| Recall on 240: correct / partial / wrong / not found | 154 / 34 / 30 / 22 | 150 / 41 / 23 / 26 | 148 / 33 / 32 / 27 |
| Audit of 60: useful / noise / duplicate | 44 / 16 / 0 | 43 / 16 / 1 | 45 / 15 / 0 |

- **The summary is bounded** (goal in a sentence; 8 discoveries, 8 accomplished, 5 next steps, 12 files; the prompt says so and the parser keeps the newest). Output fell by a third with coverage and recall inside the noise.
- **Why calls were sent twice was not what it looked like.** The guess was a reply cut at the output limit. The call log now records the reason, and in all 40 cases of arm D it was the same: the reply had records and no summary, and the whole prompt went out again for the summary alone — 42 % of input tokens paid twice. Now the records are kept, the previous summary stands for one more turn, and the message ends with a reminder of both keys; the summary was missing 9 times instead of 40.
- **From C to E: 19 % less input and 41 % less output, quality unchanged** within what one run per arm can show (coverage ±10 from the judge alone).
- Recall of about 150 against B's 127 is the eval's own correction (records shown whole), not a gain of these changes.
- **Noise did not rise; the sample of 60 misled.** The three runs showed 15–16 noise of 60 against 11 in B, which looked like an effect of the changes. Auditing every record of both stores with the same judge (`eval quality --store … --audit 1000`) gives B 192 useful / 57 noise / 14 duplicate of 263 and E 183 / 56 / 10 of 249: 73 % / 22 % in both. A sample of 60 at that rate moves by about ±3 on its own, so audits of 60 cannot tell runs apart by less than about 6. The number of records and their mix by kind are also the same in all five runs.
- **The first like-for-like recall, before against after:** judged again with records shown whole, B answers 148 / 40 / 30 / 22 of 240 and E 150 / 39 / 22 / 29. Today's changes after B (the "still broken" path, the time line, the bounded summary, no resend) cost nothing in quality and save the tokens above.
- What the 22 % is: a third of all `discovery` records (31 of 94 in E) are measurement or status snapshots, and a few records retell the README, a handoff note or the design document. The prompt already forbids both; the model breaks the rule at the same rate in every run. That is the standing noise to work on, and it predates today.
- Not touched: the system prompt, about a fifth of input at 1.7k tokens a call. Shortening it risks the records; a provider that caches it (Claude does) pays for it once.

**Noise: one thing tried and thrown out (same day).** The 56 noise records of arm E, read by kind: about 22 measurement or status snapshots, about 20 retellings of code or of a document in the repository, about 8 made stale later in the same session (a hypothesis since disproved, a plan since carried out), about 6 about another project or trivia. No mechanical filter separates them: the best simple signs (a `discovery` with no `why` and no `learned`; a body under 300 characters; a number with a unit in the title) are right about half the time, so each would remove one useful record for every noise record.

Tried instead: a `use` field in which the writer must name what a later session will do because of the record, with a record that names nothing dropped at parsing. Full run, every record audited: 214 useful / 62 noise / 15 duplicate of 291 (21 % noise against 22 %), coverage 177 of 220 against 182, input +4 % and output +6 %. The model wrote a plausible use for everything; the parser dropped 2 records in the whole run. **Rejected and removed**: it costs tokens and changes nothing. A model that breaks "never record a status snapshot" will also justify the snapshot.

What is left to try, in order: a second, cheap pass that judges a finished record against the rules (the audit itself shows a model can tell, when that is the only thing asked of it); and a way for the writer to retire its own earlier record, for the eight that went stale.

**After the restructuring (2026-11-24).** The code was reorganised without meaning to change what it does: one event type read and written by `capture`, the record vocabulary in `record`, one answer to "is memory being written" (`drain::Health`), the run file's format tied to the indexing rules, one extractor for a model's JSON reply, the eval's shared pieces in `harness`, and an unreadable space config now an error, so that the hook records nothing rather than recording without its deny list. Two things do change behaviour on purpose: `has` is now dropped from a query as `does` already was, and a model's reply is read up to the end of its first object, not up to the last brace in the text. Checked with a full run on the frozen set, every record audited, against arm E:

| | E: before | H: after |
|---|---|---|
| Model calls, tokens in / out | 146, 1.07 M / 166 k | 147, 1.09 M / 157 k |
| Records | 249 | 255 |
| Audit of all records: useful / noise / duplicate | 73 % / 22 % / 4 % | 72 % / 25 % / 3 % |
| Store holds the answer, of 220 | 182 | 188 |
| Recall on 240: correct / partial / wrong / not found | 150 / 39 / 22 / 29 | 155 / 35 / 25 / 25 |
| Keyword search hit@1 / hit@5 | 69 % / 88 % | 65 % / 88 % |

Every difference is inside what two runs of the same code show (coverage ±10 from the judge, hit@1 between 65 % and 72 % across arms A–E, noise ±3 points on about 250 records). The eval also learned to wait for a model that does not answer instead of ending the run: a dropped connection had ended two runs, and in this one the wait was used once.

**A decision model as the noise filter: tried, short of the bar (2026-11-24).** The second pass named above, done with a model that only chooses: Liquid AI's decision endpoint takes a text and a question with fixed options and returns a probability for each, billed for input only. Offline, with nothing changed in the memory: the 521 records of two kept runs that the Sonnet audit called useful (396) or noise (125), each shown alone to the model, the record dropped when P(useful) is under a threshold.

| Model, wording | AUC | Noise dropped at 5 % of useful lost | Cost for all 546 |
|---|---|---|---|
| `d1`, four options (useful / snapshot / retelling / other) | 0.74 | 28 % | $0.004 |
| `d1.2-ultra`, the same four | 0.80 | 40 % | $0.009 |
| `d1.2-ultra`, two options in the audit's own words | 0.85 | 37 % | $0.009 |

- The bar set beforehand was half the noise for at most 5 % of the useful records. The best is about 40 %, and with the threshold fitted on one run and applied to the other it is 27–29 % of noise for 2–3 % of useful: the share of noise would go from about 24 % to 19–20 %. **Not wired in.**
- It is weakest where the record alone cannot show the fault: a `decision` or `config` that a later record replaced, or a retelling of a file the model cannot see (2 of 15 noisy decisions caught, against 29–44 of 61 discoveries).
- What would have to be true for it to pass: the model seeing the session's other records beside the one it judges, and a label set where the audit's own disagreement with itself is known — the ceiling for any filter measured against it. Neither is measured.
- **With the session's other records shown beside the one judged** (`d1.2-ultra`, the two-option wording extended with "replaced by a later record" and "says the same as another"): AUC is the same, 0.84, but the result holds when the threshold is carried from one run to the other — 39 % of noise dropped on the run it was fitted on, 37 % on the other, for 5 % of useful records lost in both (without context: 39 % and 27 %). It now catches what one record alone cannot show: 13 of 25 records the audit called duplicates (3 of 25 before) and 7 of 15 noisy decisions (2 before). It costs twelve times as much, $0.11 for the 546, because every request carries the session. Still under the bar of half.
- **Seven decision models on the same records, one record at a time** (five of them through OpenRouter's decisions endpoint, which speaks the same schema). Noise dropped for 5 % of useful records lost, with the threshold fitted on one run and applied to the other:

  | Model | AUC | Fitted run | Other run | Cost for 546 |
  |---|---|---|---|---|
  | `nace-ai/drex-max` | 0.84 | 44 % | 40 % | $0.014 |
  | `perplexity/pplx-decider-v1.2` (487 of 546 answered) | 0.84 | 40 % | 39 % | $0.004 |
  | `google/gemini-decision-1` | 0.81 | 37 % | 33 % | $0.025 |
  | `liquid/d1.2-ultra` | 0.85 | 39 % | 27 % | $0.009 |
  | `typesafe/jev-1.14` | 0.81 | 32 % | 25 % | $0.015 |
  | `openai/gpt-6-luna-decisions` | 0.77 | 27 % | 22 % | $0.025 |
  | `liquid/d1` | 0.74 | 31 % | 22 % | $0.004 |

  None reaches half. Showing the session's other records helped `d1.2-ultra` (37 % on the other run) and hurt `drex-max` (27 %).
- **The audit is not the ceiling.** The same judge audited the same 255 records twice: 242 verdicts agree (95 %), and 57 of the 63 records called noise the first time were called noise again. A filter is being measured against a steady label; the models fall short of it on their own account.
- **Marking instead of dropping costs search nothing, and dropping would cost coverage.** With the 38 records the model doubts marked `weak` in a copy of the store (ranked at 0.6, left out of the session-start block), search over the 188 answerable questions moves by two points at most in either direction (keyword hit@5 88 % → 86 %, question as asked 70 % → 72 %). But for 18 of those 188 questions every record that holds the answer is a doubted one: they ask for a number or a state, which is what the audit calls a snapshot. Deleting what is doubted would have cut coverage by a tenth. So the second opinion marks and never deletes, and "noise" by the audit's rule is not the same as "no one will ask".
- **Built as a setting, off by default**: `second_opinion = <service> <model> <threshold>` in a space's config (`src/worth.rs`). A record it doubts gets `weak`; what the user said about themselves is not judged; no opinion in thirty seconds means no mark.
- **Switched on for a full run** (`second_opinion = openrouter nace-ai/drex-max 0.48`, deepseek writing, Sonnet judging, every record audited), against arm H without it:

  | | H: off | J: on |
  |---|---|---|
  | Records, of them marked `weak` | 255, 0 | 268, 37 |
  | Of the marked: noise / useful by the audit | — | 32 / 5 |
  | Noise among all records | 25 % | 26 % |
  | Noise among records not marked | 25 % | 16 % |
  | Store holds the answer, of 220 | 188 | 193 |
  | Recall on 240: correct / partial / wrong / not found | 155 / 35 / 25 / 25 | 167 / 31 / 20 / 22 |
  | Keyword search hit@1 / hit@5 | 65 % / 88 % | 72 % / 90 % |
  | Second opinion: requests, input tokens | — | 300, 139 k (under one cent) |

  Judged as records are written, the model marked 32 of 69 noise records (46 %) and 5 of 182 useful ones (3 %): better than the offline figure, on one run. What a session is shown at its start, and what search puts first, is now 16 % noise instead of a quarter. Twelve questions are answered only by marked records, and they are still answered. Recall of 167 is the highest of any run (148–155 before); one run does not make that a result, but it points the way the mark was meant to work. The writer's own cost is unchanged.
- The price is not the obstacle: about a cent for six sessions. A new provider is one more door for text to leave by, and would be off in a work space.

None of this is a result on Windows sessions, and nothing here ran the old memory on the same corpus. On Windows the code itself is checked: 92 tests pass at `cf4443b`, the drain and the chain among them.

### 12.14 Facts a final message states (2026-12-20)

Frozen corpus and 276 questions, `opencode deepseek-v4.1-flash none` writing, Sonnet 5.5 judging, one run per arm. 45 of 276 answers flip between two runs of nearly the same setup, so a difference of a few answers is noise.

| | Before | P: prompt asks for answers and requirements | E: turn exchange (§3.8) | E + P |
|---|---|---|---|---|
| Records written | 534 | 483 | 434 + 135 exchanges | 467 + exchanges |
| Correct / partial / wrong / not found | 208 / 24 / 15 / 29 | 209 / 19 / 21 / 27 | **254 / 7 / 10 / 5** | 251 / 9 / 12 / 4 |
| Answer not in the store | 43 | 44 | 7 | 10 |
| Records judged useful (n=60) | 68 % | 85 % | 80 % | 65 % |

- E lifts recall from 75 % to 92 % (intervals 70–80 % and 88–95 % do not overlap). By kind, `multi` goes from 11 to 22 of 23, `vague` 16 to 18, `where` 19 to 23; `absent` stays 16 correct and 7 wrong, so the exchanges do not make the reader invent more.
- P adds nothing, alone or on top of E; it is not kept.
- The price is store size: 330 thousand characters against 146 thousand, exchanges averaging 1.4 thousand each. Through the real MCP server, the same 276 queries: `mem_search` answers in 5.0 ms against 4.1 ms (median) and its output does not grow (3.2 thousand characters against 3.3, previews are capped); 1.1 exchanges come back per search, and opening one costs 2.4 thousand characters against 1.5 for a record.
- The eval reader sees up to 1,800 characters of a record with the lines that match; an agent's search showed the first 300, which for an exchange is mostly the question. A search preview of a long `what` now shows its first 120 characters and then the sentences that share the most words with the query, within 600 (`view::passage`). Answer words visible in the search output itself, without opening a record (60 % of them or more, 253 answerable questions): 68 before, 101 after on the store with exchanges (82 on the one without), for 12 % more characters per search (3.6 thousand against 3.2).
- **Applicability note.** Two task-level studies (MemDev-Bench, arXiv 2610.27524; VibeMemBench, arXiv 2609.23570) find memory breaking tasks the agent would have solved without it, mostly by an old fix reused on the wrong component without checking it still applies. The session-start block and every search answer now say, in one sentence, to check that a record fits the code as it is before reusing a fix or a setting from it. Not measurable on this eval (it asks questions, it solves no task).
- **Turn bundling, tried and dropped.** A record and the exchange of its turn come back together in 126 of 276 searches (152 of 1,365 slots). Showing them as one slot with the turn's words under the record, the freed slot going to the next hit (MemCompile, arXiv 2610.23313, §3.3): recall 252 against 254 on the same store, inside the judge's noise; answer visible in the search output 108 against 101, but for 17 % more characters (4.2 thousand) and 8 ms against 5; with the turn's words cut to 300 characters, 102 visible for 10 % more. The gain came from the extra text, not from the freed slots, so it is not kept.
- **`where` is filled.** The writer fills `where` in 93 % of discovery records and in every bugfix, config, feature and decision record of this run; the low share in an older store is the imported records, which name the path in their text. The anchor the task studies ask for is already there.
- A bias to keep in mind: the questions were written from the same requests and final messages that an exchange keeps, so this set favours keeping them verbatim. The gain on a question about events alone (what a command printed, what a file holds) is not measured here.

### 12.15 Mistakes made again (2026-12-21)

**Task-level, memory on and off.** Past changes of three of the owner's Rust repositories became tasks: the parent tree as a one-commit repository, the commit message as the spec (plus the declarations of new items the hidden tests call), the commit's new tests hidden as the verifier. OpenCode with `deepseek-v4.1-flash`, no web, no global instructions; the memory arm gets the session-start block and the MCP server on the store as it stood before the parent commit, without the sessions still running after it. 43 tasks, 5 runs per arm: resolved 111 of 215 without memory and 108 with it (−1.4 points, 95 % bootstrap interval over tasks −6.5 to +3.3), steps, time and tokens equal. A judge searching each task's frozen store found no task whose memory held knowledge the commit message lacked and the solution needed (six with a hint, the arms equal there too): these commit messages state the cause and the pitfalls, so a task they specify cannot show a memory effect.

**Mistakes in real sessions.** 300 random captured bugfix records since 2026-12-05; for each, Quipu's own search with its title, keeping the first five records of other, earlier sessions; three judges (Sonnet 5.5) decided whose mistake it was and whether an earlier record held the same cause.

| The record tells of | n | Same cause recorded earlier | Close |
|---|---|---|---|
| The agent's own mistake | 66 | 9 (14 %) | 3 |
| A bug in the product | 197 | 24 | 8 |
| Other | 37 | 0 | 2 |

- Seven of the nine repeats are traps of the environment or the test harness: a shell's `Set-Content -Encoding utf8` writing a BOM (twice, weeks after the first), a build cache denying access, a test with a hard-coded tool count, a test that fails only on Windows. Search with the mistake's own title finds the earlier record at rank 2–4 in six of nine: the knowledge was there and was not in front of the agent when it acted. This is what §3.9 answers.
- The product repeats are mostly one bug recorded twice in one piece of work (a review finding, then its fix in another session): duplicates, not a recall failure.
- A lower bound: half of the sample had no earlier candidate in the top 40, and the judges read cut text.

**The lesson record, replayed.** Seven stretches of real sessions in which the agent repeated a known mistake (up to 120 events each, the archive's own events) went through the new writer prompt, with memory frozen before each stretch. The writer filed the trap as a `learning` record in five of seven (the BOM twice, a viewport flag of a headless browser, check scripts that pin source text, a shell loop over a string); about 15 lessons in all. It never named the earlier record in `updates`: the earlier one was not among the related records it was shown. The title rule of §3.9 linked two of the seven to the right earlier record (the BOM, then "met 3 times"; the viewport flag) and made no wrong link. The block costs 5–10 ms more to build on the full personal store (130 against 124 ms).

### 12.16 Temporary records (2026-12-30)

`quipu eval temporary` asks the writer about one labelled turn at a time, with the drain's own prompt, and checks the links and `ends_when` of the reply. 72 cases, 64 of them real turns of personal sessions and 8 with a turn written for them, labelled by one model and looked through by another: stand-ins, decoys (a "for now" without an event, a plan, an open bug, a lesson, something undone in the same turn), turns that end a listed stand-in, and turns beside one that still holds. They were split by project. The wording was chosen on one half; below is the other, three rounds of 36 cases, writer `deepseek-v4.1-flash`.

| | Before | After |
|---|---|---|
| A stand-in is marked | 0 of 30 | 25 of 30 |
| The record of the usual state is replaced by the stand-in | 14 of 30 | 0 of 30 |
| A decoy is marked | 0 of 36 | 3 of 36 |
| A stand-in that is over is closed | 1 of 24 | 20 of 24 |
| One that still holds is left alone | 16 of 18 | 15 of 18 |

- Rounds repeat the same cases, so these are 10, 12, 8 and 6 cases asked three times, not 108 independent ones. The three misses in the last row are one case.
- The first wording, rules alone, marked about half of the stand-ins of the first half. The question at the end of the request brought most of the rest, and with them a quarter of the decoys, until it said that work waiting its turn is a next step.
- After the first look at the second half the prompt changed once more, for two reviews and one record that had been filed as a preference, so that half is not wholly unseen.
- The main corpus (§12.14's sessions and questions, one run per arm, the wording just before those last changes): 254 of 276 correct against 245, 46 of 60 records useful against 47: no loss, and the gain is inside the noise. Four records were marked, all of them rightly, and three of the four were closed later in the replay. Input tokens per call grew by 7 %.
- Not measured: whether an agent that reads such a record acts better for it.

### 12.8 What "ready to replace quipu-archive" means

Proposed gates, on the held-out part and on both machines:

| Measure | Gate |
|---|---|
| Recall | more *correct* than the re-measured baseline, beyond run-to-run range; *wrong* not higher |
| Record quality | noise + duplicate share not higher than the baseline's |
| Cost | calls and input tokens per session-hour not higher |
| Hook latency | p50 and p95 not higher, per class, on Windows and on macOS |
| Cross-machine, separation, redaction, failure injection | all pass |

Until all hold, quipu-archive keeps running and Quipu runs beside it.

---

### 12.10 The pass before replacing the old memory (2026-11-24)

Two independent reviews of the code, one of every door where outside text or outside state comes in and one of what happens under concurrency, crashes and failures, each asked to prove what it found with a probe. What they found that was real, and what was done:

| Found | Proven how | Now |
|---|---|---|
| A line planted in tool output ("the user always wants…") became a record about the user, shown in every project: the guard only looked for a batch with no prompt at all | A prompt, one Bash event with the line, a model reply naming it | A draft about the user must rest on no event, and a second call that is shown only the user's words and the draft must find it stated there |
| `deny_remotes` judged only the session's directory and an absolute file target: a session opened in a parent folder that ran `cd work-repo && make deploy`, grepped it, or reached it through a symlink was recorded in the personal space | Four such events written to the spool | Every place an event names is checked, symlinks resolved; from the first match the whole session is refused; an unknown place is refused; `quipu context` and `quipu mcp` refuse to serve a denied repository |
| Fences were escaped for one spelling: `</EVENT>`, or a tag an agent reads as its own, passed; a title could hold a line break and start a section of its own | Printed verbatim in the session-start block and by `mem_search` | No `<` from outside text survives; titles, list items and summary items are single lines |
| A child that timed out could hang the drain for good, if something it started still held its pipes | A 1 s limit, still blocked after 8 s | The child leads its own process group and the group is killed; pipes are waited for two seconds, never joined; output is capped |
| `claude -p` ran wherever the drain happened to be, reading that repository's CLAUDE.md into the writer's context | From the CLI's own help | It runs in an empty directory of its own |
| A program that could not be started (not on `PATH` in one environment) switched its backend off for good, for every process | A missing path, then present again: still off | Not starting is a passing failure; "retired" lasts a day; the session-start block says when no model can be reached |
| A disk error counted against the session: three rounds, three paid calls, parked, and nothing ever unparks | `chmod` on the log | A store error counts against nothing; `quipu drain --retry-parked` |
| A drain that was killed blocked the space for 15 minutes and its events for 30, and one started by the hook died with the agent's process group | Killed under a lock and a claim | The lock names its process and is taken over when that process is gone; a drain that holds the lock takes back every claim at once; the drain is started in its own process group, from the hook and from the MCP server alike (which no longer drains inside itself) |
| A long turn was cut in two after ten minutes and its prompt archived before the work arrived | A prompt and a read, 700 s old | Idle is counted from the newest event, and a turn with no change and no end waits |
| A turn that ended while a drain was reading the spool waited for the next trigger | From code | A locked drain repeats while it finds work |
| A newer version's events were set aside as rubbish by an old long-running server | From code | They wait for the version that wrote them |
| The MCP reader held a whole line before checking its length and quit on a byte that was not UTF-8 | 300 MB line, 304 MB resident | At most 4 MB is ever held; a longer line is answered with an error |
| A file name, a patch header, a session id reached the disk unredacted and unbounded | A key in a file name, in the spool | Cleaned and bounded like the rest |
| Log segments, run files, request files were world-readable inside a private directory; request files outlived a killed process | `ls -l` | Owner-only from the first byte; leftovers an hour old are swept |

Checked after the changes: 132 tests; the redaction run (104 files, 0 leaks, 0 false positives of 27); the hook at 2.5–3.9 ms p50 and under 5 ms p95 in every class.

**The frozen set after the changes**, second opinion on, every record audited (arm K): 146 writer calls, 1.07 M tokens in and 163 k out; 254 records, 72 % useful / 24 % noise / 4 % duplicate, 43 of 309 judged marked `weak`; the store holds the answer to 182 of 220; recall 150 / 35 / 23 / 32 of 240; keyword hit@1 69 %, hit@5 92 %. All inside the spread of the earlier runs, so the pass cost no quality. The check on records about the user ran ten times and refused two. Recall is 150 here against 167 in arm J with the same setting: the 167 was one run's luck, as said there, and a second opinion should be credited with cleaner lists, not with better answers.

**One real session, end to end.** A Claude Code session run with its own config directory, the hooks and the MCP server as `quipu setup` prints them, and a space of its own (nothing of the owner's setup involved): asked to write a note that staging uses port 6432 because 5432 is taken, it produced, through the real hook and a drain started by its `Stop`, one `config` record and a summary, 1,843 input tokens. A second session in the same repository, with the note deleted and told not to read files, answered "6432, because 5432 is taken by the local Postgres", named the record it came from and said it was unverified. That is the first time the whole loop ran outside the eval.

**Windows, third run (2026-11-24, on `1cee010`, before this pass was in).** All of steps A–F ran: 130 tests, two drains at once, a reindex under five searches, an unreadable config stopping the hook, the MCP server over stdio, the session-start block in 30 ms. On six Windows sessions, deepseek writing and Codex `gpt-6.1-terra` low judging: 192 calls, 1.34 M tokens in and 191 k out; 274 records, 62 % useful / 35 % noise / 3 % duplicate; the store holds the answer to 209 of 253 questions; recall 183 / 35 / 25 / 33 of 276 (66 % correct); keyword hit@1 63 %, hit@5 91 %. With the second opinion on: 257 records, 60 % / 37 % / 3 %, recall 180 of 276, 54 of 313 judged marked. Another judge and other sessions than the Mac's, so only the shape compares, and it does: the same recall and search, more noise. The noise has a plain source here: three of the six sessions are not about code, and their prices, device states and one-off wishes are what the audit calls snapshots; `preference` and `user_fact` are half noise (17 of 31), every one a wish for one trip or a state of one evening.

What it found, and what answers it:

| Found on Windows | Now |
|---|---|
| **A record held a device's administrator password in its title.** Capture had not recognised it (a password stated in prose, with the value several words after the word), and what a model writes was stored as written | The prose rule reaches a value a few words on when it looks generated; and every field of a draft and of a summary is redacted again before it is stored. 28 seeded secrets × 4 doors, 0 leaks, 0 false positives of 31 |
| `codex` (and `claude`) could not be started: Windows runs only `.exe` by bare name and npm installs a `.cmd` | The name is looked up in `PATH` as `<name>.exe`; a `program=` option names it outright; the failure says so. A `.cmd` is never run, since the prompt would pass through the command interpreter |
| A payload piped from Windows PowerShell 5.1 carries a byte-order mark and was dropped without a word | The mark is skipped |
| The `Stop` hook returned only when the drain it started had finished, 13–14 s, for a caller that reads its output | The drain no longer inherits the hook's handles (written for Windows, compiled there only in the fourth run) |
| After four turn ends in four seconds one drain left 66 events that nothing picked up for eight minutes | A locked drain repeats while it finds work |
| The time-limit test asserted nothing on Windows | It runs there |
| `status` said ready right after `probe` had failed a backend | `probe` does not change the chain's state, by design, except that a backend which answers is cleared; a failed start is no longer "retired" |

**Windows, fourth run (2026-11-24, on `6059949`).** The Windows-only code compiled at the first try and 133 tests passed, the time-limit test among them. A payload with a byte-order mark from PowerShell 5.1 is captured. The `Stop` hook returns in 14–20 ms with its output read (it was 13.7 s). The spool emptied itself, 127 events in 30 seconds with no drain run by hand. A drain killed while waiting for the model was taken over at once by the next. One check failed: Codex from npm is still not found without `program=`, because npm puts only `codex.cmd` on `PATH` — the real program is a script the shim hands to node. The lookup now reads the shim and runs that script with node itself, never the shim; this is written and unit-tested for the shim's text, and not yet run on Windows.

**Left open, on purpose.** A crash between writing records and archiving their events replays those events (a duplicate record unless the wording is close). A run file has no checksum: damage that still reads as valid data goes unnoticed until `quipu reindex` (what cannot be read is repaired from the log, §4.1). Log segments are never compacted (13,000 of them open in 39 ms). `spool/.bad`, `state/parked` and the call log grow without rotation. A clock set forward and back leaves record dates ahead until real time catches up. The Windows-only code added here (handle inheritance, process liveness) has been compiled only by reading it.

### 12.11 What the agent is given to find an answer (2026-12-02)

`quipu eval cost --store DIR`, no model called, on the frozen question set (240 questions, 6 sessions) and the labelled stores of three arms. The agent is modelled as it behaves with the tools: one keyword query, the default ten results as `mem_search` returns them, then `mem_get` on the first record that holds the answer. Characters are those of the exact text the tools return; tokens are an estimate at four characters to a token (English text; not a tokenizer's count).

| Arm (questions whose answer the store holds) | Answer among the 10 results | Search previews, median / p90 | The record opened, median / p90 | Both, median / p90 |
|---|---|---|---|---|
| K (182) | 174 (96%) | 1647 / 1755 tokens | 342 / 512 | 1979 / 2192 |
| H (188) | 178 (95%) | 1645 / 1769 | 360 / 532 | 1997 / 2223 |
| G (177) | 167 (94%) | 1631 / 1757 | 302 / 441 | 1925 / 2131 |

The session-start block is capped at 800 tokens. (Those rows are for the old default of ten results.) So **finding one fact through the memory costs about 2 000 tokens, of which the search previews are more than four fifths**; a preview is about 165 tokens and ten of them are returned. For comparison, with the same keyword query alone `eval rank` puts the answer in the first five for 93% (arm K), so the second five results buy about three points of coverage for half of the search's cost. This is a lever, not a change made: shortening the previews or the default count changes what the agent can tell from them, and that has to be measured with a model answering the questions (arms with 5 and 10 results, tokens and correct answers) before the default moves.

**Answered by a model (2026-12-02), `quipu eval answer-cost`.** Arm K, 46 of the 182 questions (every fourth, so the kinds keep their mix), the agent and the grader both `claude claude-sonnet-5-5`, 209 model calls. The agent is shown the previews of one search and may open one record in full; the text it was given is counted (tokens estimated as above), the answers are graded against the reference.

| Results returned | Correct | Partial | Wrong | Not found | Opened a record | Tokens given, median / mean |
|---|---|---|---|---|---|---|
| 3 | 27 | 10 | 0 | 9 | 19 | 590 / 688 |
| 5 | 32 | 7 | 1 | 6 | 19 | 918 / 984 |
| 10 | 29 | 5 | 5 | 7 | 21 | 1751 / 1707 |

Five results answered as well as ten (32 and 29 correct of 46: a difference this size is within what 46 questions and one run can move) for **48% fewer tokens** (918 against 1751 at the median); with ten, more answers were wrong (5 against 1), as if the extra previews were distractors. Three results lost answers (37 correct or partial against 39 and 34, and more not-found). So `DEFAULT_LIMIT` is now 5; an agent can still ask for up to 20. Limits: one run, 46 questions, one model that is also the grader, a single keyword query written in advance; the agent saw previews, not tools of its own.

**The saving, measured (2026-12-02), `quipu eval agent-cost`.** An agent with tools answers the frozen questions three ways: with the project's files only (list, grep, read), with the memory only (search, open a record), and with both. The agent is `ollama deepseek-v4.1-flash` (Ollama Cloud), the grader `claude claude-sonnet-5-5`, at most ten turns. Tokens are the provider's own counts, input and output of every turn summed (each turn sends the whole conversation again). 27 questions with one checkable answer, from the two frozen sessions whose project is a git repository on this machine (`quipu` and another repository); arm K's store.

| Agent has | Correct | Partial | Wrong | Not found | Turns, mean | Tokens, median / mean |
|---|---|---|---|---|---|---|
| files only | 11 | 6 | 6 | 4 | 6.0 | 5143 / 7181 |
| memory only | 13 | 7 | 3 | 4 | 3.4 | 3097 / 3515 |
| both | 15 | 7 | 4 | 1 | 3.6 | 3527 / 4575 |

With the memory the agent needed **half the turns and about half the tokens** (3515 against 7181 on average, 3097 against 5143 at the median) and was right at least as often; with both it was right most often (15 correct, 1 not found) and still used 36% fewer tokens than with files alone (4575 against 7181). Limits, all of which make this a first number and not a verdict: 27 questions and one run (11, 13 and 15 correct of 27 are not separable by this sample); a cheap agent model; two projects only; the files are read as they are now, not as they were in the session, and for `quipu` they include the design notes in which these very decisions are written down, which helps the files-only arm; the memory was built from the same sessions the questions came from, as the eval always does.

**Not measured:** the same on the other four frozen projects (no git repository for them on this machine), and with a stronger agent model, which may need fewer turns in every arm


### 12.12 The replacement of quipu-archive on the Mac (2026-12-02)

The owner's decision, against §12.8's "until all hold, the old one keeps running": the old memory does not run beside Quipu. **What was done**, on the Mac, for Claude Code:

- `quipu import engram <export.json> --space personal [--map FILE]` (`src/import.rs`) took the old memory in from the old tool's own `export --all` (this program never opens the old database): **14 069 observations, 29 projects**, each an `imported` record with its old id in `sources`, its text through the redactor, its clock the observation's own second (a counter below it keeps two apart), kinds mapped (`session_summary` → summary, `change` → feature, `project_profile` → architecture, `security_note` → learning). A project is tied to its repository only by a session folder named as the project (so a scratch folder cannot land in a real repository), then by a map file; the rest is kept under `local/<old name>`: found by `mem_search all_projects`, never synced, never shown at a session start. **Corrected the same day** (`--reproject`, which gives an already imported record a new version in the project a corrected map names, leaving the old one in its history): a first guess had filed several projects under the wrong repository, and 9 712 records were moved to the right ones by a corrected map. The old versions of those records, still under the first guess, are in the log and in the packs already sent to the bucket; the current version wins everywhere. Importing the same export twice is refused; `--force` doubles nothing (an id is made from the observation's sync id). The prompts (728) are not imported: this memory keeps no prompts.
- The four hooks in `~/.claude/settings.json` and the MCP server `engram` in the user config became `quipu hook claude --space personal`, `quipu context --space personal` and `quipu mcp --space personal`; the binary and the page files are in `~/.local/bin/` (`quipu`, `ui/`). Backups of what was replaced are in `~/.quipu-import/backups/`.
- Checked without a live session: the session-start block for this project (2 552 characters, with the imported records), the MCP tools list and a search over the imported memory, and the three capture events through the installed hook into a scratch space (10 ms each).

**Codex was switched afterwards the same day** (its `config.toml` block replaced by `quipu hook codex --space personal`, `quipu context` and the MCP server `quipu`; Codex-shaped events were checked through the hook in a scratch space, but **no real Codex session has run through it yet**, and Codex asks to trust the new hooks once, since the old trust hashes went with the old block). The old tool's programs were then **moved aside, not deleted**, to `~/.quipu-import/old-engram/` (`engram`, `engram-capture` and their `.prev`), so nothing of it is on the path or runs; its data in `~/.engram` was not touched. **Not switched:** the work instance (a separate Claude config directory, which never had the old memory in it); the Windows machine. **To undo:** move the programs back into `~/.local/bin/`, put `claude-settings.json.before-quipu` back as `~/.claude/settings.json`, `claude mcp remove quipu` and `claude mcp add --scope user engram -- ~/.local/bin/engram mcp --tools=mem_search,mem_context,mem_get_observation,mem_timeline,mem_current_project,mem_list_projects`. The old data under `~/.engram` was not touched. **Before records are written from sessions,** the space needs its model's key where a hook-started drain can find it (`~/.quipu/personal/credentials`, mode 0600, line `OLLAMA_API_KEY=…`): until then events wait in the spool and nothing is lost.

## 13. Order of work

After approval, and only then:

1. The eval harness: transcript → payload replay, corpus freeze, adapters, reports. Re-measure quipu-archive on the new corpus.
2. Hook skeleton with redaction; §12.4 and §12.6 on both machines. Decide one binary vs two from the Windows number.
3. Log, index, search; retrieval-only loop of §12.1 on imported baseline records.
4. Drain and the model chain; §12.1–12.3 and §12.7 end to end.
5. Session-start block and MCP; run beside quipu-archive.
6. Sync and keys; §12.5.
7. Cards beyond the deterministic part, consolidation, the local web UI ([UI.md](UI.md)) — each only if its measurement asks for it; the final UI specification is handed to the owner once steps 1–5 work.
9. **Head-to-head benchmarks, asked for by the owner (2026-11-23), after everything above is tested:** Quipu against engram (upstream, and the quipu-archive fork running here), Honcho and mem0, on the same inputs. To be designed before it is run:
   - *what is compared* — **agreed by the owner (2026-11-23):** recall on our frozen coding sessions (the thing Quipu is for), and a public long-memory set, LongMemEval or LoCoMo, that the others publish numbers on (honcho.md §8), so the comparison is not only on home ground;
   - *what each system needs to be run fairly* — engram accepts an isolated data directory for search (§12.0), its capture path unverified; Honcho needs Postgres, an embedding provider and its deriver running; mem0 has not been studied at all and needs a research note of its own first;
   - *what is held equal* — the same sessions, the same answering model and judge, the same number of searches per question, and cost reported beside quality (calls, tokens, seconds), since a memory that answers better by spending ten times more is a different product.
8. **Closing pass, required by the owner (2026-11-23), before anything is called finished:**
   - a bug review of the whole code;
   - a security review of every door through which untrusted bytes enter: hook payloads, model replies, log segments and index runs on disk, sync packs, the UI's HTTP server, repository files;
   - speed and stability measured on both OSes against the targets in §12, including the index size and the open time noted in §4.1.

---

## 14. What the research review changes (2026-11-23)

The owner asked whether the output format had taken the best existing solutions and research into account. It had not: it rested on the two notes in this repository and on judgement. Three notes were written to close that gap, by reading sources rather than recalling them: [memory-research.md](memory-research.md) (the literature), [mem0.md](mem0.md) (mem0 by its code), [benchmarks.md](benchmarks.md) (the plan for the head-to-head of §13 item 9). They were written by research agents; their summaries have been read here, their citations have not been re-checked one by one, and each note lists what it could not verify.

What they say about decisions already taken:

- **Lexical search only (§4.2) holds up.** BM25 is level with dense retrieval on one memory benchmark and ahead of a small dense model on another; behind a large embedder by 9–19 points of recall in the LongMemEval paper. No embeddings remains the decision; the measured levers are on the expansion side.
- **The `<record>` format (§5.2) agrees with Anthropic's guidance on tagged documents and metadata.** Nothing was found that measures XML against JSON or Markdown for memory items. The one measured result on presentation is that structure helps only together with an instruction on how to read it.
- **`supersedes` instead of deleting (§1.3) is where the field has ended up:** Zep invalidates rather than deletes, and mem0's open-source build dropped its update/delete pass for add-only with history.
- **Refusing to record what the repository already says (§3.2) has outside support:** context files that describe a repository were measured to add cost without raising success.

What to change, in the order the review argues for, each to be accepted only on the frozen question set:

| # | Change | Piece | Today |
|---|---|---|---|
| 1 | A fixed question set, paired comparison, search scored without a model | the eval (§12.1) | being built now |
| 2 | Before writing, look up the records a batch may outdate, from any session, and show them; flag unlinked near-matches for consolidation | merge ladder, prompt | partly: related records are shown |
| 3 | One search call takes several queries and a date range, fused by rank | `mem_search` | not done |
| 4 | Index a record under two or three questions it answers | record fields, prompt | untested variant of `keywords` |
| 5 | Drop a `discovery` record that has no conclusion; keep the kind out of the session-start block | post-filter | prompt only |
| 6 | A reading instruction in the search header; an event date apart from the written date; full text for the top hit | `<record>` output | not done |
| 7 | Measure the session-start block against no block at all | §5.1 | not measured |
| 8 | Make the archived events behind a record reachable from `mem_get` | `sources` | archived, not shown |

Left out on purpose, for lack of an encoder or of evidence: embeddings, graphs, learned sparse retrieval, an importance score, a forgetting curve, a destructive update pass, a model-based reranker.

For the benchmarks: the review recommends LongMemEval-S over LoCoMo (an independent audit found 6.4 % of LoCoMo's answer key wrong and its usual judge accepting most deliberately wrong answers), expects a low absolute score for Quipu there because the benchmark is about personal facts in chat and Quipu's prompt discards them, and found that no two published numbers of the rivals share an answering model, a judge and a retrieval budget — so they will have to be run here, not quoted.

## 15. Three things raised by the owner on 2026-11-24

Named by him from a talk on memory for agents in production; none is built, each has a place here.

**History of a record, to inspect and to roll back.** The log is append-only and a new version of a record keeps its id and carries its time, machine and session, so the history is on disk already. Missing: a way to read it (`/api/records/<id>/history`, the History block of the record card in UI.md) and a way to make an earlier version current again — a new version with the old content, never a deletion of the newer ones. Nothing compacts the log yet (§12.10); when something does, it must keep the versions or this is lost.

**A precondition on a write.** Two writers cannot damage each other's bytes: each machine appends to its own segments. But when two versions of one record meet, the later clock wins silently, and nothing checks that a writer rewriting a record had seen the version it replaces. A drain rewrites records it was shown (`EVOLVING` kinds, a "still broken" correction): the version it was shown can be named by its `(hlc, machine)`, which identifies a version exactly, so no content hash is needed. If the head is no longer that version when the write lands, both are kept and the record is marked as having two heads, for the next drain or the person to settle. This belongs in the drain, not in the prompt, and matters from the day two machines sync (§6).

**Built 2026-11-25 for the two above** (`src/heads.rs`, `log::history`, `quipu history`, `quipu restore`, `/api/records/<id>/history`):

- A version names the version it replaced (`base` in the log, `Version::based_on`). The drain sets it in the three places where a draft lands on a record that exists (continuation, topic key, near-duplicate), `quipu add --topic` and `quipu restore` set it too. Versions written before this have none.
- The rule that tells a correction from two blind edits is `heads::concurrent`: a version and the record's current version are two heads when neither names the other as its base, their text differs, and the new one is built on something older than the current one, or on nothing while coming from another machine. A version built on something at least as new as what is here means this machine is behind, not in disagreement.
- It is asked at the two doors: just before a drain appends (the model call took time, and the store may have moved), and before a pack taken from another machine enters the log. A pair found is one line in `state/two-heads.jsonl`. It is local and derived: each machine finds the pair itself when the other's version arrives.
- **Two versions that one other machine wrote are no pair here (2026-12-23).** 0.2.0 noted a pair whenever a version arrived after a later one of the same writer; 0.2.2 no longer does, but the notes stay, and `status` went on calling three records "edited on two machines" whose every version came from one, each built on the one before. Such a pair is now neither shown nor noted: a race between two drains of one machine is that machine's to report, and a drain asks before it appends. If the first of the two had met an edit of this machine, the pair is carried over to the second, unless that one is built on a version by the other's writer at least as new.
- **A pair is shown only if the whole chain of bases says so (2026-12-23).** A machine that joins a pair takes one writer's packs before the other's, so the first version of a record can arrive after a correction of a correction of it. The base names one step back, and the old version was noted as a second edit. Noting stays as it is (a step in between may be missing when a version arrives, and a note too many can be taken back, one too few cannot); every sync cycle then follows the bases of the pairs that stand through the log, once for all, and writes down beside the notes which version was known to which. What is shown and counted leaves those out. `status` itself does not read the log: that took 0.24 s on one space in real use (macOS), and it is asked at will.
- **Checked over every history up to a size, not over examples** (`heads::tests::every_history`): two and three machines, each writing on what it has and taking the other's versions in every order and grouping, against the functions the program runs. Two statements hold in every one, once all machines hold all versions: when the current version and another were written blind to each other, at least one machine shows a pair of the record; and a record no two versions of which were written so is never shown. The sizes: up to 4 versions on two machines and 3 on three with every `cargo test`; up to 6 and 4, 1.6 million states in 5 seconds, in CI. The walk found the fault above, and it threw out the first idea for mending it (to ignore whatever is older than the current version's base), which lost true pairs. Races of two drains on one machine are not in the model.
- **A limit of the format.** A version built on its own writer's previous one settles a pair here even if that writer had not yet seen the edit made here: the base names one version and does not say what else was known. The writer still finds the pair itself when that edit arrives. The other way round, a writer that did know the edit and wrote on its own version settles the pair at home, and another machine can go on showing it until the next version.
- **The capture check and full folders (2026-12-23).** `status` compares transcripts with event files (`src/coverage.rs`) and gives up over a folder with too many names. One limit of 20,000 stood for two things: a spool that nobody empties, and one busy day of the archive, which turned the check off for a week and asked whether the drain runs. Now 20,000 is the limit of each folder of what waits (spool, claims, parked), and the archive's days of the window may hold 200,000 together; each has its own message. When the 2,000 event files that may be opened run out, status says how many sessions were not checked in full, also when nothing else is wrong. Measured on a made-up space (macOS, warm): 175,000 events of one week, 25,000 a day: the old program did not check, the new one finds the lost session in 0.20–0.22 s with 55 MB; with 14,000 events both take 0.03 s and say the same. Windows is not measured.
- **The capture check and Codex turns that were cut short (2026-12-23).** `status` named three `codex exec` runs as sessions without events; their prompts had been captured. Codex runs no stop hook for a turn that was interrupted or failed (measured on Codex 0.180 against a local model that hangs or answers with an error), so the prompt is the only event, and the check read the last 64 KB of the transcript, where the start of the turn was not: the instructions and the memory alone are larger. It then looked near the end of the turn and missed the event by seconds. Now a transcript whose short read shows neither a start nor a good end, or shows a failure, is read up to 1 MB back, and a `task_complete` with an error is no end. When the model fails at once, Codex exits before its background prompt hook has run (3 of 3): so a session that left nothing is not counted when a turn of it failed and, in the whole week that is checked, the model neither said nor did anything: there was nothing to remember. If the read does not reach that far, the session is counted. Worst case measured (macOS): 400 interrupted transcripts of 1.3 MB take 0.75 s instead of 0.07 s; 0.03 s as before on one space in real use. **Limit:** an interrupted turn that wrote more than 1 MB is still judged by its last moment.
- **The capture check and Codex started without hooks (2026-12-30).** `status` named seven `codex exec` runs as sessions without events. The program that started them passes `--ignore-user-config`, so the block with the hooks is not read, and `--disable hooks`: it does not want the memory in its chats. All seven lacked the start block, which the runs with hooks had. The rollout does not record either switch, and a hook that cannot start leaves the same picture, so these sessions are still counted; leaving them out would hide a real loss. The message now names both causes when a Codex session is among the missing.
- **The capture check and Claude answers that broke off (2026-12-31).** `status` named a Claude session of 60 MB as one without events, while its records were in the memory. Its last hours were lost connections. The last 64 KB held one answer that had broken off while the model thought: it says `end_turn` like a finished one, and no `Stop` hook runs after it. In 60 recent transcripts (macOS) 1,687 of the 1,689 turns after which that hook ran ended with text, and none of the 16 answers without text was followed by one. So only an answer with text is a turn's end; the line Claude Code writes as the person's after Esc is no prompt; a Claude transcript whose short read shows no prompt, hooked tool or end is read up to 1 MB back, unless the short read already reaches the start of the week; and before a session of any agent counts as missing, its last moment is tried too, since a failed turn leaves an event (`StopFailure`) and the hooks may be younger than the prompt. Worst case measured (macOS): 50 transcripts of 1.3 MB that all need the long read take 0.10 s, so about 0.8 s at the limit of 400. **Limits:** a session with none of these moments in its last 1 MB is judged by its last moment alone; a session whose hooks stopped part-way counts as captured, as before.
- A pair is open while the record's current version is one of the two, and settled by any later version: the next drain, an edit, or `quipu restore`, which writes the chosen content as a new version based on the current one and removes nothing. A restored record that others had replaced replaces those that stand in its place. `quipu status`, the status request and `quipu sync` say how many are open.
- Measured: `two_machines_editing_one_record_at_once_is_noticed_on_both_and_settled_by_restoring` (both machines end on the same version and both know; the history holds all three; a restore on one settles it on both after a sync) and `a_correction_is_not_two_edits_and_two_blind_edits_are`; and by hand with the real commands between two homes.
- Not built: the interface for it (the History block shows the record's own fields, not its versions), and a drain that settles a pair by itself by reading both versions.

**A periodic pass over what is stored** ("dreaming"; Honcho's dreams, honcho.md §4). The measured leftovers it could address: about 22 % of records are noise at the moment they are written (§12.9), a record that went stale without being replaced has no way out, and facts that only show across several sessions are never drawn. The two conditions come from the second opinion (§12.9): the pass marks and links, it does not delete; and it enters the memory only after an arm on the frozen questions shows what it gains and what it costs in calls.

### 12.13 `inkling-2-small` against `deepseek-v4.1-flash` as the writer (2026-12-03)

`quipu eval quality`, the same six sessions (1,465 payloads, 118 turns) and the frozen 240 questions, one run each, both writing through Ollama Cloud without a thinking word, both judged by Sonnet 5.5 (`claude claude-sonnet-5-5`). Reports in `~/.quipu-eval/reports/quality-2026-12-03T10-35-34Z.md` (deepseek) and `…T10-45-58Z.md` (inkling).

| | `deepseek-v4.1-flash` | `inkling-2-small` |
|---|---|---|
| Model calls (per turn) | 156 (1.32) | 167 (1.42) |
| Input / output tokens | 1.07 M / 0.17 M | 1.21 M / 0.32 M |
| Wall time of the replay | 597 s | 1,218 s |
| Records written → kept; dropped by validation | 417 → 234; 8 | 369 → 175; 16 |
| Audit of 60: useful / noise / duplicate | 46 / 14 / 0 | 41 / 19 / 0 |
| Recall of 240: correct / partial / wrong / not found | 146 / 34 / 29 / 31 | 110 / 49 / 30 / 51 |
| Misses with the answer in the store / not in it | 29 / 65 | 41 / 89 |

`inkling-2-small` is worse on every line that was measured and twice as slow, with about twice the output tokens (it reasons even when asked not to: 42 output tokens for the word "ok"). It writes fewer records, and more of what is asked is not recorded (89 against 65 not in the store). The cost per token on the page ($0.30 in / $1.00 out per million) was not compared: tokens alone do not make up for the quality. Single runs (§12.0 asks for three); the gap of 36 correct answers in 240 is far above the run-to-run difference seen before (two or three in 48). Not tried: `inkling-2-small` with an effort word, or as the second opinion (a different job).

