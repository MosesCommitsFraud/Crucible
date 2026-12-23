"""Has both daemons find what agents did before Crucible, and make threads of it, and compares what they say.

    python bygone.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, needs Git, takes about half a minute, and ends with 1 if something differs. The records of the agents are made up here, and
neither daemon can find a real one. The folder must be empty or not there.
"""
import json
import os
import shutil
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
argv, sys.argv = sys.argv, sys.argv[:5]
space = {"__name__": "acp", "__file__": os.path.join(HERE, "acp.py")}
exec(compile(open(space["__file__"], encoding="utf-8").read(), "acp.py", "exec"), space)
ROOT, P, number, agent = (space[it] for it in ("ROOT", "P", "number", "space"))
OTHER = number(1, 2)
NOW = int(time.time() * 1000)
DAY = 86_400_000


def stamp(at):
    return time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime(at // 1000)) + ".%03dZ" % (at % 1000)


def name(at):
    return "0a0b0c0d-0000-4000-8000-%012d" % at


class Daemon(space["Speaker"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        for it in ("claude", "codex"):
            shutil.copy(os.path.join(agent["STAND_IN"], "claude.exe"), os.path.join(self.stand, it + ".exe"))
        git = next(it for it in os.environ["PATH"].split(";") if os.path.exists(os.path.join(it, "git.exe")))
        environment = self.space["ENVIRONMENT"]
        environment.update(STAND_IN_CLAUDE=os.path.join(HERE, "claude.py"), STAND_IN_CODEX=os.path.join(HERE, "nothing.py"), PATH=environment["PATH"] + ";" + git)
        self.top = os.path.dirname(self.data)
        # Whether the events or the answer come first is up to chance.
        self.answers = []

    def folder_of(self, *parts):
        path = os.path.join(self.home, *parts)
        os.makedirs(path, exist_ok=True)
        return path

    def record(self, path, lines, age=1):
        path = os.path.join(self.home, *path.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as file:
            for it in lines:
                file.write((it if isinstance(it, bytes) else json.dumps(it, ensure_ascii=False).encode()) + b"\n")
        os.utime(path, ((NOW - age * DAY) / 1000,) * 2)
        return path

    def claude(self, file, folder, said, age=1, session="", **more):
        lines = [{"type": "summary", "summary": "x"}]
        for at, it in enumerate(said):
            user, text = isinstance(it, str), it if isinstance(it, str) else it[0]
            message = {"role": "user", "content": text} if user else {"role": "assistant", "model": "claude-best-1", "content": [{"type": "text", "text": text}, {"type": "tool_use", "name": "x"}]}
            lines.append({"type": "user" if user else "assistant", "timestamp": stamp(NOW - age * DAY + at * 1000), "sessionId": session or name(99), "cwd": folder, "message": message, **more})
        return self.record(".claude/projects/%s.jsonl" % file, lines, age)

    def codex(self, file, folder, said, age=1, id="c1", **more):
        line = lambda at, kind, **payload: {"timestamp": stamp(NOW - age * DAY + at), "type": kind, "payload": payload}
        lines = [line(0, "session_meta", id=id, cwd=folder, **more), line(1, "turn_context", cwd=folder, model="gpt-6"),
                 line(2, "response_item", type="message", role="user", content=[{"type": "input_text", "text": "<environment_context>x"}])]
        for at, it in enumerate(said):
            user, text = isinstance(it, str), it if isinstance(it, str) else it[0]
            lines.append(line(10 + at, "event_msg", type="user_message" if user else "agent_message", message=text))
        return self.record(".codex/sessions/2026/%s.jsonl" % file, lines, age)

    def says(self, call, **more):
        """An answer, with folders in one form, and what is not told in the same order."""
        answer = self.ask(call, **more)
        # The events before it are taken in elsewhere.
        self.quiet()
        for it in answer.get("ok", {}).get("projects", []):
            it["root"] = it["root"].replace(self.work.upper(), "<UPPER>")
            it["latest"] = it.get("latest") is not None
        # What is wrong with a malformed id is said in other words.
        if "malformed" in answer.get("err", {}).get("message", ""):
            answer["err"]["message"] = "malformed"
        self.answers.append(("%s %s" % (call, json.dumps(more)), answer))
        return answer

    def even(self, it, key=""):
        return "a time" if key == "brought" and it else super().even(it, key)

    def threads_there(self, why):
        """The threads and all that is in them, by what the user asked first."""
        all = []
        for id in sorted(self.threads):
            it = self.ask("conversation", thread=id).get("ok")
            if it is None:
                continue
            it.pop("seq", None)
            thread = dict(self.threads[id])
            for key in ("brought", "generation"):
                if thread.get(key):
                    thread[key] = "some"
            for turn in it.get("turns", []):
                turn["took"] = turn["ended"] - turn["started"] if thread.get("brought") and not turn.get("usage") else None
            all.append([thread, it])
        first = lambda it: json.dumps([it[0].get("title"), it[0].get("native")] + [one.get("text") for one in it[1].get("items", [])])
        self.answers.append((why, sorted(all, key=first)))


def records(d):
    work, tool, tree = d.work, d.folder_of("code", "Tool"), d.folder_of("code", "tree")
    git = lambda *it, folder=tool: subprocess.run(["git", "-C", folder, *it], check=True, capture_output=True)
    git("init", "-q")
    git("remote", "add", "origin", "https://me:secret@example.com/team/tool.git")
    d.folder_of("code", "Tool", "inner", ".git")
    d.folder_of("code", "plain")
    d.folder_of("code", ".hidden", "x")
    d.folder_of("code", "ssh")
    git("init", "-q", folder=os.path.join(d.home, "code", "ssh"))
    git("remote", "add", "theirs", "git@Git.Example.com:a/b", folder=os.path.join(d.home, "code", "ssh"))
    open(os.path.join(tree, ".git"), "w").write("gitdir: elsewhere")
    known = {tool.replace("\\", "/"): {}, tree: {}, os.path.join(d.home, "gone"): {}, d.home: {}, "C:\\": {}, "code": {}, os.path.join(d.home, "code", ".hidden", "x"): {}, os.path.join(d.top, "temp"): {},
             os.path.join(tool, "inner") + "\\": {}}
    with open(os.path.join(d.home, ".claude.json"), "w") as file:
        json.dump({"projects": known, "other": 1}, file)
    os.makedirs(os.path.join(d.home, ".codex"), exist_ok=True)
    with open(os.path.join(d.home, ".codex", "config.toml"), "w") as file:
        file.write('model = "x"\n[projects."%s"]\ntrust_level = "trusted"\n\n[projects.\'%s\']\ntrust_level = "untrusted"\n[tools]\nx = 1\n' % (json.dumps(os.path.join(d.home, "code", "ssh"))[1:-1], os.path.join(d.home, "code", "plain")))
    d.claude("a/" + name(1), work, ["What is it?", ["An answer."], ["And more."], "Then?\nSecond line", "one more thing", ["Fine — übrig."]])
    d.claude("a/" + name(2), work.upper(), ["%d %s" % (at // 2, "x" * at) if at % 2 == 0 else ["answer %d" % at] for at in range(500)], age=2)
    d.claude("a/" + name(3), work, ["Nobody answered"], age=3)
    d.claude("a/" + name(4), work, ["Too old", ["Yes"]], age=40)
    d.claude("a/" + name(5), work, ["Aside", ["Yes"]], isSidechain=True)
    d.claude("a/agent", work, ["By the name in it", ["Yes"]], session=name(6), age=4)
    d.claude("b/" + name(7), tool, ["Elsewhere", ["Yes"]], age=5)
    long = d.claude("a/" + name(8), work, ["Before a long line", ["Yes"]], age=6)
    with open(long, "ab") as file:
        file.write(b'{"type":"user","message":{"content":"' + b"y" * 5_000_000 + b'"}}\nnot json\n\xff\xfe\n')
        file.write(json.dumps({"type": "assistant", "timestamp": stamp(NOW - 6 * DAY + 9000), "sessionId": name(8), "cwd": work, "message": {"role": "assistant", "model": "nobody", "content": "At the end, without a break"}}).encode())
    os.utime(long, ((NOW - 6 * DAY) / 1000,) * 2)
    d.codex("r1", work, ["Codex, please", ["Done."], "Thanks"], id=name(20))
    d.codex("rollout-2026-" + name(21), work, ["Codex again", ["Done."]], id=name(21), age=7)
    d.codex("r3", work, ["By another agent", ["Done."]], id=name(22), source={"subagent": {"x": 1}})
    d.record(".codex/sessions/2026/packed.jsonl.zst", [b"nothing"])
    d.record(".claude/projects/a/empty.jsonl", [])


def sessions(d):
    d.flag("locked", False)
    d.flag("keeps")
    added = d.ask("add_account", provider="acp", account="mine", name="My own", acp={"from": "local", "command": " mine", "arguments": ["mine"]})
    d.told.append(("whether it was added", "ok" in added))
    d.accounts("After that", "mine")
    for at in (0x51, 0x52, 0x53):
        d.run(command="create_thread", id=number(2, at), project=P, account="mine", workdir=d.work, mode="supervised")
        d.send(number(2, at), "Say number %d" % at)
    d.run(command="delete_thread", thread=number(2, 0x52))
    d.run(command="delete_thread", thread=number(2, 0x53))
    time.sleep(0.5)
    all = d.says("agent_sessions", account="mine", project=P)["ok"]
    more = d.says("agent_sessions", account="mine", project=P, after=all.get("next"))["ok"]
    for wrong in ({"account": "claude", "project": P}, {"account": "nobody", "project": P}, {"account": "mine", "project": OTHER}, {"account": "mine", "project": "x"}):
        d.says("agent_sessions", **wrong)
    d.flag("no lists")
    d.says("agent_sessions", account="mine", project=P)
    d.flag("no lists", False)
    for it in all["sessions"] + more["sessions"]:
        d.says("bring_session", account="mine", project=P, session={key: value for key, value in it.items() if key != "here"})
    d.says("bring_session", account="mine", project=P, session={"session": "not there"})
    d.says("agent_sessions", account="mine", project=P, after="more")
    d.says("forget_session", account="mine", project=P, session=more["sessions"][0]["session"])
    for it in list(d.threads):
        if d.threads[it].get("native") == more["sessions"][0]["session"]:
            d.run(command="delete_thread", thread=it)
    d.says("forget_session", account="mine", project=P, session=more["sessions"][0]["session"])
    d.says("agent_sessions", account="mine", project=P, after="more")
    d.flag("locked")
    d.says("agent_sessions", account="mine", project=P)


def story(d):
    records(d)
    d.begin()
    d.accounts("At first", "claude")
    d.says("known_projects")
    d.says("bring_threads", project=P)
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.says("bring_threads", project=P)
    d.threads_there("what was brought")
    d.says("bring_threads", project=P)
    d.says("known_projects")
    one = next(it for it, about in d.threads.items() if about.get("native") == name(1))
    d.run(command="trust_project", project=P, trusted=True)
    d.send(one, "Go on")
    d.told.append(("the one that goes on", d.threads[one]))
    sessions(d)
    d.threads_there("what is there in the end")
    d.end()
    d.told += d.answers


if __name__ == "__main__":
    space["Speaker"], space["story"], space["ONLY"] = Daemon, lambda d, account: story(d), ["mine"]
    space["main"]()
