// Runs inside Pi. Asks Crucible before a tool acts, and passes on the MCP servers of the thread, which Pi
// cannot be given in another way.
import { spawn } from "node:child_process";
import { Type } from "typebox";

const VERSION = "2025-06-18";
const PATIENCE = 10_000;
const READS = new Set(["read", "grep", "find", "ls", "tool_search"]);

// What Crucible said. The commands of the agent must not see it, but Pi loads this file again for another
// session of the same process.
function told() {
  const said = process.env.CRUCIBLE_PI;
  delete process.env.CRUCIBLE_PI;
  if (said) globalThis.__crucible = JSON.parse(said);
  return globalThis.__crucible ?? { asks: true, servers: [] };
}

// A server that is a program and talks in lines.
function program(server) {
  // Windows only finds scripts such as npx through its shell.
  const shell = process.platform === "win32" && !/\.(exe|com)$/i.test(server.command);
  const quoted = (part) => (shell ? `"${String(part).replaceAll('"', '""')}"` : part);
  const child = spawn(quoted(server.command), (server.args ?? []).map(quoted), {
    shell,
    env: { ...process.env, ...server.env },
    stdio: ["pipe", "pipe", "ignore"],
    windowsHide: true,
  });
  const waiting = new Map();
  const fail = (error) => {
    for (const { reject } of waiting.values()) reject(error);
    waiting.clear();
  };
  child.on("error", fail);
  child.on("exit", () => fail(new Error(`${server.name} has ended`)));
  child.stdin.on("error", fail);
  child.stdout.setEncoding("utf8");
  let rest = "";
  child.stdout.on("data", (more) => {
    const lines = (rest + more).split("\n");
    rest = lines.pop();
    for (const line of lines) {
      if (!line.trim()) continue;
      let message;
      try {
        message = JSON.parse(line);
      } catch {
        continue;
      }
      const asked = message.method === undefined && waiting.get(message.id);
      if (!asked) continue;
      waiting.delete(message.id);
      if (message.error) asked.reject(new Error(message.error.message ?? "it failed"));
      else asked.resolve(message.result);
    }
  });
  const say = (message) => child.stdin.write(JSON.stringify(message) + "\n");
  return {
    ask: (id, method, params, signal) =>
      new Promise((resolve, reject) => {
        const stop = () => {
          waiting.delete(id);
          say({ jsonrpc: "2.0", method: "notifications/cancelled", params: { requestId: id } });
          reject(new Error("stopped"));
        };
        if (signal?.aborted) return reject(new Error("stopped"));
        signal?.addEventListener("abort", stop, { once: true });
        waiting.set(id, { resolve, reject });
        say({ jsonrpc: "2.0", id, method, params });
      }),
    tell: async (method) => void say({ jsonrpc: "2.0", method }),
    end: () => {
      child.stdin.end();
      child.kill();
    },
  };
}

// A server at an address.
function remote(server) {
  let session;
  const post = async (message, signal) => {
    const response = await fetch(server.url, {
      method: "POST",
      headers: {
        ...server.headers,
        accept: "application/json, text/event-stream",
        "content-type": "application/json",
        "mcp-protocol-version": VERSION,
        ...(session ? { "mcp-session-id": session } : {}),
      },
      body: JSON.stringify({ jsonrpc: "2.0", ...message }),
      signal,
    });
    session = response.headers.get("mcp-session-id") ?? session;
    const body = await response.text();
    if (!response.ok) throw new Error(`${response.status} ${body.slice(0, 400)}`);
    const events = (response.headers.get("content-type") ?? "").includes("text/event-stream");
    const parts = events
      ? body.split("\n").filter((line) => line.startsWith("data:")).map((line) => line.slice(5))
      : [body];
    const messages = parts.filter((part) => part.trim()).map((part) => JSON.parse(part));
    return messages.find((it) => it.id === message.id && it.method === undefined);
  };
  return {
    ask: async (id, method, params, signal) => {
      const answer = await post({ id, method, params }, signal);
      if (answer?.error) throw new Error(answer.error.message ?? "it failed");
      return answer?.result;
    },
    tell: async (method) => void (await post({ method })),
    end: () => {},
  };
}

async function connect(server) {
  const line = server.url ? remote(server) : program(server);
  let next = 0;
  const ask = (method, params, signal) => line.ask(next++, method, params, signal);
  try {
    const signal = AbortSignal.timeout(PATIENCE);
    const clientInfo = { name: "crucible-pi", version: "1" };
    await ask("initialize", { protocolVersion: VERSION, capabilities: {}, clientInfo }, signal);
    await line.tell("notifications/initialized");
    const tools = [];
    let cursor;
    do {
      const page = await ask("tools/list", cursor ? { cursor } : {}, signal);
      tools.push(...(page?.tools ?? []));
      cursor = page?.nextCursor;
    } while (cursor);
    return { ask, tools, end: line.end };
  } catch (error) {
    line.end();
    throw error;
  }
}

function content(result) {
  const parts = (result?.content ?? []).filter((part) => part.type === "text" || part.type === "image");
  return parts.length > 0 ? parts : [{ type: "text", text: JSON.stringify(result?.structuredContent ?? result ?? "") }];
}

export default async function crucible(pi) {
  const { asks, servers, note } = told();
  // Another extension may have a tool of the same name.
  const builtin = (name) => {
    const search = name === "tool_search";
    const path = `builtin:${search ? "tool-search" : name}`;
    return (pi.getAllTools?.() ?? []).some(({ name: its, sourceInfo }) => {
      const known = [path, `<${path}>`].includes(sourceInfo?.path);
      return its === name && known && (search || sourceInfo.source === "builtin");
    });
  };

  if (asks) {
    pi.on("tool_call", async (event, ctx) => {
      const own = builtin(event.toolName);
      if (own && READS.has(event.toolName)) return;
      const about = { call: event.toolCallId, tool: event.toolName, input: event.input, builtin: own };
      const options = ctx.signal ? { signal: ctx.signal } : {};
      const allowed = await ctx.ui.confirm("Crucible", JSON.stringify({ crucible: about }), options);
      if (!allowed) return { block: true, reason: "The user declined this." };
    });
  }

  const problems = [];
  const lines = [];
  await Promise.all(
    servers.map(async (server) => {
      try {
        const line = await connect(server);
        lines.push(line);
        for (const tool of line.tools) {
          const schema = tool.inputSchema ?? {};
          pi.registerTool({
            name: `mcp__${server.name}__${tool.name}`,
            label: tool.name,
            description: tool.description ?? tool.name,
            parameters: Type.Unsafe({ ...schema, type: "object", properties: schema.properties ?? {} }),
            async execute(_call, input, signal) {
              const result = await line.ask("tools/call", { name: tool.name, arguments: input ?? {} }, signal);
              return { content: content(result), details: {}, ...(result?.isError ? { isError: true } : {}) };
            },
          });
        }
      } catch (error) {
        problems.push(`${server.name}: ${error?.message ?? error}`);
      }
    }),
  );
  pi.on("before_agent_start", (event, ctx) => {
    for (const problem of problems.splice(0)) ctx.ui.notify(problem, "warning");
    if (note && typeof event.systemPrompt === "string") {
      return { systemPrompt: `${event.systemPrompt}\n\n${note}` };
    }
  });
  pi.on("session_shutdown", () => lines.forEach((line) => line.end()));
}
