# Google Antigravity: what it gives a memory

Research input for connecting Antigravity. Everything here is from its public documentation, read 2026-12-26; nothing was tried on a running Antigravity.

**Sources.**
- Hooks: https://antigravity.google/docs/hooks/
- MCP: https://antigravity.google/docs/mcp
- Rules and instruction files: https://antigravity.google/docs/rules-workflows

---

## 0. One-paragraph summary

Antigravity (app, CLI, IDE and the IDE extensions) runs command hooks, speaks MCP and loads instruction files, so it can be connected like the other agents. It has **no event for the person's prompt** and **no hook field with the agent's answer**: the prompt is read from a field that every hook gets, and answers are **not captured**, so no turn of Antigravity becomes an exchange record.

## 1. Hooks

- **Where.** `~/.gemini/config/hooks.json` for all projects, `.agents/hooks.json` for a workspace. The top level maps a hook's name to its events; a handler is `{"type": "command", "command": …, "timeout": seconds}` (30 by default). `PreToolUse` and `PostToolUse` take `{"matcher": regex, "hooks": [handler]}`, the other events a list of handlers.
- **Events.** `SessionStart`, `PreToolUse`, `PostToolUse`, `PreInvocation` (before each model call), `PostInvocation`, `Stop`.
- **Input**, JSON on stdin, every event: `conversationId`, `rootConversationId` (the top conversation, for a helper), `workspacePaths`, `cwd` (empty without a workspace), `transcriptPath`, `artifactDirectoryPath`, `modelName`, `lastUserInput` ("the most recent user prompt"), `hookEventName`.
- `PreInvocation` adds `invocationNum` (from 0) and `initialNumSteps`. `PostToolUse` adds `toolCall` (`id`, `name`, `args`), `stepIdx`, `result` (text) and `error` (empty when the call succeeded). `Stop` adds `executionNum`, `terminationReason`, `error`, `fullyIdle`, `continuationActive`.
- **Output**, JSON on stdout: `SessionStart` may give `{"injectSteps": [{"systemMessage": {"systemMessage": text}}]}`; `Stop` requires `decision` (`"continue"` keeps it running); `PostToolUse` takes `{}`. A hook that fails is logged and ignored.
- **Shell.** `sh` on macOS and Linux, `cmd.exe` on Windows.
- **Tools.** `read_file`, `write_file` (`Path`, `Content`), `edit_file` (`Path`, `Target`, `Replacement`), `run_command` (`CommandLine`), `search_web`, `call_mcp_tool`, `list_resources`, `read_resource`, `invoke_subagent` and other helper and interaction tools; an MCP server's tools may also appear as `mcp_<server>_<tool>`.

## 2. MCP

`~/.gemini/config/mcp_config.json` (global) or `.agents/mcp_config.json`: `{"mcpServers": {name: {"command": …, "args": […]}}}`.

## 3. Instruction files

Global: `~/.gemini/GEMINI.md`, `~/.gemini/config/GEMINI.md`, the same two places for `AGENTS.md` (the IDE does not read `config/AGENTS.md`), and `~/.gemini/config/rules/*.md`. A file over 24,000 bytes is cut.

## 4. Conversations

`<app data>/brain/<conversationId>/.system_generated/logs/transcript.jsonl`, where `<app data>` is `~/.gemini/antigravity` (app), `~/.gemini/antigravity-cli` or `~/.gemini/antigravity-ide`. The **format of its lines is not documented**, so Quipu does not read it.

## 5. Not documented

- The lines of the transcript: hence no answers.
- The arguments of `read_file`, `search_web`, `call_mcp_tool` and the resource tools.
- The directory an MCP server is started in.
- Whether `invocationNum` starts again with each prompt or counts over the conversation.
- Whether helper conversations run hooks.

## 6. What `quipu install antigravity` connects

| What | Where | From |
|---|---|---|
| hooks `SessionStart`, `PreInvocation`, `PostToolUse`, `Stop` | `~/.gemini/config/hooks.json`, under the name `quipu` | §1 |
| the MCP server | `~/.gemini/config/mcp_config.json` | §2 |
| the paragraph | `~/.gemini/config/GEMINI.md`, which Gemini CLI does not share | §3 |

`quipu status` warns when that file is over the 24,000 bytes, as the paragraph is put at its end.

- **Session start.** The memory block is given as a system message.
- **Prompt.** `lastUserInput` at `PreInvocation`, once a turn: again when it changes, or at a later call with `invocationNum` 0, which also tells the same words sent twice apart and keeps a second look at a call from doubling them. The documentation does not say that the count starts again with each prompt. **If it counts over the conversation, the same words sent twice in a row are kept once**: nothing else in the payload tells the two apart. If it does start again and the agent wakes on its own with the old `lastUserInput`, that prompt is kept a second time. In a helper's conversation it is marked as a program's.
- **Tool calls.** Writes, edits and commands with their output; a call with an `error` is a failed one. A command that only exits with an error is kept with its output. Reads and searches, whose arguments are not documented, are kept as their arguments, and every path in them meets the fence. Helper and interaction tools are dropped.
- **Turn end.** `Stop`, without the answer. A helper's `Stop` ends nothing.
- **No directory, no capture.** An event with neither `cwd` nor a workspace is dropped: which repository it belongs to cannot be told, so it cannot meet the fence.
- **MCP tools.** The server's directory is not known to be the project's, so it is started with `--any-project`: searches cover every project, and **in a space that refuses any repository the tools serve nothing**, because a session in a refused repository could not be told from another. The refusal says so and how to repair it: a space that refuses nothing, or the server defined in an allowed project's `.agents/mcp_config.json` with `cwd` set to that folder and no `--any-project`, in place of the global entry (installing again puts the global one back).

To check on a real installation: that the hooks fire at all, the transcript's lines, the directory of the MCP server, and `invocationNum` over two prompts.
