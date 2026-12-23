"""Lets both daemons serve their own tools to agents, and compares what they say and do.

    python tools.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, takes about half a minute, and ends with 1 if something differs. The stand-in for Claude Code gets the
token, and this script calls the tools with it, as `crucible mcp` does. Nothing is ever sent to a model.
"""
import json
import os
import re
import time

HERE = os.path.dirname(os.path.abspath(__file__))
base = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "agent.py", "exec"), base)
P, number = base["P"], base["number"]
# The tools that only the daemon in Rust has so far.
GAP = re.compile("local_models|model_|llama_|list_vms|vm_|storage_|clean_build|browser_|html_|.*(pull_request|issue|check)|comment")


class Daemon(base["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.asks, self.heard, self.holders = 0, [], {}

    def ask(self, call, client=None, **more):
        """As a client, or as the program that serves the tools."""
        client = client or self.client
        self.asks += 1
        id = 500000 + self.asks
        client.send({"id": id, "call": call, **more})
        while (answer := client.next()).get("id") != id:
            pass
        return {key: answer[key] for key in ("ok", "err") if key in answer}

    def note(self, what, answer):
        self.heard.append((what, answer))
        return answer

    def asked(self, call, **more):
        return self.note("%s %s" % (call, json.dumps(more)), self.ask(call, **more))

    def new(self, at, project=P, **more):
        id = number(2, at)
        self.run(command="create_thread", id=id, project=project, account="claude", workdir=self.folder(at), **more)
        return id

    def token(self, thread):
        """Of the session that the thread began last."""
        if thread not in self.holders:
            with open(os.path.join(self.threads[thread]["workdir"], "arguments")) as file:
                for line in file:
                    arguments = json.loads(line)
                    if "--mcp-config" in arguments:
                        served = json.loads(arguments[arguments.index("--mcp-config") + 1])["mcpServers"]["crucible"]["env"]["CRUCIBLE_TOKEN"]
                        if served not in self.holders.values():
                            self.holders[thread] = served
        return self.holders[thread]

    def lists(self, thread, why):
        said = self.ask("own_tools", token=self.token(thread))["ok"]["tools"]
        self.note("the tools " + why, [it for it in said if not GAP.match(it["name"])])

    def use(self, holder, tool, client=None, **arguments):
        said = self.ask("use_tool", client, token=self.token(holder), name=tool, arguments=arguments)
        if tool == "machine_status":
            said["ok"]["text"] = re.sub(r"Crucible \S+ runs since \d+", "Crucible runs", said["ok"]["text"])
        return self.note("%s %s" % (tool, json.dumps(arguments)), said)


def story(d):
    d.begin()
    other = number(1, 2)
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    d.run(command="add_project", id=other, name="Two", root=os.path.join(d.data))
    one, two, far = d.new(1), d.new(2), d.new(3, other)
    alone = number(2, 4)
    d.run(command="create_thread", id=alone, project=None, account="claude", workdir="")
    d.run(command="rename", thread=two, title="Second")
    for it in (one, two):
        d.send(it, "Hello")
        d.token(it)
    d.asked("tool_groups")
    d.lists(one, "at first")
    for query in ("nothing like it", "", "project", "MCP servers"):
        d.use(one, "find_tools", query=query)
    d.lists(one, "after a search")
    d.lists(two, "of another thread")
    for group, on in (("mcp-control", True), ("projects", False), ("agents", False), ("none", True)):
        d.asked("switch_tool_group", group=group, on=on)
    d.lists(one, "after switching")
    d.use(one, "find_tools", query="servers")
    d.use(one, "list_projects")
    for group in ("projects", "agents"):
        d.asked("switch_tool_group", group=group, on=True)
    d.asked("switch_tool_group", group="mcp-control", on=False)
    d.asked("own_tools", token="none")
    d.asked("use_tool", token="none", name="about_thread", arguments={})
    d.use(one, "no_such_tool")
    d.use(one, "machine_status")
    d.use(one, "about_thread")
    d.use(two, "about_thread")
    for title in ("  First of all  ", " ", 5):
        d.use(one, "rename_thread", title=title)
    d.use(one, "about_thread")
    d.use(one, "list_threads")
    d.run(command="set_state", thread=two, state="archived")
    d.use(one, "list_threads")
    d.use(one, "list_threads", archived=True)
    d.run(command="set_state", thread=two, state="active")
    d.send(two, "tools")
    d.use(one, "agent_read")
    for more in ({}, {"activity": True}, {"limit": 2}, {"limit": 0}, {"before": 3}, {"item": 1}, {"item": 99}, {"before": 0}):
        d.use(one, "agent_read", thread=two, **more)
    for it in (one, far, alone, number(2, 99), "x"):
        d.use(one, "agent_read", thread=it)
    d.use(one, "list_accounts")
    for it in ("claude", "codex", "", "none"):
        d.use(one, "list_accounts", account=it)
    d.end()
    with open(os.path.join(d.folder(1), "arguments")) as file:
        for line in file:
            d.heard.append(("arguments", base["plain"](json.loads(line))))
    # What clients are told of a thread is compared elsewhere.
    d.told, d.said = [], d.heard + d.said


base["Daemon"] = Daemon
if __name__ == "__main__":
    base["main"](story)
