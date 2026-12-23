// Loads the extension the way Pi does and says what came of it.
import extension from "./crucible.mjs";

const tools = new Map();
const handlers = new Map();
const asked = [];
const builtin = (name) => ({ name, sourceInfo: { source: "builtin", path: `builtin:${name}` } });
const pi = {
  on: (event, handler) => handlers.set(event, handler),
  registerTool: (tool) => tools.set(tool.name, tool),
  getAllTools: () => [builtin("read"), builtin("write"), { name: "grep", sourceInfo: { source: "user", path: "x" } }],
};
const ui = {
  confirm: async (title, message) => {
    asked.push(JSON.parse(message).crucible);
    return asked.length === 1;
  },
  notify: (message) => asked.push(message),
};

await extension(pi);
const outcome = [];
for (const toolName of ["read", "write", "grep"]) {
  const gone = await handlers.get("tool_call")?.({ toolCallId: "c", toolName, input: { path: "a" } }, { ui });
  outcome.push(gone?.block ?? false);
}
const { systemPrompt } = handlers.get("before_agent_start")({ systemPrompt: "Be Pi." }, { ui });
const said = await tools.get("mcp__one__echo").execute("c", { text: "hello" });
const failed = await tools.get("mcp__one__none").execute("c", { text: "hello" });
handlers.get("session_shutdown")();
console.log(JSON.stringify({ outcome, asked, said, systemPrompt, failed: failed.isError, tools: [...tools.keys()] }));
