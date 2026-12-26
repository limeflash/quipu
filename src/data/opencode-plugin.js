import { Plugin } from "@opencode/plugin";
import { spawn } from "node:child_process";

const BIN = __QUIPU_BIN__;
const SPACE = __QUIPU_SPACE__;

// A call of a memory tool or a to-do list is no work on the task: the answer
// said before it stays part of the turn's end (src/answer.rs).
const quiet = (name) => ["todowrite", "todoread"].includes(name) ||
  ["quipu_", "recallium_", "memory_"].some((server) => name?.startsWith(server));

export default Plugin.define({
  id: "quipu",
  setup: async (ctx) => {
    let iterator;
    let stopped = false;
    const owner = Symbol("quipu");
    const sessions = new Map();
    const send = (payload) => {
      // OpenCode runs a copy of this plugin per open folder and each copy
      // sees every event: only the first copy that is still loaded sends. The
      // others keep what they saw, to go on when that one is unloaded.
      if ((globalThis.__quipuOwner ??= owner) !== owner) return;
      try {
        const child = spawn(BIN, ["hook", "opencode", "--space", SPACE], {
          stdio: ["pipe", "ignore", "ignore"], detached: true, windowsHide: true,
        });
        child.on("error", () => {});
        child.stdin.on("error", () => {});
        child.stdin.end(JSON.stringify(payload));
        child.unref();
      } catch (_) {}
    };
    // Asks OpenCode itself. Without an answer the folder stays unknown, and the
    // hook refuses what it cannot place.
    const folderOf = async (id) => {
      let timer;
      try {
        const late = new Promise((done) => { timer = setTimeout(done, 2000); });
        const found = await Promise.race([ctx.session.get({ sessionID: id }), late]);
        return found?.location?.directory ?? "";
      } catch (_) {
        return "";
      } finally {
        clearTimeout(timer);
      }
    };
    try {
      iterator = ctx.event.subscribe({ types: [
        "session.created", "session.inbox.enqueued", "session.tool.input.started",
        "session.tool.called", "session.tool.success", "session.tool.failed", "session.text.ended",
        "session.execution.succeeded", "session.execution.failed", "session.execution.interrupted",
      ] })[Symbol.asyncIterator]();
      (async () => {
        try {
          for await (const event of { [Symbol.asyncIterator]: () => iterator }) {
            if (stopped) break;
            try {
              const data = event.data;
              const id = data.sessionID;
              if (!id) continue;
              let session = sessions.get(id);
              if (!session) {
                session = { cwd: "", helper: false, texts: [], last: "", calls: new Map() };
                sessions.set(id, session);
              }
              if (event.type === "session.created") {
                // Only a helper's session is created with a parent; a fork the
                // person makes comes as session.forked and stays theirs.
                session.helper = Boolean(data.parentID);
              }
              // The end of a turn carries no folder, and session.created came
              // before this server started when an old session goes on.
              const told = event.location?.directory ?? data.location?.directory;
              if (told) session.cwd = told;
              else if (!session.cwd) session.cwd = await folderOf(id);
              const base = { session_id: id, cwd: session.cwd };
              switch (event.type) {
                case "session.inbox.enqueued":
                  if (data.item?.type === "user") send({ hook_event_name: "UserPromptSubmit", ...base, prompt: data.item.payload?.text ?? "", by_program: session.helper });
                  break;
                case "session.tool.input.started":
                  session.calls.set(data.id, { name: data.name });
                  break;
                case "session.tool.called": {
                  const call = session.calls.get(data.id) ?? {};
                  call.input = data.input;
                  session.calls.set(data.id, call);
                  break;
                }
                case "session.tool.success": {
                  const call = session.calls.get(data.id);
                  session.calls.delete(data.id);
                  const used = data.metadata?.toolCalls?.length ? data.metadata.toolCalls.map((inner) => inner?.tool) : [call?.name];
                  if (!used.every(quiet)) session.texts = [];
                  const response = (data.content ?? []).filter((part) => part.type === "text").map((part) => part.text).join("\n");
                  // Code Mode: the model calls one tool that runs code, and the
                  // tools that code called are listed in its metadata, without
                  // their own outputs. Each becomes an event; shell commands
                  // carry the combined output, which is where errors show.
                  const nested = data.metadata?.toolCalls;
                  if (Array.isArray(nested) && nested.length > 0) {
                    for (const inner of nested) {
                      if (inner?.status !== "completed" || !inner.tool) continue;
                      send({ hook_event_name: "PostToolUse", ...base, tool_name: inner.tool, tool_input: inner.input ?? {}, tool_response: inner.tool === "shell" ? response : "" });
                    }
                  } else if (call?.name) {
                    send({ hook_event_name: "PostToolUse", ...base, tool_name: call.name, tool_input: call.input ?? {}, tool_response: response });
                  }
                  break;
                }
                case "session.tool.failed": {
                  const call = session.calls.get(data.id);
                  session.calls.delete(data.id);
                  if (!quiet(call?.name)) session.texts = [];
                  // Without an input the call was never made. A command that
                  // exits with an error comes as a success, with its output.
                  const cancelled = ["aborted", "permission.rejected"].includes(data.error?.type)
                    // A shell command the person stopped fails like any other.
                    || data.metadata?.interrupted === true
                    || data.error?.message === "Command interrupted by the user before it started.";
                  if (call?.name && call.input && !cancelled) {
                    send({ hook_event_name: "PostToolUseFailure", ...base, tool_name: call.name, tool_input: call.input, error: data.error?.message ?? "" });
                  }
                  break;
                }
                case "session.text.ended":
                  if (data.text?.trim()) session.texts.push(session.last = data.text);
                  break;
                // Every way a turn ends: a failed or interrupted one (Esc, a new
                // prompt, shutdown) sends no success, and without an end the
                // session waits a day in the spool.
                case "session.execution.succeeded":
                case "session.execution.failed":
                case "session.execution.interrupted":
                  send({ hook_event_name: "Stop", ...base, last_assistant_message: session.texts.join("\n\n") || session.last });
                  // session.created comes once: keep the folder for the next turn.
                  session.texts = [];
                  session.last = "";
                  session.calls.clear();
                  break;
              }
            } catch (_) {}
          }
        } catch (_) {}
      })();
    } catch (_) {}
    return () => {
      stopped = true;
      sessions.clear();
      if (globalThis.__quipuOwner === owner) delete globalThis.__quipuOwner;
      try { Promise.resolve(iterator?.return?.()).catch(() => {}); } catch (_) {}
    };
  },
});
