# Quipu UI — specification for design

Status: **draft, 2026-11-23; the owner answered the questions of B.3 the same day** (answers are in the table there). The choice of a real server opens new questions, listed in B.5. Written from the owner's request: a local web UI to look at sessions and records, manage the memory, add a server over SSH, see what other machines did, and share chosen projects with another person. Nothing here is built.

**Update, 2026-11-24:** the memory itself now works on both machines, so the screens that only read can be designed against real data shapes: see **Part C**, the contract and sample data for them. Everything that writes settings, syncs or shares is still not built.

It is written for whoever designs the screens. Part A is what to design. Part B is what the request changes in [DESIGN.md](DESIGN.md) and the questions the owner has to answer before any of it is built — read B.3 first if you only have five minutes.

---

## A. What to design

### A.1 What it is

`quipu ui --space <name>` starts a small web server on `127.0.0.1`, opens the browser, and stops by itself after 30 minutes without a request. It is a **window onto files that already exist**: capture, compression, search and sync all work with the UI closed. Nothing depends on it running.

One window shows **one space**. Work and personal are never on the same page, in the same list or behind the same tab; a second space is a second window on another port. The space is the most important piece of chrome on every screen.

### A.2 Who uses it, and for what

| Person | Comes to the UI to… |
|---|---|
| The owner, daily | See that memory is being written; find what a session on the other machine did; fix or delete a wrong record |
| The owner, setting up | Connect a store, pair a second machine, set which model compresses, see what it costs |
| The owner, sharing | Choose projects to share with a friend, invite them, see what came from them |
| A friend | Install, join a share, keep their own memory private, see what they share and receive |

The friend is not a guest in the owner's UI. They run their own Quipu with their own spaces; the same UI serves them.

### A.3 Principles the design must keep

1. **The space is always visible** — a named, coloured badge in the header (`personal`, `work`), and the accent colour of the whole window follows it. Nobody should be able to mistake which memory they are editing.
2. **Health first.** The first thing on screen answers "is memory being written, and is anything stuck?" The measure is records written, not "service running".
3. **Everything is local and offline.** No external fonts, scripts, images or analytics. System font stack. The page must render with the network unplugged.
4. **Memory text is untrusted.** Records may contain text from hostile repositories. It is always shown as plain text in a marked container, never interpreted as markup, never as a link that acts without a click.
5. **Provenance on every item.** Where a record came from is visible without opening it: which machine, which agent, captured or written by a person, and — once sharing exists — which person.
6. **Dense, calm, keyboard-first.** This is a tool for a developer: tables over cards, monospace for identifiers and paths, no decoration. `/` focuses search, `g` then a letter jumps between sections, `Esc` closes panels.
7. **Destructive actions say what they destroy** and cannot be triggered by one click: delete, rotate keys, stop sharing, uninstall.
8. **Light and dark**, following the system, with a manual switch.
9. **Russian and English** interface strings from the start. Memory content is shown as written (records are English, prompts are often Russian), so mixed-language rows must look right.
10. **Desktop first.** Designed for 1280–1920 px; usable down to 768 px. No phone layout: it is a localhost tool.

### A.4 Navigation

A fixed left rail; a header with the space badge, a global search field and one health dot.

```
[personal ▾]   Search memory…  (/)                                   ● healthy   ☾
├ Overview
├ Sessions
├ Records
├ Projects
├ Machines
├ Sharing
├ Storage & sync
├ Models & cost
├ Privacy
└ Settings
```

The space badge is not a switcher inside the page: its menu says which other spaces exist and offers "open in a new window".

### A.5 Screens

For each screen: what it shows, what can be done, and the states to draw. Every list needs **empty**, **loading**, **error** and **stale** (data older than the last successful refresh) states.

#### 1. Overview

- Four status blocks, each with one number, one sentence and a state colour:
  - **Capture** — events today, files waiting in the spool, oldest waiting age.
  - **Compression** — records written in the last 24 h, parked batches, the backend in use.
  - **Sync** — last push, last pull, how far each other machine is behind.
  - **Store** — records, projects, disk size.
- **Attention list**: one row per problem, each with the fix beside it — "model `x` was retired: choose another", "3 batches parked: retry / view", "this machine has not synced for 2 days", "disk encryption is off".
- **Recent activity**: the last sessions across machines (same row as screen 2).
- States: first run (below); everything healthy; one or more problems; no model configured ("capturing, not compressing").
- **First run.** A space with no record shows one screen in place of the map, the cards and the recent sessions; permissions and problems keep their place above and below it. It has one title, one main action, and the way of a session into the memory in three cards: agent session → model → memory. Every mark is set by what is true, not by a click:
  - *Connect an agent*: a tile per agent, connected from here; a tile that failed says why and can be tried again. Connected means that the agent's hooks write to this space. One that works for another space says which, and is not offered.
  - *Pick a model*, or *The model cannot answer now*: both lead to Models. A space that writes without a model skips this.
  - *Start a session*: the command of the connected agent. The page asks again every 20 seconds.
  - *The first event has arrived*: a file waits in the spool, or a session is listed. Once seen it stays. If that session was set aside, the title says so.
  - *The first record is written*: the record itself is shown, and the screen stays until Open Overview is pressed. A page opened later shows the overview at once, and so does a space whose records came from another machine. Where no model writes the records, an exchange counts as one.
  - Optional, under the way: the command that counts past Claude Code sessions (or how many are queued), and a second computer: connect a store, or the two pairing commands when this machine has no key.
  - A missing or silent model is a step here, so the header and the problems do not repeat it while there is no record. A refused key is still a problem.
  - Without a connection the screen keeps what was known last, says so, and gives the command that starts the page.

#### 2. Sessions

- Table: summary goal as the title · project · machine · agent (Claude Code / Codex) · started · duration · records · state.
- States of a session: **running** (activity in the last 30 min), **waiting to be compressed**, **turn not ended** (what still waits of it is taken as it is a day after its last event), **done**, **failed** (parked).
- Filters: project, machine, agent, date range, state. Grouping by day.
- A session from another machine is marked with that machine's name and icon. This is the "what happened on the other PC" view.

**Session detail** (side panel or page):

- Header: project, machine, agent, times, cost of this session (model calls, tokens).
- Summary: goal · discoveries · accomplished · next steps · files.
- Records this session produced (same row as screen 3).
- **Timeline** of events: prompt, edit, command, touch, turn end — icon, time, target, expandable redacted content.
- The timeline exists **only on the machine where the session ran** and only for 14 days (raw events are never synced, DESIGN.md §3.1). For another machine's session, draw the explicit state: "The timeline lives on *the other machine*. Summary and records are below."

#### 3. Records

- Search field with the same engine the agent uses. Above the results, a small line says how the match was found: "all words", "any word", "by fragments" — so a weak match is visible as weak.
- Filters: kind, origin (captured / agent / imported / derived / from a share), project, machine, date, "include superseded".
- Row: kind tag · title · project · date · origin marks · "seen ×N" · a struck-through style when superseded, with a link to what replaced it.

**Record detail:**

- Title; what / why / where / learned; keywords; topic key.
- **Sources**: the events it was built from (opens the timeline at that point, if local).
- **History**: versions with a text diff; who (which machine) wrote each.
- **Relations**: supersedes / superseded by.
- **Where it shows up**: whether this record is currently in the session-start block of its project.
- Actions: edit (creates a new version, origin becomes "agent/person"), delete (tombstone, syncs), mark as superseded by another record, copy id.

#### 4. Projects

- Table: display name · key (`host/owner/repo`, monospace) · records · last activity · machines that worked on it · sync (synced / local only) · sharing (private / shared with *N*).
- Rows for `local/…` projects (no remote) and for "no project" are shown last and labelled as such.

**Project detail:**

- The **card**: stack, commands actually run, hot files, conventions and standing rules, each entry with its source.
- The exact **session-start block** an agent would get right now, with its size against the budget.
- Sessions and records of this project.
- Settings: local only (never leaves this machine) · alias / merge with another key · sharing (opens flow A.6.4).

#### 5. Machines

- One row per machine in this space: name · OS · Quipu version · last seen · last sync · records written · "this machine" mark.
- Actions: rename this machine; **add a machine** (flow A.6.2); **remove a machine** (explains that this rotates the key, flow A.6.6).

#### 6. Sharing

- **Shares** this person is in: name · members · projects in it · what is shared (records only / records and session summaries) · direction (I share / shared with me / both).
- Per share: members with last-seen, projects with a toggle each, incoming records count, "stop sharing".
- **Incoming**: records that came from other people, reviewable, with "hide this author's records from the session-start block" and "remove from my memory".
- Empty state explains the model in two sentences: your memory stays yours; a share is a separate box that you and the people you invite both put chosen projects into.
- In a `work` space this section is replaced by one sentence: sharing is off for this space.

#### 7. Storage & sync

- The connected store: type (S3-compatible bucket / Quipu server / local folder), address, used size, objects, last error. For a Quipu server also: its version, uptime, whether it is reachable now, members and their tokens.
- Sync activity: per machine, what was sent and received, lag.
- Actions: **add a store** (flow A.6.3 deploys a server over SSH), test connection, sync now, compact, **rotate key** (flow A.6.6), **update the server**, **remove the server** (says what stays on the host).
- States: no store (local only — a valid, complete state, not an error), connected, unreachable (local work continues), credentials rejected.

#### 8. Models & cost

The owner's requirement (2026-11-23): choose the model, connect subscriptions, and say which is the main one and which are backups — all from the UI.

- **Providers** — one block per kind, each with its connection state:
  - *API key* providers (Ollama Cloud and any compatible endpoint): address, key (secret field → OS key store), the models it offers.
  - *Subscriptions* used through their own command-line program: Codex and Claude. State: program found / signed in / token present / not connected, and which account it is.
  - Actions: **connect** (flow A.6.8), disconnect, re-check.
- **The chain** — an ordered list that reads top to bottom as "try this first, then this":
  - the first row is marked **main**, the others **backup 1, 2, …**; drag to reorder, or "make main";
  - per row: provider · model (chosen from that provider's list, or typed) · reasoning effort where the provider has it · state (ready / backing off until *time* / retired / needs sign-in) · calls in the last hour against its limit;
  - per backup: an hourly and a daily limit on calls, because backups are the paid or quota-bound ones;
  - the name of a row opens a form under it that changes the model where it stands (kind, model, effort, calls per hour), with the names its provider offers as buttons; a row whose options were set by hand in the config file is changed there;
  - enable / disable without removing; **probe** one row or all — a tiny real request that shows latency, tokens and the error if any.
- **What each step uses.** Today there is one job (compression). When consolidation exists it may use a different row; the screen should leave room for "used for: compression / consolidation".
- **Cost:** model calls and tokens per day and per hour of work, as a chart over 30 days; a table per provider, with the share that went to backups.
- **Parked batches:** why each failed, retry, discard.
- States to draw: no provider connected ("capturing, not compressing" — with one button to connect); main is down and a backup is carrying the load (a warning, not an error); every row unavailable.
- In a `work` space the same screen lists only providers connected in that space; nothing is inherited from `personal`.

#### 9. Privacy

- Redaction: hits per rule over the last 30 days (counts only — never the secret).
- A **test box**: paste text, see what would be stored. Runs locally.
- Repositories this space refuses (`deny_remotes` patterns), with a field to test a repository URL against them.
- Retention of raw events; "delete all raw events now".
- Disk-encryption status of this machine.

#### 9a. Security

- The number of closed sessions, a square for each, and how many there are of each reason: being checked, touched something closed, not checked, reason unknown. The server names the 500 newest and only counts the rest, so the rest are a group of their own ("older, not shown") and not a guess at their reasons.
- Closed sessions, newest first: the name its agent shows it by, else what the memory has of it, else its first prompt, "Started by a program" when nobody asked anything, and only then `Session` and the start of its id; the agent, the project or folder, when it was closed, the start of its id (the bot's messages have it too) and why, with the rule. The name, the folder and the prompt come from the agent's own transcript, read when the page asks and written nowhere. A long path keeps its last part in sight; "Show all" gives the whole of it.
- "Open session" asks once, in the row: the session reads the memory again, its further work is recorded with what it remembers from the closed place, and what it did while closed is not added. The row stays and says that it is open. A failure is said in the row, and the button becomes "Try again".
- One that is still being checked has no button: it opens by itself, and the list is asked for again every 5 seconds while there is one, and every 30 otherwise.
- Those an older version closed without a reason are one line under the rest, folded, and all those a program started, whatever closed them (an app's own wake-ups: 52 of 62 on one machine), are another; up to 8 of them are shown at once when there is nothing else.
- What is closed off: the folders (`deny_paths`) and the repositories (`deny_remotes`) side by side, read only, each with the number of sessions it closed ("of those shown" when the list is cut). Repositories are changed in Settings, folders by hand in the space's `config`: "Edited in the settings file" shows its path.
- Loading, a page that did not load (with "Try again"), no closed sessions, and nothing closed off each have a state of their own. The layout follows the width of the page's own column: one column up to 640 px.
- Telegram (DESIGN.md §10.5), under the rest, with requests and failures of its own: when `/api/telegram` does not answer, the card says so and the page works.
  - Not connected: what it is for, a picture of a message, "Connect". It says that paths, project names and text never go to Telegram, and that whoever holds the unlocked phone can open a closed session.
  - Three steps, each with "Stop", which disconnects: the bot's key; the code to send to the bot, with its time; who sent it, and "Is this you?". The third comes by itself, so it takes neither the focus to "Yes" nor a click made within 0.6 s of it. The sender's name is a stranger's: shown as text, on one line, 48 characters, without characters that hide or turn text.
  - The key leaves its field before the answer comes and is not shown again, whatever the answer is. It is in no signal of the page, no address and no storage of the browser.
  - Connected: the bot, the account, the computer, the last contact, a switch for the messages, the last five decisions from the phone, a test message, and "Disconnect", which asks once. No connection, a bot another computer uses, and a key Telegram no longer accepts are three different texts; for the last two it offers to disconnect.
  - The state is asked for every 2 seconds during the steps, every 15 once connected, and never without a bot. While it waits for the code, it also says when Telegram cannot be reached. A new decision asks for the closed sessions again.

#### 10. Settings

- Agents: Claude Code and Codex, each with **installed / not installed / installed for another space**, install and uninstall. Uninstall lists exactly what will be removed.
- Language, theme.
- Quality: the latest eval reports (hook latency table, recall, record audit) as read-only tables.
- About: version, data directory, space id.

### A.6 Flows to design end to end

1. **First run.** Open UI → no space → name it → install hooks into an agent → choose a model backend (or "later") → done, with the local-only state explained. Three screens at most.
2. **Add a machine.** Machines → Add → a pairing string is shown once, masked by default, with copy and a countdown before it is hidden; plain warning that the string is the key. On the new machine: paste → check → first sync with progress → done.
3. **Add a server over SSH.** Storage → Add → Server: host, user, port → *Check* runs visible steps (reachable · key login works · OS and architecture detected · free space · a port or a tunnel is available) → *Install* shows each step as it runs (copy the server program · create its data folder · register it to start on boot · start · health check) → the store is connected and the first upload runs. Every failed step shows the command that failed and its output, and *Install* can be re-run safely. Updating and removing the server are the same checklist component.
4. **Share a project.** Project → Share → choose or create a share → choose what is shared (records / records and summaries) → preview: "*N* records will become readable by *names*" with a sample → confirm → invite string for the friend (same component as pairing).
5. **Join a share.** Sharing → Join → paste the invite → see who shares, which projects, what is shared → choose which of *my* projects I share back (default: none) → confirm.
6. **Rotate a key / remove a machine or a member.** Explain in one paragraph what happens (new key, re-upload, others must re-pair or are cut off; what was already received cannot be taken back) → type the space or share name to confirm → progress → new pairing string.
8. **Connect a model provider.** Models → Connect → choose the kind.
   - *API key:* address and key → probe → pick a model from the returned list → place it in the chain (main or backup).
   - *Subscription:* the UI checks that the provider's program is installed and signed in and shows the account; if a long-lived token is needed it shows the one command to run in a terminal and a field to paste the result into. The UI never asks for the account's password.
   - Ends with a probe result and the row visible in the chain.
7. **Fix memory.** From a wrong answer to the record: search → open → edit or delete → see that the session-start block changed.

### A.7 Components

Space badge · health dot and status block · attention row with inline action · data table (sortable, filterable, keyboard rows) · filter bar with removable chips · record row · session row · event row with expandable redacted content · provenance marks (machine, agent, origin, author) · kind tags · text diff · secret field (masked, reveal with timeout, copy) · checklist with step states (pending / running / ok / failed with output) · confirmation dialog with typed name · side panel · toast · empty / error / stale states · small bar and line charts drawn without a library.

---

## B. What this changes in the design, and what must be decided

### B.1 Fits the current design as it is

- **A local web server in Rust, std only.** An HTTP/1.1 server on `std::net` is written here, like the JSON parser. The page is HTML, CSS and plain JavaScript embedded in the binary: no framework, no npm, nothing fetched — "no foreign code" applies to the browser side too.
- **Not a daemon.** Started on demand, stops when idle. DESIGN.md §0 property 2 holds.
- **One process, one space.** That is why the UI cannot switch spaces in place.
- **Sessions from other machines.** Session summaries and records are already synced. A small synced `machine` record (name, OS, version, last seen) is the only addition.
- **Replaces DESIGN.md §10.4.** The Claude Desktop status mod becomes a thin view of the same `status` data, or is dropped.

Security of a localhost UI — it reads all of a space's memory and can change settings, so:

- binds to `127.0.0.1` only, on a random port;
- a random token per launch, kept in a cookie after the first request; every request without it is refused. The browser is not handed the token in its arguments, which other users of the machine can read: it opens an owner-only file, `state/ui-open-<port>.html`, that leads to the address. The file is removed when the browser arrives, after five minutes, or when the server stops by itself. The address is also printed, to be opened by hand;
- `Host` is checked on every request, and `Origin` whenever the browser sends one, so another website cannot drive it (DNS rebinding, cross-site requests);
- only requests that carry the token count against the 30-minute idle stop;
- known limit: a cookie does not tell ports apart, so the browser also sends it to another server on `127.0.0.1` that the person visits; the program listening there receives the token and can use this UI until it stops;
- a strict content-security policy: no inline script, no remote sources;
- secrets typed into the UI (bucket credentials, API keys) go straight to the OS key store and are never sent back to the page.

### B.2 Changes the current design

1. **"Add a server over SSH" — the owner chose a real server (B.3.1).** DESIGN.md §6.1 rejected running our own relay; this reverses it, so the costs are stated here plainly.
   - **What the server is.** A `quipu serve` process on the host that stores and hands out encrypted packs. Encryption stays on the machines, so the server never has a key and cannot read, search or merge anything. Its "database" is the same kind of files the clients keep: per-machine packs and snapshots. No SQL database is needed for what it does.
   - **What it adds over a bucket or a folder:** a token per machine and per share member (a friend needs no login on the host and can be cut off alone); waking the other machines when something new arrives, instead of polling; quotas and a status page for the UI.
   - **What it costs:** a program that must stay running and be updated on a third kind of machine; an open port or a tunnel; and TLS, which may not be written here (B.5.1). The lesson from the earlier setup stands as a requirement: every machine keeps working, fully, when the server is gone, and says so (lessons.md, agentmemory row 6).
   - It sits behind the same four store operations as the bucket, so the clients' sync code does not know which one it talks to, and a bucket remains a valid store.
2. **Sharing with another person** is new and touches the core:
   - A **share** is its own unit with its own key and its own store location — like a space, but holding only the projects its members put into it. The owner's personal space key is never given to anyone. This keeps DESIGN.md's symmetric keys and pairing strings: an invite is a pairing string for the share.
   - Records need an **author** (a person id) beside the machine id.
   - Both people write records about the same project; merge stays last-writer-wins per record, and keyed records (cards, topic records) need a rule for two authors (B.3.4).
   - **Trust.** A friend's records arrive in the owner's sessions as context. That is a wider door than a hostile repository: a compromised friend's machine writes straight into the session-start block. Default proposed: shared records are searchable and labelled, but enter the session-start block only for projects where the owner switched that on.
   - **No take-backs.** Stopping a share stops future records; what the other person already synced stays with them. The UI must say so before the first share.
   - Never shared, whatever the settings: the user card, raw events, prompts, other projects, anything from a `work` space.
   - The store of a share must be reachable by every member, with credentials limited to that share. That is easy with a bucket prefix and its own token, awkward with an SSH folder (the friend would need a login on the host).

### B.3 Decisions for the owner

| # | Question | Proposed | Owner's answer, 2026-11-23 |
|---|---|---|---|
| 1 | "Server over SSH": a folder used through `ssh`, or a real Quipu server process? | A folder | **A real server, from the start** |
| 2 | Which host OS? | Linux only at first | **Linux, macOS and Windows** — given for the folder; for a server process see B.5.2 |
| 3 | Does a friend's record enter the session-start block automatically? | No; search only until switched on per project | **As proposed** |
| 4 | Card and topic records in a shared project: one record for two authors, or one each? | One each, both shown | **As proposed** |
| 5 | What is shared by default: records only, or session summaries too? | Records only | **Records and session summaries** |
| 6 | Sharing from a `work` space? | No | **No, never** |
| 7 | Order: UI before or after the memory works end to end? | After; sharing last | **Memory first** |
| 8 | Interface languages | Russian and English | Not asked; taken as proposed |

Consequence of answer 5: a share shows the other person what you worked on and when, not only what was learned. The share flow (A.6.4) must say this in its preview, and the per-share switch stays so it can be turned off.

### B.4 Out of scope

Accounts and logins, a hosted service, a public URL, mobile, real-time collaboration, comments, roles and permissions inside a share (every member reads and writes), sharing parts of a project, editing another person's records.

### B.5 New questions opened by choosing a server

Not decided. They belong to the step where the server is designed, after the memory works (answer 7).

1. **How the connection is secured.** TLS may not be written here, and `curl` on the client needs something to talk to. Options: (a) the server listens only on the host's loopback and every client reaches it through the system `ssh` as a tunnel — no open port, no certificate, access is the SSH key, but then a friend needs an SSH login after all, which removes the main gain; (b) the host's own web server or proxy terminates TLS in front of `quipu serve` — foreign software on the host and a certificate to keep valid; (c) both: the tunnel for the owner's machines, the proxy only when a share is hosted there. (d) the server uses the TLS library of its own OS through `extern`, the way encryption already uses CommonCrypto and BCrypt — Schannel on Windows, the system framework on macOS, the installed OpenSSL on Linux; no proxy, but three different interfaces and, on Linux, a library that is installed rather than part of the OS. Proposed: (c) first; (d) is the clean long-term answer and needs a line in DEPENDENCIES.md.

   Why "may not be written here": it is the project's own hard rule (CLAUDE.md, DEPENDENCIES.md). It is not a technical impossibility. TLS is a cryptographic protocol — handshake, certificate checking, key exchange, record encryption — where a mistake is silent and total, which is exactly why the rule exists. Using the OS's TLS is allowed by the same rule; writing one is not.
2. **Host OS for the server.** All three were chosen for the folder, where it was nearly free. For a server each OS is its own installer, service manager (systemd, launchd, Windows services) and test matrix. Proposed: Linux first; macOS and Windows hosts only when there is a real one to run it on.
3. **How the program gets onto the host.** Copy a binary built for the host's OS and architecture (needs cross-compilation from the Mac or the PC; std-only Rust makes that feasible, the linker is the open part), or build on the host (needs a Rust toolchain there). Proposed: copy a prebuilt binary; verify its hash on the host before starting it.
4. **What "automatic deployment" may do without asking.** It runs commands as the owner on a remote machine. Proposed: it never uses `sudo` silently; the checklist shows every command before it runs; a service is registered for the user, not system-wide, unless the owner chooses otherwise.
5. **Tokens.** One per machine and per share member, stored on the server only as a hash made by the OS's own library; revocable from the UI.
6. **A bucket stays supported?** Proposed: yes — it is the store that needs nothing to be kept running.

---

## C. The read screens: contract and sample data (2026-11-24)

What can be designed and built now: **Overview** (its Capture, Compression and Store blocks and the attention list), **Sessions**, **Records** with search and record detail, and **About the user**. What cannot yet: the Sync block, the session timeline of raw events, everything on the Models, Sync, Server and Sharing screens that changes something.

### C.1 What is real and what is promised

- **Real today:** the record object of C.3, exactly as printed by `quipu search --json` and `quipu get --json`; the numbers of C.5, printed as text by `quipu status`.
- **Built (2026-11-24):** the local server, `quipu ui --space <name> [--port N] [--assets DIR] [--no-open]` (`src/ui.rs`), with every request of C.2. It differs from the first writing of this part in the ways marked "added" below; nothing was removed.
- **How a page is let in.** The server listens on `127.0.0.1` only, answers only under its own address (`Host` must be `127.0.0.1:<port>` or `localhost:<port>`), and wants a key: the address it prints at start ends in `?key=…`; opening it sets a cookie (`HttpOnly`, `SameSite=Strict`) and redirects to `/`. A request without the cookie gets 403. A page has nothing to do for this; a page opened from a bookmark of `/` after the server was restarted gets 403 and must say "open the address that `quipu ui` printed".
- **What a page may load.** Every answer carries a content policy: scripts, styles, fonts and images only from the server itself, WebAssembly allowed, no inline script. A page that needs a font ships it; nothing is fetched from another host.
- **The page** is `ui/` (Leptos, compiled to WebAssembly; DEPENDENCIES.md). Its built files are looked for in `--assets`, then `QUIPU_UI_DIR`, then `ui/` beside the program, then `ui/dist` of the source tree.
- All sample values below are invented. Real sessions never go into this repository.

### C.2 Requests

All but the last are `GET`, on `127.0.0.1` only, and answer JSON in UTF-8. The space is the one the server was started for; no request names it. An error is `{"error": "one sentence a person can read"}` with status 400, 404 or 500.

| Request | Answers | For |
|---|---|---|
| `/api/status` | C.5; added: `"writer"`, who writes the records (`model`, `labels`, `agent`, `exchanges`); `"machine"`, this machine's id, so a page can say "this machine"; and `"sync"`: `null` for a space that stays on this machine, else `{"store": "folder", "paired": bool, "other_machines": [id], "last_cycle_at": time or null}`; and `"recall"`: `{"days": [[found, opened]] (7, oldest first), "reminders": n}`, searches that found something and how many were followed by opening a record they found | Overview |
| `/api/projects` | `{"projects": [{"key": "github.com/example/shop-api", "records": 41, "sessions": 7, "last_written_at": "2026-11-24T09:12:40Z"}]}`, newest first | project filter, sidebar |
| `/api/search?q=…&project=…&kind=…&limit=…&include_replaced=true` | `{"query", "project", "count", "results": [record]}` — C.4. `project` absent = every project. `limit` 1–50, default 10 | Records |
| `/api/records/<id>` | one record (C.3); `<id>` is the full id or at least its first 6 characters | record detail |
| `/api/records/<id>/history` | `{"id", "two_heads": bool, "versions": [record]}`. Added: every version of the record that the log holds, newest first, each a record of C.3 with `"version"` (what `quipu restore --version` takes) and `"current"`. `two_heads` is true while two of them were written without knowledge of each other and nothing has settled it | record detail, History |
| `/api/records?project=…&kind=…&before=<written_at>&limit=…&include_replaced=true` | `{"count", "total", "kinds": [{"kind", "count"}], "results": [record], "next_before": "…" or null}`, newest first, no search. Session summaries are not in this list. Added: `total` (all that match, on every page), `kinds` (how many of each kind match the other filters: the numbers on the kind filter), `include_replaced` (out-of-date records are left out unless it is `true`). `limit` 1–200, default 50 | Records with an empty search field |
| `/api/sessions?project=…&before=…&limit=…` | `{"sessions": [session], "next_before"}` — C.6 | Sessions |
| `/api/sessions/<session id>` | `{"session": session, "records": [record]}` | session detail |
| `/api/map` | `{"projects": [key], "kinds": [name], "machines": [id], "dots": [[project, kind, machine, written, flags, short_id]]}`. Added for the memory map of the Overview: every live record except session summaries as one short row, oldest first. The first three numbers are places in the three lists; `written` is Unix seconds; `flags` is 1 for out of date plus 2 for doubted. `projects` are in the order of `/api/projects`; `kinds` ends with `other` for a kind this version does not know | Overview, the map |
| `/api/block?project=<key>` | `{"project", "chars", "budget", "block": text or null}`. Added: what an agent is given at the start of a session in that project, as `quipu context` builds it, and how much of its budget it uses | project card |
| `/api/activity` | `{"machines": [id], "hours": [[hour, machine, records]]}`. Added: records written per hour and machine over the last 8 days; `hour` is the Unix second the hour starts at, to be laid out in the viewer's zone | Sessions, the week of squares |
| `/api/calls` | `{"days": [{"day": "2026-11-24", "backend": "ollama:model", "calls", "input_tokens", "output_tokens"}]}`. Added: model calls per UTC day and backend, last 30 days, oldest first; second opinions and failed rounds are not in it | Models and cost |
| `/api/refused?address=<remote or key>` | `{"key": project key or null, "refused": bool, "pattern": the pattern that refuses it or null}`. Added | Privacy, "test a repository address" |
| `/api/closed` | `{"deny_paths", "deny_remotes", "count", "sessions": [{"id", "closed_at", "why": "refused", "unknown", "checking" or "unfinished", "rule", "project", "title"}]}`, newest first, at most 50. Added | Security |
| `/api/permissions` | `{"permissions": [{"id", "state": "waiting", "in_force" or "refused", "title", "what", "session", "at", "replaces": [title]}], "damaged"}`: what captured rules would let an agent do without asking (DESIGN.md §3.10), waiting first |
| `POST /api/permissions/answer` | `id` (full) and `yes` (true or false), with the page's token; answers with the list as it is then |
| `POST /api/sessions/reopen`, `{"token", "id"}` | `{"ok": true}`; 404 when that session is not closed. Added | Security, "open session" |
| `/api/about` | `{"version", "space", "data_dir", "machine", "language", "deny_remotes": [pattern], "second_opinion", "event_retention_days", "idle_minutes"}`. Added | Privacy, Settings |
| `POST /api/redact`, the text as the body (at most 64 KiB) | `{"text": the same text as it would be stored}`. Added, and the one request that is not a `GET`: a pasted text must not sit in an address. It stores nothing | Privacy, "try it" |
| `/api/user` | `{"count", "results": [record]}`: the records about the user, rules (`preference`) first | About the user |

Lists page by time, not by number: pass `next_before` as `before`. `next_before` is `null` on the last page. A page ends on a whole second, so it may hold a few more items than `limit`.

In a session, `first_at` and `last_at` are the times of its first and last record for a finished session (records are written when a turn ends, so `first_at` is somewhat later than the session's real start), and the times of its captured events while it is running, waiting or parked. `machine` is `null` for a session with nothing recorded yet. Sessions with nothing recorded yet lead the first page.

### C.3 The record

| Field | Type | Meaning, and what to do with it |
|---|---|---|
| `id` | 32 hex characters | The record. Stable for ever; a new version of a record keeps it |
| `short_id` | 8 characters | What is shown and what an agent quotes: `#7d03c332` |
| `kind` | one of `decision`, `architecture`, `bugfix`, `feature`, `refactor`, `config`, `pattern`, `discovery`, `learning`, `preference`, `user_fact`, `summary` | The tag on a row. `summary` is a session's summary and has `summary` (below) |
| `origin` | `captured` or `agent` | `captured`: written by the memory from a session. `agent`: written by hand with `quipu add`; the memory never overwrites it. Mark the second |
| `scope` | `project` or `user` | `user`: about the person, shown in every project; `project` is then `@user` |
| `project` | text | `host/owner/repo`; empty when the session was outside any repository |
| `session` | text | The session it came from; empty for one written by hand |
| `ends_when` | string | Event ending a temporary record; empty for a lasting record |
| `confirmed_at` | UTC timestamp or null | Last confirmation of a temporary record |
| `written_at` | `2026-11-24T09:12:40Z` | UTC. Show in the viewer's zone |
| `machine` | 16 hex characters | Which machine wrote it. Names for machines come with sync; until then show the first 4 characters |
| `title` | up to 120 characters, one line | |
| `what` | text, usually 300–900 characters, at most about 1,800; may hold line breaks and `code` in backquotes | The body |
| `why`, `where`, `learned` | text, often empty | Shown only when not empty. `where` is usually a path or a command |
| `keywords` | up to 8 short strings, some not in English | Chips |
| `topic_key` | text such as `decision/hook-fsync`, usually empty | When set, the record is one that gets revised: later versions replace it under the same id |
| `sources` | list of strings | How many events it rests on. The events themselves are not served yet: show the count only |
| `recorded_again` | number | The same fact was written again this many times. Show as "seen ×N" when above 0 |
| `replaces` | list of ids | Records this one made out of date |
| `replaced_by` | id or `null` | Not `null`: **out of date**. Struck-through style, and a link to the record that replaced it |
| `deleted` | boolean | A tombstone; normally never returned |
| `doubted` | boolean | A second opinion doubted that the record is worth keeping. It is kept and found, ranked lower, and left out of what an agent is shown at the start of a session. Draw it quieter than a normal row, with a small mark and a tooltip that says so; never hide it |
| `found_by` | `exact`, `all words`, `any word`, `fragments`, or `null` outside a search | How a search found it. The last two are weak matches: say so above the results (A.5, screen 3) |
| `summary` | only when `kind` is `summary`: `{"goal": [..], "discoveries": [..], "accomplished": [..], "next_steps": [..], "files": [..]}` | Each a list of single-line strings; a section with nothing in it is absent. At most 8, 8, 5 and 12 items, each up to 320 characters; `goal` has one |

Three states of a row to draw, and their combinations: current, out of date (`replaced_by`), doubted (`doubted`). A record can be both doubted and out of date.

### C.4 Sample: a search

`/api/search?q=staging%20database%20port&project=github.com/example/shop-api`

```json
{
  "query": "staging database port",
  "project": "github.com/example/shop-api",
  "count": 4,
  "results": [
    {
      "id": "7d03c3321f5a4e0b9c6d2a8b4e1f0a37", "short_id": "7d03c332",
      "kind": "config", "origin": "captured", "scope": "project",
      "project": "github.com/example/shop-api",
      "session": "11111111-1111-4111-8111-111111111111",
      "written_at": "2026-11-24T09:12:40Z", "machine": "aaaa1111bbbb2222",
      "title": "Staging database listens on 6432 because 5432 is taken by the local Postgres",
      "what": "The staging database is reached on port 6432. Port 5432 on the staging host is occupied by a Postgres that the host's own monitoring uses, so the application's instance was moved. `DATABASE_URL` in `deploy/staging.env` carries the port; the default in `config/database.rs` is still 5432 and is wrong for staging.",
      "why": "Two instances cannot share 5432, and the monitoring one was there first.",
      "where": "deploy/staging.env, config/database.rs",
      "learned": "",
      "keywords": ["staging", "postgres port", "6432", "DATABASE_URL", "порт базы"],
      "topic_key": "config/staging-database", "sources": ["01795440861760420000-73173-cb65"],
      "recorded_again": 2, "replaces": ["a1c09e5577d2403fb1e86a3c2d9f4b10"], "replaced_by": null,
      "deleted": false, "doubted": false, "found_by": "all words"
    },
    {
      "id": "a1c09e5577d2403fb1e86a3c2d9f4b10", "short_id": "a1c09e55",
      "kind": "config", "origin": "captured", "scope": "project",
      "project": "github.com/example/shop-api",
      "session": "22222222-2222-4222-8222-222222222222",
      "written_at": "2026-11-17T16:03:11Z", "machine": "aaaa1111bbbb2222",
      "title": "Staging database uses the default port 5432",
      "what": "The staging database is reached on the default Postgres port.",
      "why": "", "where": "deploy/staging.env", "learned": "",
      "keywords": ["staging", "postgres port"], "topic_key": "", "sources": [],
      "recorded_again": 0, "replaces": [], "replaced_by": "7d03c3321f5a4e0b9c6d2a8b4e1f0a37",
      "deleted": false, "doubted": false, "found_by": "all words"
    },
    {
      "id": "c4e81b06d39a4f7285b0e7d61a2c9f55", "short_id": "c4e81b06",
      "kind": "discovery", "origin": "captured", "scope": "project",
      "project": "github.com/example/shop-api",
      "session": "11111111-1111-4111-8111-111111111111",
      "written_at": "2026-11-24T09:10:02Z", "machine": "aaaa1111bbbb2222",
      "title": "Staging database answered in 41 ms on the first connection of the day",
      "what": "A single connection to the staging database on 2026-11-24 took 41 ms.",
      "why": "", "where": "", "learned": "",
      "keywords": ["staging", "latency"], "topic_key": "", "sources": ["01795440861763720000-73174-3d21"],
      "recorded_again": 0, "replaces": [], "replaced_by": null,
      "deleted": false, "doubted": true, "found_by": "any word"
    },
    {
      "id": "0f3b7a9e2c614d58a7e0b1c3d5f79a21", "short_id": "0f3b7a9e",
      "kind": "preference", "origin": "captured", "scope": "user",
      "project": "@user", "session": "33333333-3333-4333-8333-333333333333",
      "written_at": "2026-11-10T08:45:00Z", "machine": "cccc3333dddd4444",
      "title": "Never change a staging or production database without asking first",
      "what": "The user wants to be asked before any command that writes to the staging or production database, migrations included.",
      "why": "", "where": "", "learned": "",
      "keywords": ["database", "ask first", "не трогать базу без спроса"], "topic_key": "pref/database-writes",
      "sources": [], "recorded_again": 1, "replaces": [], "replaced_by": null,
      "deleted": false, "doubted": false, "found_by": "any word"
    }
  ]
}
```

Four cases in one answer: a current record that replaced another; the one it replaced; a doubted record found by a weak match; a rule about the user, from another machine, found although the search was for one project.

Also draw: **no results** (`"count": 0, "results": []` — offer the search in every project); **a record written by hand** (`"origin": "agent"`, `"session": ""`, `"sources": []`); **a record with no project** (`"project": ""`).

### C.5 Sample: status

Healthy:

```json
{
  "space": "personal",
  "capture": { "waiting": 0, "oldest_waiting_at": null, "parked": 0 },
  "compression": {
    "last_24h": { "records": 37, "calls": 21, "input_tokens": 168400, "cached_tokens": 0, "output_tokens": 24100, "failed_rounds": 0 },
    "second_opinion": { "name": "openrouter:nace-ai/drex-max", "judged": 33, "doubted": 5 }
  },
  "models": [
    { "name": "ollama:deepseek-v4.1-flash", "role": "main", "state": "ready", "calls_this_hour": 4, "hourly_limit": null, "detail": "" },
    { "name": "codex:gpt-6.1-terra", "role": "backup 1", "state": "ready", "calls_this_hour": 0, "hourly_limit": 20, "detail": "" }
  ],
  "store": { "records": 1284, "exchanges": 0, "projects": 9, "index_files": 3, "segments_not_indexed": 2, "damaged": 0 },
  "problems": []
}
```

With something wrong — the same shape, and `problems` filled. Each problem is a sentence and, where there is one, the thing to do:

```json
{
  "space": "personal",
  "capture": { "waiting": 212, "oldest_waiting_at": "2026-11-24T07:02:11Z", "parked": 2 },
  "compression": {
    "last_24h": { "records": 0, "calls": 0, "input_tokens": 0, "cached_tokens": 0, "output_tokens": 0, "failed_rounds": 14 },
    "second_opinion": null
  },
  "models": [
    { "name": "ollama:deepseek-v4.1-flash", "role": "main", "state": "waiting", "until": "2026-11-24T10:20:00Z", "calls_this_hour": 0, "hourly_limit": null, "detail": "curl failed: connection timed out" },
    { "name": "codex:gpt-6.1-terra", "role": "backup 1", "state": "switched_off", "until": "2026-11-25T09:40:00Z", "calls_this_hour": 0, "hourly_limit": 20, "detail": "model not found: gpt-6.1-terra" }
  ],
  "store": { "records": 1284, "exchanges": 0, "projects": 9, "index_files": 3, "segments_not_indexed": 2, "damaged": 1 },
  "problems": [
    { "what": "No model can be reached, so 212 captured events are waiting and only what was asked and answered is being recorded.", "action": "models" },
    { "what": "2 sessions could not be turned into records and were set aside.", "action": "retry_parked" },
    { "what": "1 part(s) of the log are damaged and were read only in part.", "action": null }
  ]
}
```

A model that waits after a failure also has `failed_at`. When a usage limit is why, it has `limit`: `window` (`5-hour`, `daily`, `weekly`, `monthly` or empty), `seconds` (how long that limit lasts, 0 when not known), `resets_at` (absent when the provider did not say) and `link` (where it can be lifted sooner, or empty).

`state` of a model is `ready`, `waiting` (a passing failure or a rate limit; `until` says when it is tried again) or `switched_off` (its provider said the model is gone; tried again after a day). A space with `"models": []` is "capturing, not compressing". The two actions are buttons that will exist; draw them, disabled for now.

### C.6 Sample: sessions

```json
{
  "sessions": [
    {
      "id": "11111111-1111-4111-8111-111111111111",
      "project": "github.com/example/shop-api",
      "machine": "aaaa1111bbbb2222",
      "first_at": "2026-11-24T08:31:05Z", "last_at": "2026-11-24T09:12:40Z",
      "state": "done",
      "records": 6,
      "summary": {
        "goal": ["Move the staging database off port 5432 and make the deploy script follow"],
        "discoveries": [
          "The staging host runs a second Postgres for its own monitoring, on 5432.",
          "The deploy script read the port from `config/database.rs`, not from the environment."
        ],
        "accomplished": [
          "Moved the application's instance to 6432 and set `DATABASE_URL` in `deploy/staging.env`.",
          "Made the deploy script take the port from the environment."
        ],
        "next_steps": ["Change the default in `config/database.rs`, or remove it."],
        "files": ["deploy/staging.env", "deploy/run.sh", "config/database.rs"]
      }
    },
    {
      "id": "44444444-4444-4444-8444-444444444444",
      "project": "github.com/example/shop-api",
      "machine": "aaaa1111bbbb2222",
      "first_at": "2026-11-24T09:40:00Z", "last_at": "2026-11-24T09:58:12Z",
      "state": "running", "records": 0, "summary": null
    },
    {
      "id": "55555555-5555-4555-8555-555555555555",
      "project": "",
      "machine": "cccc3333dddd4444",
      "first_at": "2026-11-22T19:02:44Z", "last_at": "2026-11-22T19:20:09Z",
      "state": "parked", "records": 0, "summary": null
    }
  ],
  "next_before": null
}
```

`state`: `running` (events in the last half hour, turn not ended), `waiting` (captured, not yet turned into records), `unfinished` (waiting with neither a turn's end nor a change of a file among its events: the drain takes it a day after the newest one), `done`, `parked` (failed three times and set aside). A session has no title of its own: use the summary's goal, and for one without a summary "Session of 24 Nov, 09:40" with its state.

Not in a session yet, though A.5 lists them: the agent (Claude Code or Codex), the duration as such (use `last_at − first_at`), the cost of the session, and the timeline. Leave room; do not draw data for them.

### C.7 Sizes and edges to design for

- **How much there is.** Six long sessions produce about 250 records and 6 summaries. A year of daily use is tens of thousands of records and a few thousand sessions: every list pages, nothing loads whole.
- **How long.** A title fits one line of a wide table and wraps on a narrow one. `what` is a paragraph or three, with `code` spans and sometimes a list. A summary has up to 33 items in all.
- **Languages.** Records are written in one language per space (English by default); `keywords` mix languages; search queries come in any. Nothing may assume Latin text or a fixed width per character.
- **Text is data.** A record's text can hold anything a session touched, markup included. Render it as text, never as HTML; backquoted spans may be shown as code.
- **Secrets.** Where a secret was removed the text says `[SECRET:password-prose]` or the like. Show it as a small neutral chip, not as an error.
- **Empty.** A new space has no records, no sessions and no projects; a project can have sessions and no records yet.
- **Slow and broken.** Search answers in milliseconds, so no spinner on typing; the server not answering at all (the program was closed) is the state to draw, with what to run to start it again.

### C.8 The requests about the store (2026-12-01)

Built in `src/ui/store.rs`. These are the first requests that change the machine. Each is sent with POST and a JSON body that carries `"token"`, the value `GET /api/store` gave: the cookie alone is not enough, so a page of another site cannot make the browser send one. A wrong or missing token is 403 and nothing happens.

| Request | Answers |
|---|---|
| `GET /api/store` | `token`, `space`, `work`, `space_bytes`, `records`, and `store`: `null`, or `kind` (`folder`/`s3`), `path` or `endpoint`/`bucket`/`region`/`prefix`, `access_key_tail` (four characters), `paired`, `other_machines`, `used_bytes` (a folder only), `last_cycle_at`, `pending_packs`, `own_packs`, `error` (`null` or `kind`: `keys`/`gone`/`network`/`other`, and `text`). No request goes to the store for this. |
| `POST /api/store/check` | Body: `kind: "s3"` with `endpoint`, `bucket`, `region`, `prefix`, `access_key`, `secret`; or `kind: "folder"` with `path`; or `current: true`. Answer: `lines` (`step`, `ok`, `detail`), up to the first that failed; `found` (`empty`/`this`/`other`/`foreign`, `machines`, `packs`); `trouble`. Writes nothing on this machine. |
| `POST /api/store/connect` | The same body and `anyway` (connect although the store holds files that are not ours). Checks again; only then writes the config line and the bucket's keys, gives the space its key, and starts the first cycle. `ok: false` comes with the check's lines. |
| `POST /api/store/keys` | `access_key`, `secret`: checked against the bucket first; the old keys stay until the check passes. 409 if the store was changed while the keys were checked; nothing is kept. |
| `POST /api/store/disconnect` | Removes the config line, the bucket's keys and the sync cursors. Deletes nothing in the store or the memory; the space keeps its key. |
| `POST /api/pair/show` | `string`: the pairing string, which is the key to the space. Refused without a store. |
| `GET /api/machines` | `this`, `paired`, `store`, and `machines`: `id`, `this`, `records`, `last_at`, `received_packs`. A machine has no name or operating system in the data. |

| `GET /api/models/keys` | `token`, `chain_empty`, and `keys`: for each key a model of the chain needs: `name`, `label`, `models`, `set` (found anywhere), `source` (`environment`/`file`), `in_file` (saved where a hook started by an agent finds it). Never a value. |
| `POST /api/models/key` | `name` (one a model needs) and `value`: tried with one real request to the provider first, kept in the space's credentials file (mode 0600) only if the provider takes it. Answer: `ok` and `probes` (`model`, `ok`, `ms`, `said`; the key itself is cut out of any text). |

| `GET /api/models/chain` | `token` and `lines`: the config's model lines in order, each `index`, `text`, `kind`, `model`, `name` (`kind:model`), `custom` (has options the page may not write). |
| `POST /api/models/chain` | `items`, the whole new list: `{"keep": n}` (a line as it is) or `{"kind","model","effort","hourly"}` for a new one. Only `ollama`, `claude` and `codex` with one plain word and an hourly limit can be written; a line with `url=`, `program=`, `config_dir=` or the `command` kind can only be kept, moved or removed, because those send text or start a program elsewhere. |
| `POST /api/models/probe` | `model` (`kind:name`, or none for all): one real request each. Answer `results`: `model`, `ok`, `ms`, `input`, `output`, `said`. |
| `POST /api/models/switch` | `model`, `on`: puts a model out of use by hand (it stays off until switched on) or back. |

| `GET /api/resources` | What Quipu takes on this machine: `os`, `version`, `processes` (three: `ui`, `mcp`, `background`: `count`, `rss_bytes`, `longest_up_secs`), `memory_bytes`, `disk` (`index`, `log`, `state`, `queue`, `program`), `records_by_hour` (24, newest last), `model_calls`, `tokens_in`, `tokens_out`, `index_bloated`. |
| `POST /api/index/rebuild` | Throws the search index away and builds it again from the log. |
| `POST /api/store/rotate` | `name` (the space's name, typed to confirm): a new key, everything written again under it. 409 "A sync is running" while a cycle holds the space. The new string is then fetched with `POST /api/pair/show`. |
| `GET /api/settings` | `token`, `space`, `work`, `language` (`code`, `name`, `options`), `writer` and `helper_commands` (`name`, `options`, `value` as the settings file has it, `problem`), `pace` (`minutes`, 0 for off, `max`, `value`, `problem`), `start_chars` (`value`, `min`, `max`), `arrival` (true or false), `second_opinion` (`on`, `service`, `model`, `threshold`, `services`, `key_set`, `problem`), `deny` (the kept-out patterns). |
| `POST /api/settings/language`, `/writer`, `/second-opinion`, `/deny` | `code`; `name` (one of `options`); `on`, `service`, `model`, `threshold` (never on in a `work` space; its key joins the keys card); `patterns` (the whole list, lower-cased, de-duplicated). Written at once. |
| `POST /api/settings/pace`, `/start-chars`, `/helper-commands`, `/arrival` | `minutes`; `chars`; `name` (one of `options`); `on`. The default takes the line out of the config. |
| `GET /api/import/waiting` | Imported records that wait for a translation: `count`, `language` (of the space), `command` (what hands them out). |
| `GET /api/agents`, `POST /api/agents/install`, `/uninstall` | Where capture is installed for Claude Code and Codex (`installed`, `any`, `captures`: its hooks are whole, run a program that is there and write to this space, `elsewhere`: the other space it works for, `hooks.found` of `expected`, `mcp`, `paragraph`); install and uninstall put in or take out exactly three things, told by their mark, the changed files copied to `state/agent-backups` first. |
| `GET /api/quality` | The last measurements, read only: hook ms per event, recall, record audit (a snapshot, or the space's own `quality.json`). |

A secret typed into the page goes once, in a request's body, to the owner-only file, and is in no answer. What is typed wrongly (an endpoint that is not `https://host`, a key with a line break) is refused with 400 before any request leaves the machine.

## D. Connecting a bucket from the interface (2026-12-01)

The brief for this design is a file of its own, readable without the rest: [UI-BUCKET.md](UI-BUCKET.md).
