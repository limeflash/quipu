import { Plugin } from "@opencode/plugin";
import { spawn } from "node:child_process";

const BIN = __QUIPU_BIN__;
const SPACE = __QUIPU_SPACE__;

export default Plugin.define({
  id: "quipu",
  setup: async (ctx) => {
    let iterator;
    let stopped = false;
    const owner = Symbol("quipu");
    const sessions = new Map();
    const send = (payload) => {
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
    try {
      iterator = ctx.event.subscribe({ types: [
        "session.created", "session.inbox.enqueued", "session.tool.input.started",
        "session.tool.called", "session.tool.success", "session.text.ended",
        "session.execution.succeeded", "session.execution.failed", "session.execution.interrupted",
      ] })[Symbol.asyncIterator]();
      (async () => {
        try {
          for await (const event of { [Symbol.asyncIterator]: () => iterator }) {
            if (stopped) break;
            // OpenCode runs a copy of this plugin per open folder and each copy
            // sees every event: only the first copy that is still loaded sends.
            if ((globalThis.__quipuOwner ??= owner) !== owner) continue;
            try {
              const data = event.data;
              const id = data.sessionID;
              if (!id) continue;
              let session = sessions.get(id);
              if (!session) {
                session = { cwd: "", text: "", calls: new Map() };
                sessions.set(id, session);
              }
              if (event.type === "session.created") session.cwd = data.location?.directory ?? "";
              const base = { session_id: id, cwd: event.location?.directory ?? session.cwd ?? "" };
              switch (event.type) {
                case "session.inbox.enqueued":
                  if (data.item?.type === "user") send({ hook_event_name: "UserPromptSubmit", ...base, prompt: data.item.payload?.text ?? "" });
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
                case "session.text.ended":
                  session.text = data.text;
                  break;
                // Every way a turn ends: a failed or interrupted one (Esc, a new
                // prompt, shutdown) sends no success, and without an end the
                // session waits a day in the spool.
                case "session.execution.succeeded":
                case "session.execution.failed":
                case "session.execution.interrupted":
                  send({ hook_event_name: "Stop", ...base, last_assistant_message: session.text ?? "" });
                  // session.created comes once: keep the folder for the next turn.
                  session.text = "";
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
