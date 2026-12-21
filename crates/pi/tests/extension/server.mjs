// An MCP server with one tool, which says what it was given.
import { createInterface } from "node:readline";

const say = (message) => process.stdout.write(JSON.stringify({ jsonrpc: "2.0", ...message }) + "\n");

for await (const line of createInterface({ input: process.stdin })) {
  const { id, method, params } = JSON.parse(line);
  if (method === "initialize") say({ id, result: { protocolVersion: params.protocolVersion, capabilities: {} } });
  if (method === "tools/list") {
    // In two parts.
    const tools = [{ name: params.cursor ? "echo" : "none", inputSchema: { properties: { text: {} } } }];
    say({ id, result: { tools, ...(params.cursor ? {} : { nextCursor: "more" }) } });
  }
  if (method === "tools/call") {
    const text = `${params.arguments.text} ${process.env.TOKEN} ${process.env.CRUCIBLE_PI}`;
    say({ id, result: { content: [{ type: "text", text }], isError: params.name !== "echo" } });
  }
}
