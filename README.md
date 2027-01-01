<h1 align="center">
  <img src="assets/logo.svg" alt="Quipu logo" width="64" valign="middle"> Quipu
</h1>

<p align="center">
  <img alt="macOS, Windows and Linux" src="https://img.shields.io/badge/platform-macOS%20%7C%20Windows%20%7C%20Linux-d97706?style=flat-square&labelColor=1c1917">
  <img alt="Written in Rust 1.100" src="https://img.shields.io/badge/Rust-1.100-d97706?style=flat-square&logo=rust&logoColor=white&labelColor=1c1917">
  <img alt="License: MIT or Apache-2.0" src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-d97706?style=flat-square&labelColor=1c1917">
  <a href="DEPENDENCIES.md"><img alt="The memory core has zero dependencies" src="https://img.shields.io/badge/dependencies-0-d97706?style=flat-square&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/actions/workflows/ci.yml"><img alt="CI status" src="https://img.shields.io/github/actions/workflow/status/limeflash/quipu/ci.yml?style=flat-square&label=CI&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/limeflash/quipu?style=flat-square&label=release&color=d97706&labelColor=1c1917"></a>
  <a href="https://github.com/limeflash/quipu/releases"><img alt="Downloads of every release" src="https://img.shields.io/github/downloads/limeflash/quipu/total?style=flat-square&color=d97706&labelColor=1c1917"></a>
</p>

<p align="center">
  <sub>English · <a href="README.ru.md">Русский</a> · <a href="README.zh.md">简体中文</a> · <a href="README.ja.md">日本語</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a></sub>
</p>

<h2 align="center">A memory for coding agents that writes itself.</h2>

<p align="center">
  Quipu records what Claude Code, Codex, OpenCode and Mistral Vibe do, turns it into a few searchable records, and hands them back in the next session, on any of your machines. One Rust binary on the standard library alone: no crates, no server, no daemon. Secrets are removed before anything reaches the disk, and work never mixes with personal.
</p>

<h3 align="center"><a href="https://github.com/limeflash/quipu/releases"><ins>Download Quipu</ins></a> &nbsp;·&nbsp; <a href="#install"><ins>Install</ins></a> &nbsp;·&nbsp; <a href="#features"><ins>Take the tour →</ins></a></h3>

https://github.com/user-attachments/assets/837f31e0-7345-49e3-ae28-b8124a582515

<p align="center">
  <picture>
    <img src="docs/screenshots/overview.webp" width="960" alt="The Overview page of Quipu's local web interface: two permissions that wait for an answer, records by project as a map of dots, and how often agents used the memory this week">
  </picture>
</p>

<p align="center"><sub>Every picture on this page is drawn from a demo space (<a href="scripts/readme-shots.py">scripts/readme-shots.py</a>).</sub></p>

> A *quipu* is the Inca record of knotted cords: memory kept without writing.

## Features

<table>
<tr>
<td width="50%" valign="middle">

### It writes itself

The agent's hooks pass every prompt, tool call and turn end to Quipu. A background drain gives them to a model of your choice, which writes a few records: decisions, bug causes, configs, summaries. Nobody has to remember to save.

[Source →](src/drain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/records.webp" width="100%" alt="The Records page: a list of records, each with its kind, such as decision, bug or config, its title and its project"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Capture that never gets in the way

The hook strips secrets, writes one file to a local spool and exits in a few milliseconds. It never touches the network, so a slow model or a dead connection cannot hold the agent up.

[Source →](src/hook.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/sessions.webp" width="100%" alt="The Sessions page: a heat map of the week by day and hour, and under it the list of sessions"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Search that says how it found things

A new session starts with a short memory block; after that the agent searches through MCP tools. Search steps down a ladder (exact id, all words, any word, trigrams) and labels every hit with the step that found it.

[Source →](src/search.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/search.webp" width="100%" alt="Search results: each one shows a preview of the record and a label saying how it was found"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### The same memory on every machine

Records travel as sealed packs through any S3-compatible bucket or a shared folder. They are encrypted end to end by the OS's own cryptography, so the store only ever holds ciphertext. A second machine joins with one pairing string.

[Source →](src/sync.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/machines.webp" width="100%" alt="The Machines page with two machines of one space, one marked macOS and one marked Windows"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### One click per agent

`quipu ui` opens a local page to read and manage the memory. Under Settings, press Install for Claude Code, Codex, OpenCode, Mistral Vibe or Google Antigravity: hooks, the MCP server and a paragraph in the agent's instructions, with a backup of what was there.

[Source →](src/agents.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/settings.webp" width="100%" alt="The Agents section of Settings: five rows for Claude Code, Codex, OpenCode, Mistral Vibe and Antigravity, each with an Install button"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### You choose who writes

A model by default: decisions, lessons, fixes and a summary. Or keep the conversations alone and call no model at all. Each choice shows what it keeps of the same piece of work and what it costs.

[Source →](src/writer.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/writing.webp" width="100%" alt="The Writing section of Settings: four tiles, a model, conversations with search words, conversations with the agent's own notes, conversations only, and an example of what is kept"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### A permission waits for your yes

“Just push it to main” said once is not a rule for ever. What sounds like a lasting permission is held apart, no agent sees it, and it starts to work only when you allow it.

[Source →](src/permission.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/permissions.webp" width="100%" alt="The Permissions card: two permissions not in force, each with the person's words, where it would hold, and the buttons Don't allow and Allow"></picture>
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Models in a chain, with limits

Models are tried from the top down until one answers. Each can have its own limit of calls an hour and a day, and the page shows how much of it is used.

[Source →](src/chain.rs)

</td>
<td width="50%">
<picture><img src="docs/screenshots/models.webp" width="100%" alt="The Models and cost page: a main model and a backup with its limits of calls, and the calls per day"></picture>
</td>
</tr>
</table>

Also:

- **History, not overwrites.** Records are versioned: `quipu history` lists every version, `quipu restore` brings one back, `quipu forget` takes a record out of every answer on every machine and keeps its text in the history; `quipu erase` removes the text itself, for good.
- **Work and personal apart by construction.** A *space* is its own directory, key, store and model chain. A process opens exactly one, and every command takes `--space` with no default. Deny lists (`deny_remotes`, `deny_paths`) drop events from repositories that must not be there, before disk.
- **Closed sessions.** A session that names a refused folder or repository is closed: it gets nothing from the memory and is not recorded, whatever it does next. `quipu status` lists closed sessions with the time and the rule. A call that could not be checked in time closes its session only until a process of its own has checked it, seconds as a rule. A new session has the memory at once; to open a closed one, its owner presses *Open session* on the Security page, or runs `quipu reopen --space <name> <session>` in a terminal. Away from the computer it can be done from a phone: connect a Telegram bot of your own on the same page, and it writes when a session is closed and opens it when you say so. No path, project or text of the work goes to Telegram.
- **Zero crates in the memory.** Storage, index, full-text search, JSON, the MCP server and the HTTP server behind the page are written here on `std`. HTTPS goes through the system `curl`.
- **No cryptography written here.** Encryption is the OS's: CommonCrypto on macOS, BCrypt (CNG) on Windows, OpenSSL's `libcrypto` on Linux, called through `extern`. The key is a private file in the space's folder, `sync.key`. A backup is a copy of the folder `~/.quipu`, keys included.
- **macOS, Windows and Linux are all first-class.** A test that passes on only some of them is a bug.

The one exception to "zero crates" is the page itself: `ui/` is a separate package (Leptos, compiled to WebAssembly) that the memory binary neither links nor depends on. See [DEPENDENCIES.md](DEPENDENCIES.md).

## Memory for your own app

Quipu is for coding agents. For the assistant inside your app or site there is a separate module, **[quipu-embed](https://github.com/limeflash/quipu-embed)**: one WebAssembly file and a thin JavaScript wrapper, no dependencies. It remembers what a person tells the assistant, as separate notes that the person can see, change and undo. The notes live in your database, and the model is called with your key. It is an early version: its API will change until 1.0.

## Numbers

Every quality claim is a number from the built-in harness (`quipu eval`). These were **measured on the author's own real sessions; the eval set is private**. The baseline is the memory Quipu replaced, a fork of [engram](https://github.com/Gentleman-Programming/engram).

| | Quipu | Baseline |
|---|---|---|
| Hook latency, p50 / p95, Windows (Edit, 4 KB) | 8.4 / 9.4 ms | 41 / 46 ms |
| Hook latency, macOS, every event class | 2.5–3.9 ms p50, under 5 ms p95 | not measured |
| Search p95, 20,000 / 100,000 records, Windows | 0.77 / 2.49 ms | not measured |
| Redaction: 28 seeded secrets × 4 entry points | 0 reached disk; 0 false positives of 31 | not measured |
| Recall: correct / partial / wrong / not found | 146 / 34 / 29 / 31 of 240 | 21 / 20 / 0 / 7 of 48 |
| Record audit of 60: useful / noise / duplicate | 46 / 14 / 0 | 45 / 11 / 4 |
| Model calls and input tokens | 156 calls (1.32 per turn), 1.07 M tokens for 118 turns | 112 calls, 0.72 M tokens a day |
| Keyword search: answer in the first 5 results | 92 % | not measured |

Read them honestly:

- **Recall, audit and cost are not like-for-like.** The baseline's numbers come from another corpus and protocol, so they show the shape, not a win. Quipu's rows are single runs on six sessions, a cheap model writing and a stronger one judging. Quipu gave more wrong answers than the baseline did; most are stale facts.
- **Hook latency** on Windows was measured with real-time antivirus on. The baseline's figure was taken earlier, not side by side.
- **Token saving, a first number.** An agent answering 27 questions with the memory alone used about half the tokens of the same agent with only the project's files (3,515 against 7,181 on average) and was right at least as often (13 against 11 correct). One run, one cheap agent model, two projects: not a verdict.

Protocols, every arm and the caveats are in [docs/DESIGN.md §12](docs/DESIGN.md#12-eval-harness). A head-to-head on a public benchmark is planned, not run: [docs/benchmarks.md](docs/benchmarks.md).

## Install

**macOS and Linux** (x86-64 or ARM, glibc 2.28 or newer)

```sh
curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
```

The script downloads the latest [release](https://github.com/limeflash/quipu/releases), checks it against `SHA256SUMS.txt` before anything is installed, puts `quipu` and its page in `~/.local/bin` (`%USERPROFILE%\.local\bin`) and creates the space `personal`.

**Or let your agent do it.** Tell Claude Code, Codex, OpenCode or Vibe:

> Install Quipu by following https://github.com/limeflash/quipu/blob/main/docs/install-for-agents.md

It installs the program, connects the agents you name and leaves the model key for you to type on the page.

### Is the download safe?

- Every release is built by [GitHub Actions](.github/workflows/release.yml) from the tagged commit, in public, and nothing else is uploaded.
- `SHA256SUMS.txt` lists the sum of every file; the install scripts refuse a download that does not match.
- Each file carries a signed build attestation: `gh attestation verify quipu-windows-x64.zip --repo limeflash/quipu` proves it came from this repository's workflow.
- Every file is scanned by VirusTotal when it is published; the links to the reports are in the release notes.
- The binaries are not code-signed with a paid certificate yet, so Windows SmartScreen may warn on first run.

<details>
<summary><b>Build from source</b></summary>

You need Rust 1.100 and, for the web page, `trunk` with the `wasm32-unknown-unknown` target.

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk
```

**macOS**

```sh
cargo build --release
(cd ui && trunk build --release)
mkdir -p ~/.local/bin
rm -f ~/.local/bin/quipu && cp target/release/quipu ~/.local/bin/ && codesign -s - -f ~/.local/bin/quipu
rm -rf ~/.local/bin/ui && cp -R ui/dist ~/.local/bin/ui
```

Remove before copying: overwriting a signed binary in place gets it killed silently.

**Windows** (PowerShell)

```powershell
cargo build --release
cd ui; trunk build --release; cd ..
New-Item -ItemType Directory -Force "$env:USERPROFILE\.local\bin" | Out-Null
Copy-Item target\release\quipu.exe "$env:USERPROFILE\.local\bin\"
Copy-Item -Recurse -Force ui\dist "$env:USERPROFILE\.local\bin\ui"
```

Put `~/.local/bin` (`%USERPROFILE%\.local\bin`) on `PATH`. The page's files live in `ui/` beside the binary.

**Linux:** the same as macOS without the `codesign` part. Sync needs OpenSSL's library (`libcrypto.so.3` or `libcrypto.so.1.1`), which most systems have, and sync through a bucket needs `curl` 7.75 or newer (RHEL 8, Debian 11 and Ubuntu 20.04 have an older one; a shared folder works there); everything else works without them. On Alpine and other systems with musl it is untested, and sync may not work.

</details>

**Set up**

```sh
quipu ui --space personal
```

The page opens in the browser. If it does not (a browser installed as a snap, like Ubuntu's Firefox, may not read the file it is opened with), open the address that the command prints. Under Settings, press **Install** for each agent you use, and set the model and its key there too. From a terminal, `quipu install <agent> --space personal` does the same (`claude-code`, `codex`, `opencode`, `vibe`, `antigravity`), and `quipu agents --space personal` shows what is connected.

Until the first record is written, the Overview lists these steps and ticks what is done. To start with past Claude Code sessions instead of an empty memory, look at what would be taken first: `quipu import sessions claude --space personal --dry-run`. The same command without `--dry-run` imports them, which spends model calls.

| Agent | What Install connects |
|---|---|
| Claude Code | hooks, the MCP server, a paragraph in `CLAUDE.md` |
| Codex | hooks, the MCP server, a paragraph in `AGENTS.md` |
| OpenCode | a plugin, the MCP server, a paragraph in `AGENTS.md` |
| Mistral Vibe | hooks, the MCP server, a paragraph in `AGENTS.md` |
| Google Antigravity | hooks, the MCP server, a paragraph in `GEMINI.md`; the agent's answers are not captured ([what and why](docs/antigravity.md)) |

`quipu setup --space personal` prints the same settings and changes nothing, if you would rather edit the agent's config yourself. To add a second machine, run `quipu pair show` on the first and `quipu pair join` on the second.

## Commands

Every command takes `--space <name>`. `quipu` with no arguments prints the full usage.

| Command | What it does |
|---|---|
| `init` | create a space |
| `ui [--port N] [--no-open]` | open the memory in the browser; local only |
| `install <agent>` · `uninstall <agent>` · `agents` | connect an agent (`claude-code`, `codex`, `opencode`, `vibe`, `antigravity`), take it out again, list what is connected |
| `setup` | print the settings that connect an agent; changes nothing |
| `status` · `probe` | what is waiting and written; ping every model backend |
| `search [--project K] [--strict] [--limit N] [--json] <query>` | search records; says how each hit was found |
| `get <id>` · `history <id>` | one record in full; every version of it |
| `restore <id> [--version N]` · `forget <id>` | make an earlier version current; take a record out of every answer |
| `permissions [<id>]` | what waits for your yes; with an id, asks at a terminal whether to allow it |
| `erase <id> [--keep ID,ID]` | remove a record's text for good: its versions, the exchanges, summaries and stored events that hold it, here, in the shared store and on the other machines. Shows everything first and asks at a terminal. It cannot reach backups or the agents' own transcripts |
| `add --kind … --title … --what …` | write one record by hand (redacted like any other) |
| `move --project <host/owner/repo> <session>…` | file a session's project-less records under a project |
| `sync` · `store check` | publish and take packs; test the store |
| `pair show` · `pair join` · `rotate --yes` | let another machine join the space; issue a new key |
| `reindex` | rebuild the search index from the log |
| `import sessions claude [--since DATE] [--project K] [--dry-run \| --cancel]` | take past Claude Code sessions in, so that the memory is not empty on the first day. `--dry-run` only counts them and the model calls they need; the import itself spends those calls. `--cancel` empties the queue |
| `import engram <export.json>` | take an engram memory in from its own export |
| `import recallium [--map FILE] [--dry-run]` | take over the memories of a Recallium that runs on this machine ([guide for an agent](docs/MOVE-FROM-RECALLIUM.md)) |
| `import translate --next <n>` · `--apply <file>` · `--keep <id>…` | records not in the space's language wait for a translation: a batch of them, the way back, and letting some in as they are |
| `export --out <file>` · `import quipu <file> [--own]` | the current records as a plain-text file, one per line, and back; `--own` keeps what you wrote by hand as yours |
| `hook <agent>` · `context` · `mcp` · `remind` | what the agents call: capture, the session-start block, the MCP server (stdio), an optional prompt hint |
| `drain [--dry-run]` | turn spooled events into records (normally starts by itself) |
| `eval …` | the measurement harness: latency, redaction, quality, recall, cost |
| `version` | print the version |

## How it works

```mermaid
flowchart LR
    A[Coding agent] -- hooks --> H["quipu hook<br/>redact, no network"]
    H --> S[(spool)]
    S --> D["drain<br/>model chain"]
    D --> L[("log<br/>append-only")]
    L --> I[(index)]
    I --> M["MCP tools<br/>mem_search, mem_get, …"]
    I --> C["session start<br/>&lt;quipu-memory&gt; block"]
    I --> U["quipu ui<br/>local web page"]
    M --> A
    C --> A
    L <-- "sealed packs" --> B[("S3 bucket or folder<br/>ciphertext only")]
    B <--> O[other machine]
```

1. **Capture.** `quipu hook` reads one hook payload, removes secrets, writes one file to the spool and exits.
2. **Write.** At the end of a turn a detached drain sends the spooled events through the space's model chain, with fallback from one backend to the next. What the model writes is validated, redacted again and appended to the log; an existing record gets a new version instead of a duplicate.
3. **Recall.** `quipu context` prints the `<quipu-memory>` block at session start. `quipu mcp` serves the read tools: `mem_search`, `mem_get`, `mem_timeline`, `mem_projects`, `mem_status`; in a space with `writer = agent` also `mem_note`, with which the agent keeps a note. Records come back as fenced, labelled data, only inside the project they belong to.
4. **Sync.** A space with a store and a key publishes after a drain and takes the other machines' packs at session start and every five minutes while an agent is open.

## Design

- [docs/DESIGN.md](docs/DESIGN.md): the design, each decision with its source and what was rejected; the eval harness and every measurement
- [docs/PLAN.md](docs/PLAN.md): the research plan and the baselines
- [docs/benchmarks.md](docs/benchmarks.md): the plan for a head-to-head on public benchmarks
- [docs/UI.md](docs/UI.md): the web page
- [DEPENDENCIES.md](DEPENDENCIES.md): why no crates, and the exceptions
- [ROADMAP.md](ROADMAP.md): what is done and what is next

## Credits

No code was copied from any of these. Ideas were, and each note names what was taken, what was left and why:

- [engram](https://github.com/Gentleman-Programming/engram): the single binary, MCP read tools, topic upserts, layered search ([docs/engram.md](docs/engram.md))
- [Honcho](https://github.com/plastic-labs/honcho): records about the user, background consolidation, eval protocols ([docs/honcho.md](docs/honcho.md))
- [gbrain](https://github.com/garrytan/gbrain): trust levels for records made from outside text ([docs/gbrain.md](docs/gbrain.md))
- [mem0](https://github.com/mem0ai/mem0): add-only history instead of deletion ([docs/mem0.md](docs/mem0.md))

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). The short version: `std` only, no crates in the memory itself; no cryptography written here; tests pass on macOS, Windows and Linux; a claim about quality comes with the number that backs it.

## License

Licensed under either of Apache License 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) or MIT ([LICENSE-MIT](LICENSE-MIT)) at your option.
