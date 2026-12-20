# New blocks of the interface — brief for the design

A self-contained brief. Quipu memory keeps what coding agents learn on one machine; the interface is a local web page (a sidebar with Overview, Records, Sessions, Projects, Machines, Storage & sync, Models & cost, Privacy, Settings, Sharing) in the existing Quipu design: dark ground `#0E0F11`, cards `#17181B` with a `#232428` line, text `#F2F2F3` / `#9A9BA1` / `#85868C`, Geist and Geist Mono, status colours green `#3DDC6E` / `#4ADE80`, amber `#F5C518`, red `#FF6B6B`, the accent of the space on the badge.

Everything below was **built in code in the page's existing components** because the finished design does not have it. Each block says what is there today, so the design can match it or change it. **Built** means it works on real data; **Proposed** means nothing exists yet.

## 1. Keys card — Models & cost (built)

**What it is for.** A model of the chain (today Ollama Cloud) needs a secret key. The key used to be put in a file by hand; now it is pasted on the page.

**Where.** A card at the bottom of Models & cost, headed `[ KEYS ]`, with one sentence under it ("The models above need these to answer"). Shown only when some model of the chain needs a key.

**One row per key** (a rounded `#0E0F11` panel inside the card):
- Title row: the provider's name (Ollama Cloud), the variable's name in mono (`OLLAMA_API_KEY`), and at the right the models that use it (`ollama deepseek-v4.1-flash`).
- A state line, in one of three colours:
  - green: "Saved. A hook started by an agent can use it";
  - amber: "Only in the environment of this page's program. A hook started by an agent does not see that: save it here too";
  - red: "Missing. Events wait in the queue and no records are written from them".
- A field (password type) with the placeholder "Paste the key", a **Show / Hide** button, and a primary button **Save and test** (disabled while empty and while working; reads "Trying it…" while it works).
- A result line under the field: green "The provider took it (770 ms). Saved" or red "Not saved. Auth: HTTP 401 …" (the provider's own words).
- A fixed note: "The key is tried with one real request first and kept only if the provider takes it. It is stored in a file only you can read and is never shown again".

**Behaviour to keep.** The key is never shown back, in any state. The field is emptied after every try, success or failure. A wrong key is not saved. The state line turns green only after a successful save.

**States to draw.** missing · only in the environment · saved · empty field · typed (button enabled) · trying · refused (red result) · accepted (green result) · two keys (two providers) · no key needed (card absent).

## 2. Chain editor — Models & cost (built)

**What it is for.** Choosing which models turn sessions into records, and their order: the first is tried first, the next ones take over when it does not answer.

**Where.** A card headed `[ CHAIN ]` between the usage chart and the Keys card: "The models in the order they are tried. Changes are written at once".

**A row per model** (panel as above): a number, the model's line in mono (`ollama glm-5.3-flash think`, `claude claude-sonnet-5-5 high hourly=20`), buttons **↑**, **↓** (disabled at the ends), **Remove** (red text). A line that has options set by hand in the config file (an address, a program) shows "has options set by hand, kept as they are": it can be moved or removed, never edited here.

**The add form, one row under the list:** *Kind* (select: ollama, claude, codex), *Model* (text, placeholder `deepseek-v4.1-flash`), *Effort* (one short word: `think`, `low`, `high`…), *Calls/hour* (a limit, empty = none), and **Add**. A model is added at the end. A line under the form says what happened: "Added at the end of the chain. Try it with Probe", "Removed", "Order changed", or the refusal in words ("a model name is letters, digits and . _ - : / …").

**Behaviour.** Every click is written at once; nothing to "save". Buttons are disabled while a request is on its way. A model that needs a key makes the Keys card show its row.

**States to draw.** one model · several · a line with options by hand · empty chain (then the card says there is no model and the add form is the only thing) · refused add (red line) · request on its way.

## 3. Actions on a model's row — Models & cost (built; the design drew them disabled)

The design already has, per model: **Make main** (on backups), **Probe**, and an on/off switch. They now work:
- **Probe** sends one real request and writes the result *under the model's name* in the row: green "Answered in 760 ms (32 tokens in, 6 out)" or red with the provider's words. **Probe all** (top right) does it for every model, one after another; the buttons are disabled meanwhile. Needs a state "trying" on the row (the green line can be replaced by "Trying…").
- **Make main** moves the model to the top of the chain; the old main becomes backup 1.
- **The switch** puts a model out of use by hand (row dimmed, number replaced by "–", state "Switched off", as the design draws a model that was switched off by the system) and back. A model switched off by hand stays off until switched on; it needs a reason line: "switched off by hand".

## 4. Resources of this machine — Machines (proposed; nothing built on the page, the numbers are measured)

**The request that started it:** "show in the admin how much Quipu takes on each computer, statistics and so on".

**Where.** On the *This machine* card of Machines, below the existing lines, a section "Resources"; later the same section on every machine's card (see "Other machines").

**What to show for this machine** (measured on the Mac on 2026-12-02):
- *Memory now*, the sum and a short breakdown by kind of process: agent-side servers (`mcp`, one per open agent session: 1–2 MB each), this page's server (`ui`: 58 MB while it is open, it closes itself after 30 minutes unused), background work (`drain`, `sync`, a few seconds each, tens of MB). A hook (the capture) lives about 10 ms and shows as nothing.
- *Disk*: the whole space, 109 MB for 14 000 records, as a short bar split into the log (42 MB), the search index (62 MB), the state (5 MB) and the queue of events (0.3 MB). The program itself: 1.8 MB.
- *Activity*: model calls and tokens today (already on Models & cost, link to it), hooks answered, records written today.

**Design questions.** Is memory a number or a small meter with a "normal" band? Is disk a bar or a table? Should an unusually large figure (an index of a gigabyte, a server that has been up for days) turn amber? Empty state when nothing runs.

**Other machines.** A machine can only report about itself. Proposed: each machine publishes one small record of its figures with its sync (a few hundred bytes, sealed like everything else), and the card of another machine shows the last one with its age ("as of 12 min ago"). Until that is built the card of another machine shows "this machine reports its own resources" in place of figures. The design should show both.

## 5. Settings that can be changed — Settings (proposed)

Today the screen only shows the space's facts. Proposed editable parts, each written at once like the chain:
- **Repositories that must stay out of this memory** (a list of patterns like `github.com/acme/*`): add, remove; a line says that a session in such a repository is not captured at all. This is the fence between work and personal.
- **Language of the records** (a short select).
- **Second opinion** (a model that doubts weak records): on/off and which model, with the same rules as the chain (a kind, a model, one word, a limit).
States: empty list · a long list · a refused pattern (in words).

## 6. Rotate the key — Storage & sync (proposed; the command exists)

For a leaked pairing string or a lost machine. In the connected card, next to *Replace keys* and *Disconnect*, a **Rotate the key** button opening a panel with: one paragraph on what happens (a new key, everything written again under it, the packs of the old key deleted from the store, every other machine stops syncing until it takes the new pairing string; what was already copied cannot be taken back), a field to type the space's name to confirm, a progress line (n of m packs) and then the new pairing string shown the way the *Add a machine* dialog shows it (masked, revealed on a click, hidden after 20 seconds, a warning that it is the key to the space).
States: closed · open · confirming (name typed wrongly / rightly) · working · done with the string · failed (a sentence) · "a sync is running, try again in a moment".

## 7. Small things

- **The status window.** Strings like "last 24 h" count a rolling day and read wrongly in the first day of a space. Proposed: "since the first record" until a day has passed.
- **"1 record" / "2 records"** on the Machines card (done).
- **Sharing** is still drawn only in its empty state and its controls are disabled.

## 8. Codex asks to approve the hooks once — Settings, Agents card (proposed, for the design)

**Why.** Found on 2026-12-03 with a real session. Quipu's installer writes the capture hooks into Codex's `config.toml`, but Codex 0.172 keeps a separate *trust* for hooks: a hook it has not been shown and approved is silently not run. The page says "Installed for this space" (green) and nothing is captured until the person opens Codex and approves the hooks once. The page cannot tell whether that was done (Codex keeps it in its own storage, in a format Quipu does not write), so the page can only say it.

**Where.** The *Codex* row of the Agents card (the one with "Hooks, MCP server and a block in AGENTS.md" and the button *Remove*). Claude Code's row has no such step and shows nothing new.

**What to draw.** A quiet note under the row's description, in the existing muted style, shown only while Codex is installed:
- English: "Codex asks to approve the new hooks the first time you open it. Until you approve them nothing is captured from Codex."
- Russian: "При первом запуске Codex попросит одобрить новые хуки. Пока вы их не одобрите, из Codex ничего не записывается."
- Optionally a second, even quieter line: "Approved already? Nothing to do." (no state can be checked, so no green tick may be drawn for it).

**Design questions.**
1. A plain muted line, or an amber one with a small mark? It is a to-do that cannot be ticked off by the page: amber says "do something", muted says "know this". Which fits the card?
2. Does it show on every visit while Codex is installed, or can the person dismiss it ("Done", remembered in the browser only)? A dismissal must not turn the row green; it only hides the note.
3. Right after pressing *Install* for Codex, the note is the next step: should it be bigger for that moment (a line under the button, replaced by the quiet note later)?
4. Where the page runs on a machine without Codex installed the row's note is absent.

**States to draw.** Codex not installed (no note) · just installed (the note, strongest) · installed, seen before (the quiet note) · note dismissed (nothing, row as today) · narrow width (the note wraps under the description, the button keeps its place).

**Built so far:** nothing. The data needed is the row's existing `installed` flag for Codex (`GET /api/agents`); no new request.

## 9. Does the memory get used — Overview (built)

**Why.** Records are worth something only if agents read them. Since 2026-12-20 the MCP server notes every search that found something and every record an agent opened. The number that matters: of the searches that found something, how many were followed by the agent opening one of the records it found. Today only `quipu status` prints it ("recall, last 7 days: 40 search(es) found something, 12 were followed by opening a record they found").

**Where.** A small card or a line on Overview, near the memory map. Not in the header: it is a trend, not an alarm.

**What to draw.**
- The figure, last 7 days: "Agents opened what they found: 12 of 40 searches" (Russian: "Агенты открыли найденное: 12 из 40 поисков"). A percentage only from 20 searches up; below that the two counts alone, since a share of 3 of 5 says nothing.
- Optionally a quiet second line with the reminders sent in the same week (the prompt reminder experiment, `state/reminders`): "Reminders to search: 31".
- No colour judgement (no red for "low"): there is no agreed good value yet.

**States to draw.** No search yet ("No agent has searched the memory this week") · fewer than 20 searches (counts only) · 20 or more (counts and share) · log unreadable (the card absent).

**Built:** the card on Overview, drawn as the mockup has it: the week's count, one cell per day with a square per search (filled when the agent opened a record it found), the share from 20 searches up, and the reminders sent. Data: `"recall"` in `GET /api/status` (`mcp::recall_days`, 24-hour windows counted back from now).

## 10. Branch and "holds until" on a record — Records, the record card (proposed; nothing built)

**Why.** Two ideas from the December 2026 research. A record learnt on a feature branch can be false on `main` (the branch was dropped or rewritten), and a record about a state ("the staging server is down", "the API key expires on the 15th") is true only for a while. Both would be new fields of a record; neither exists yet, so the design comes first and decides whether they are worth showing at all.

**Where.** The record card's line of small facts (kind, date, project, session), and the record row in lists only if it stays readable.

**What to draw.**
- **Branch:** a mono chip with the branch name, shown only when it is not the repository's default branch: `fix/player-seek`. Hover: "Learnt on this branch" / "Выучено на этой ветке".
- **Holds until:** "Holds until 15 Jan" / "Действует до 15 янв". After that date the record stays, dimmed, with "Ended 15 Jan" / "Истекло 15 янв", and is left out of what agents are given at session start.
- Neither field is editable on the page in this step.

**Design questions.** Do the chips fit the row in lists, or only the card? Is an ended record dimmed in lists or only marked?

**States to draw.** Neither field · branch only · until in the future · until passed · both · narrow width.

## 11. Move a record to another project — Records, the record card (built)

**Why.** A session started in one repository that worked in another used to file that work under the first. New records go to the right project since 2026-12-20, but the old ones stay where they are. `quipu move --project <key> #<id>` moves one; the page has no way to do it.

**Where.** The record card's actions, beside Delete.

**What to draw.**
- A button **Move to project…** / **Перенести в проект…**.
- It opens a picker of the projects this memory has (the list `GET /api/projects` already serves), with a search field, the current project marked and not selectable.
- After choosing: the move happens at once (no confirm, it is reversible) and a toast says "Moved to tocapu" / "Перенесено в tocapu" with **Undo**, which moves it back the same way.
- The other machines take the move at their next sync; the page does not need to say so.

**States to draw.** Card with the button · picker open · picker searched · moving · moved (toast with Undo) · failed (the reason in the toast) · a forgotten record (no button).

**Built:** the button, the picker and the toast with Undo, as the mockup has them. Request: `POST /api/records/move` with `id` and `project` (409 with the reason when the record is forgotten or already there).

## What exists, for the person making the design

The page is Rust compiled to WebAssembly (Leptos). Each block above is a component in `ui/src/screens/` (`model_keys.rs`, `model_ops.rs`, `models.rs`, `machines.rs`, `storage.rs`) built from the same card, button and field styles as the rest. Re-skinning a block means changing its inline styles; the requests behind it are listed in `UI.md` (C.8 and the rows for `/api/models/…`).
