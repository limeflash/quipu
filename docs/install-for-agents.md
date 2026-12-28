# Installing Quipu: instructions for a coding agent

You are a coding agent (Claude Code, Codex, OpenCode, Mistral Vibe or similar) and the person asked
you to install Quipu, a memory that records what coding sessions do and lets agents search it.
Follow these steps in order. Run each command, read its output, and stop and tell the person if a
step fails. Do not invent flags: every command below exists.

## 1. Install the program

Pick the one for this machine:

- **macOS or Linux** (x86-64 or ARM, glibc 2.28 or newer)

  ```sh
  curl -fsSL https://raw.githubusercontent.com/limeflash/quipu/main/install.sh | sh
  ```

- **Windows** (PowerShell)

  ```powershell
  irm https://raw.githubusercontent.com/limeflash/quipu/main/install.ps1 | iex
  ```

The script downloads the latest release, checks it against the published SHA-256 sums, installs
`quipu` into `~/.local/bin` (Windows: `%USERPROFILE%\.local\bin`) and creates the space `personal`.
If `quipu` is not found afterwards, call it by its full path from the script's output.

On Linux with musl (Alpine) the released program does not start: say so, and offer to build from
source (`cargo build --release`, see the README); it is untested there, and sync may not work.
Sync on Linux needs OpenSSL's library
(`libcrypto.so.3` or `libcrypto.so.1.1`), which most systems have, and sync through a bucket a full
`curl` 7.75 or newer.

## 2. Check it

```sh
quipu --version
quipu status --space personal
```

## 3. Connect the agents the person uses

Ask the person which agents they use if you do not know. For each one:

```sh
quipu install claude-code --space personal
quipu install codex --space personal
quipu install opencode --space personal
quipu install vibe --space personal
```

Each adds three things and nothing else: capture hooks, the `quipu` MCP server (search tools) and
a short paragraph in the agent's instructions file. The files it changes are copied first; the
output says where. `quipu agents --space personal` shows what is connected, and
`quipu uninstall <agent> --space personal` takes it out again.

## 4. Models (the person does this)

Quipu turns captured events into records with a language model. Keys are typed by the person, on
the page, never by you:

```sh
quipu ui --space personal
```

Tell the person to open **Models & cost** on that page and add a key for one of the services
listed there. Do not ask them to paste a key into the chat.

## 5. Finish

Tell the person:

- the agent picks Quipu up in its **next** session (hooks and MCP servers load at start);
- `quipu ui --space personal` opens the page with records, sessions and settings;
- to use the same memory on another machine, open **Storage & sync** on the page.
