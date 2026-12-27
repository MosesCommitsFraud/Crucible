"""Lets the agents of both daemons work together by Crucible's own tools, and compares what they and the user hear.

    python together.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, needs Git, takes about a minute, PART=teams compares the tasks and teams, PART=places what moves, and ends with 1 if something differs. The stand-in for Claude Code gets the token, and
this script calls the tools with it, as `crucible mcp` does. Nothing is ever sent to a model.
"""
import json
import os
import re
import shutil
import subprocess
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
base = {"__name__": "tools", "__file__": os.path.join(HERE, "tools.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "tools.py", "exec"), base)
P, number, agent = base["P"], base["number"], base["base"]
usual = os.path.normpath(os.path.join(os.path.dirname(shutil.which("git")), "..", "..", "cmd"))
# The one that other programs find, also if this runs in the shell of Git.
GIT = os.path.join(usual if os.path.exists(os.path.join(usual, "git.exe")) else os.path.dirname(shutil.which("git")), "git.exe")
TEMPLATE = {"name": "Mine", "project": None, "base": "thorough", "workers": ["strong", "medium", "cheap", "local"], "advisor_elsewhere": True}


class Daemon(base["Daemon"]):
    old, settled = set(), set()

    def __init__(self, name, program):
        super().__init__(name, program)
        environment = self.space["ENVIRONMENT"]
        environment["PATH"] = os.path.dirname(GIT) + ";" + environment["PATH"]
        environment["GIT_CONFIG_NOSYSTEM"] = "1"
        with open(os.path.join(environment["HOME"], ".gitconfig"), "w") as file:
            file.write("[user]\n\tname = Ada\n\temail = ada@example.com\n")
        with open(os.path.join(self.work, ".gitignore"), "w") as file:
            file.write("arguments\ntarget\n")
        for arguments in (["init", "-qb", "main"], ["add", "-A"], ["commit", "-qm", "Begin"]):
            subprocess.run([GIT, "-C", self.work, *arguments], env=environment, check=True, capture_output=True)

    def note(self, what, answer):
        """How many events there were so far depends on how text was cut."""
        if isinstance(answer, dict) and "seq" in answer.get("ok", {}):
            answer = {"ok": {**answer["ok"], "seq": 0}}
        text = json.dumps(answer)
        what = re.sub("x{99,}", "xxx…", what)
        kept = re.sub(r"(task/[a-z-]+-)[0-9a-f]{6}", r"\1…", re.sub(r"(secrets(?:\\\\)+files(?:\\\\)+)[0-9a-f]{32}", r"\1a file", text))
        super().note(what, json.loads(kept))
        return answer

    def later(self, holder, tool, **arguments):
        """Uses a tool that waits, over a connection of its own. Returns what waits for its answer."""
        client, said = self.space["Client"](), []

        def use():
            said.append(self.ask("use_tool", client, token=self.token(holder), name=tool, arguments=arguments))

        thread = threading.Thread(target=use, daemon=True)
        thread.start()

        def answer():
            thread.join(10)
            return self.note("%s %s" % (tool, json.dumps(arguments)), said[0] if said else "nothing")
        return answer

    def settles(self, thread, answer, wait, **more):
        """The user answers what a tool asks in the thread."""
        def new():
            return [it for it in self.requests.values() if it["thread"] == thread and it["id"] not in self.settled]

        self.until(new, "it is asked")
        request = new()[0]
        self.settled = self.settled | {request["id"]}
        self.note("asked", {"kind": request["kind"], **{key: request[key] for key in request if key not in ("native", "turn", "generation")}})
        if callable(answer):
            answer(request["id"])
        else:
            self.run(command="answer", thread=thread, request=request["id"], answer=answer)
        return wait()

    def yes(self, holder, tool, **arguments):
        return self.settles(holder, {"answer": "allow"}, self.later(holder, tool, **arguments))

    def no(self, holder, tool, why="", **arguments):
        return self.settles(holder, {"answer": "deny", "reason": why}, self.later(holder, tool, **arguments))

    def child(self, works=True):
        """The thread that was made since this was asked last."""
        self.until(lambda: set(self.threads) - self.old, "there is a new thread")
        new = list(self.threads)[-1]
        self.old = set(self.threads)
        if works:
            self.until(lambda: self.rests(new), "the new thread is done")
            self.token(new)
        return new

    def about_wish(self, thread):
        self.until(lambda: self.threads[thread].get("onward"), "it wants to go")
        self.note("where it wants to go", self.threads[thread]["onward"])

    def about(self, *threads):
        for it in threads:
            self.until(lambda: self.rests(it), "it rests")
            of = self.threads[it]
            self.note("the thread", {key: of.get(key) for key in ("title", "account", "model", "effort", "mode", "state", "pinned", "unread", "extras", "work_on", "onward")})
            self.note("the branch", re.sub("[0-9a-f]{6}$", "…", of.get("branch") or "none"))
            self.look(it)


def secrets(d, one):
    for more in ({}, {"label": "Key"}, {"label": "Key", "reason": "x", "url": "file://x"}, {"label": "Key", "reason": "x", "fields": [{"name": "a b", "label": "A"}]},
                 {"label": "Key", "reason": "x", "fields": [{"name": "a"}]}, {"label": "Key", "reason": "x", "fields": [{"name": "a%d" % it, "label": "A"} for it in range(9)]}):
        d.use(one, "request_secret", **more)

    def give(thread, **values):
        return lambda request: d.asked("answer_secret", thread=thread, request=request, **values)

    said = d.settles(one, give(one, values={"": " s3cret "}), d.later(one, "request_secret", label="Key", reason="To sign in", url="https://example.com", placeholder="abc"))
    file = json.loads(said["ok"]["text"])["file"]
    d.note("the file", open(file).read())
    two = [{"name": "user", "label": "User", "secret": False}, {"name": "code", "label": "Code", "optional": True}]

    def wrong(request):
        for values in ({}, {"user": " "}, {"other": "x"}, {"code": "x"}, {"user": "me", "code": "x" * 5000}):
            give(one, values=values)(request)
        give(one, values={"user": "me"})(request)
        give(one, values={"user": "me"})(request)

    d.settles(one, wrong, d.later(one, "request_secret", label="Login", reason="x", fields=two))
    d.no(one, "request_secret", label="Another", reason="x")
    d.asked("answer_secret", thread=one, request=P, values={"": "x"})


def letters(d, one, two, far):
    for more in ({"thread": two}, {"text": "Hi"}, {"thread": one, "text": "Hi"}, {"thread": far, "text": "Hi"}, {"thread": number(2, 99), "text": "Hi"}):
        d.use(one, "agent_send", **more)
    before = d.turns[two]["id"]

    def read():
        """What is told comes over another connection than the answer to a tool, so the turn may not be known yet."""
        nonlocal before
        d.until(lambda: d.turns[two]["id"] != before and d.rests(two), "it was read")
        before = d.turns[two]["id"]

    d.use(one, "agent_send", thread=two, text="  Hello there  ")
    read()
    for path, text in ((os.path.join(d.work, "a b.txt"), "Some text"), (os.path.join(d.work, "sub", "c.txt"), "More"), (os.path.join(d.data, "..", "outside.txt"), "x")):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w") as file:
            file.write(text)
    for files in (["none.txt"], ["sub"], ["../outside.txt"], ["a%d" % it for it in range(9)], ["a b.txt", "./sub/../sub/c.txt", os.path.join(d.work, "a b.txt")]):
        d.use(one, "agent_send", thread=two, text="Look at this", files=files)
    read()
    d.run(command="configure", thread=two, model=None, effort=None, mode="full")
    d.no(one, "agent_send", thread=two, text="May I?")
    d.no(one, "agent_send", thread=two, text="May I?", why=" Not now ")
    d.yes(one, "agent_send", thread=two, text="May I?")
    read()
    for paused in (True, False):
        d.asked("pause_agents", paused=paused)
        d.use(one, "machine_status")
        d.use(two, "agent_send", thread=one, text="Now or later")
        if paused:
            status = d.asked("status")["ok"]
            d.heard.pop()
            d.note("the status", {key: status[key] for key in ("agents_paused", "tasks_at_once", "held", "threads", "active_turns", "open_requests")})
    d.until(lambda: len(d.threads[one].get("queue", [])) == 2, "both wait")
    waits = d.threads[one]["queue"]
    d.note("what waits", [it["text"] for it in waits])
    d.use(one, "thread_queue", act="list")
    for more in ({"act": "none"}, {"act": "remove"}, {"act": "change", "message": waits[0]["turn"]}):
        d.use(one, "thread_queue", **more)
    d.yes(one, "thread_queue", act="change", message=waits[0]["turn"], text="Changed")
    d.yes(one, "thread_queue", act="move", message=waits[0]["turn"])
    d.no(one, "thread_queue", act="remove", message=waits[0]["turn"])
    d.yes(one, "thread_queue", act="remove", message=waits[0]["turn"])
    d.yes(one, "thread_queue", act="remove", message=waits[0]["turn"])
    d.note("what waits", [it["text"] for it in d.threads[one]["queue"]])
    d.yes(one, "thread_queue", act="remove", message=waits[1]["turn"])
    for more in ({"threads": []}, {"threads": [one]}, {"threads": [far]}, {"threads": "x"}, {"threads": [two], "minutes": 1}):
        d.use(one, "agent_wait", **more)
    d.begins(two, "ask", "waiting")
    d.use(one, "agent_wait", threads=[two])
    # It asks already, so this waits for nothing. It is there before the answer, or it would hear of what came of that.
    d.later(one, "agent_wait", threads=[two])()
    d.run(command="answer", thread=two, request=d.request(two), answer={"answer": "deny"})
    d.until(lambda: d.rests(two), "it goes on")
    d.use(one, "agent_wait", threads=[two])


def tasks(d, one, two):
    d.use(one, "task_status")
    for more in ({}, {"title": "A"}, {"title": "A", "task": "B", "kind": "x"}, {"title": "A", "task": "B", "mode": "x"}, {"title": "A", "task": "B", "mode": "full"},
                 {"title": "A", "task": "B", "account": "none"}, {"title": "A", "task": "B", "model": "none"}, {"title": "A", "task": "B", "effort": "none"}):
        d.use(one, "task_start", **more)
    d.use(one, "task_start", title="Look around", task="Say hello", wait=True)
    first = d.child()
    d.about(first)
    d.use(one, "task_start", title="Another one of these, with a name that is much too long", task="Say it", kind="hard", mode="read_only", effort="low")
    second = d.child()
    d.begins(second, "hang", "running")
    d.use(one, "task_status")
    # What was not sent to the server is there too.
    git, server = [GIT, "-C", d.work], os.path.join(os.path.dirname(d.data), "server.git")
    for run in ([GIT, "init", "-qb", "main", "--bare", server], [*git, "remote", "add", "origin", server], [*git, "push", "-qu", "origin", "main"], [*git, "commit", "-qm", "Not sent", "--allow-empty"]):
        subprocess.run(run, env=d.space["ENVIRONMENT"], check=True, capture_output=True)
    d.use(one, "task_start", title="In a tree", task="Say it", worktree=True, model="best")
    third = d.child()
    d.note("its last commit", subprocess.run([GIT, "-C", d.threads[third]["workdir"], "log", "-1", "--format=%s"], env=d.space["ENVIRONMENT"], check=True, capture_output=True, text=True).stdout)
    d.asked("move_thread_to", thread=first, project=None)
    d.asked("tasks")
    for most in (1, 5):
        d.asked("tasks_at_once", most=most)
    d.use(one, "task_start", title="Too many", task="No")
    d.asked("tasks_at_once", most=6)
    for more in ({"account": "claude", "most": 1}, {"account": "claude", "most": 7}, {"account": "codex", "most": 2}):
        d.asked("account_tasks_at_once", **more)
    d.use(one, "task_start", title="Too many", task="No")
    d.asked("account_tasks_at_once", account="claude", most=None)
    d.asked("account_tasks")
    d.use(first, "task_start", title="Below", task="Say more")
    fourth = d.child()
    d.use(fourth, "task_start", title="Deeper", task="No")
    d.use(two, "task_report", result="Done")
    d.use(fourth, "task_report", result=" ")
    d.use(fourth, "task_report", result="All is well")
    d.until(lambda: d.rests(first), "the first heard of it")
    for it in (two, "x", second):
        d.use(one, "task_cancel", thread=it)
    d.until(lambda: d.state(second) == "stopped", "the second stopped")
    d.begins(first, "hang", "running")
    d.begins(fourth, "hang", "running")
    d.run(command="stop", thread=first)
    d.until(lambda: d.rests(first) and d.rests(fourth), "both stopped")
    # The user wrote to both, so the chain is at its beginning.
    whose, to = first, fourth
    for _ in range(8):
        before = d.turns[to]["id"]
        d.use(whose, "agent_send", thread=to, text="Go on")
        d.until(lambda: d.turns[to]["id"] != before and d.rests(to), "it was read")
        whose, to = to, whose
    d.use(whose, "task_start", title="One too many", task="No")
    d.use(whose, "task_status")
    assert not any(it.get("title") == "One too many" for it in d.threads.values()), "nobody writes to that thread"
    d.about(first, second, third, fourth)


def teams(d, one):
    d.asked("model_classes")
    for more in ({"model": "claude-opus-4-6", "class": "cheap"}, {"model": "best", "class": None}, {"model": "mine", "class": "strong"}):
        d.asked("model_class", account="claude", **more)
    d.use(one, "task_start", title="Cheap", task="Say it", kind="light")
    d.about(d.child())
    d.asked("team_templates")
    d.asked("save_team_template", template=TEMPLATE)
    d.asked("save_team_template", template={**TEMPLATE, "name": "Mine ", "project": P, "base": "frugal", "advisor_elsewhere": False})
    d.asked("save_team_template", template={**TEMPLATE, "name": " "})
    d.asked("team", thread=one, template="None")
    d.use(one, "advisor_ask", question="May I?")
    for more in ({"team": "balanced"}, {"template": "Mine"}):
        d.asked("team", thread=one, **more)
        d.lists(one, "of a team")
    d.use(one, "task_start", title="Search", task="Say it", kind="search")
    d.about(d.child())
    d.asked("remove_team_template", name="Mine", project=P)
    d.asked("remove_team_template", name="Mine")
    d.asked("team", thread=one)
    d.asked("advised", thread=one, on=True)
    d.lists(one, "with an advisor")
    d.use(one, "advisor_ask", question=" ")
    d.use(one, "advisor_ask", question="May I?", account="none")
    for at in range(4):
        d.use(one, "advisor_ask", question="Is it %d?" % at)
    advisor = d.child()
    d.about(advisor)
    d.use(advisor, "agent_send", thread=one, text="Hi")
    d.use(advisor, "task_start", title="A", task="B")
    d.asked("advised", thread=one, on=False)


def threads(d, one, two, far):
    d.use(one, "tell_user", text=" ")
    d.use(one, "tell_user", text="*See* this")
    for more in ({"act": "none"}, {"act": "rename"}, {"act": "snooze"}, {"act": "snooze", "hours": 0}, {"act": "pin", "thread": far}, {"act": "pin", "thread": "x"}):
        d.use(one, "thread_change", **more)
    for more in ({"act": "rename", "title": " New "}, {"act": "pin"}, {"act": "unread"}, {"act": "unpin"}, {"act": "archive"}, {"act": "settle"}):
        d.use(one, "thread_change", **more)
    for more in ({"act": "settle"}, {"act": "reopen"}, {"act": "configure"}, {"act": "configure", "model": "none"}, {"act": "configure", "effort": "none"},
                 {"act": "configure", "model": "best", "effort": "low"}, {"act": "fork"}, {"act": "merge_back"}):
        d.yes(one, "thread_change", thread=two, **more)
    d.child(works=False)
    d.no(one, "thread_change", thread=two, act="archive")
    d.yes(one, "thread_start", title="Apart", task="Say it")
    apart = d.child()
    d.use(one, "thread_start", title="Apart", task="Say it", mode="full")
    d.use(one, "list_threads", search="hello THERE")
    d.use(one, "list_threads", search="nobody said this")
    d.about(two, apart)


def projects(d, one):
    d.use(one, "list_projects")
    for more in ({"act": "none"}, {"act": "add"}, {"act": "add", "folder": "here"}, {"act": "clone", "folder": d.work}, {"act": "rename"}, {"act": "rename", "name": "x"},
                 {"act": "archive", "project": number(1, 99)}):
        d.use(one, "change_project", **more)
    d.no(one, "change_project", act="clone", folder=d.work, address="https://example.com/a.git")
    d.yes(one, "change_project", act="add", folder=os.path.join(d.data, "none"))
    d.yes(one, "change_project", act="add", folder=d.work)
    d.yes(one, "change_project", act="create", folder=d.work)
    d.yes(one, "change_project", act="create", folder=os.path.join(d.data, "none", "none"))
    said = d.yes(one, "change_project", act="create", folder=os.path.join(d.data, "New one"))
    d.note("a repository", os.path.isdir(os.path.join(d.data, "New one", ".git")))
    made = re.search("id ([0-9a-f-]+)", said["ok"]["text"])[1]
    for more in ({"act": "rename", "name": "Newer"}, {"act": "archive"}, {"act": "reopen"}, {"act": "remove"}):
        d.yes(one, "change_project", project=made, **more)
    d.use(one, "list_projects")
    d.use(one, "thread_worktree", act="none")
    d.use(one, "thread_worktree", act="enter")


def places(d, one, two):
    """Turns that end, since a thread only moves then, and folders that builds fill."""
    def ends(why):
        d.run(command="stop", thread=one)
        d.until(lambda: d.rests(one), why)

    def goes_on(then):
        d.until(lambda: then in json.dumps(d.turns.get(one)) + d.words and d.rests(one), "it goes on with %r" % then)

    def stands(why):
        of = d.threads[one]
        d.note(why, {"branch": of.get("branch"), "apart": of["workdir"] != d.work, "files": sorted(it for it in os.listdir(of["workdir"]) if it != "arguments")})

    def builds(folder, size):
        target = os.path.join(folder, "target")
        os.makedirs(target, exist_ok=True)
        for name, said in ((".rustc_info.json", "{}"), ("CACHEDIR.TAG", "Signature: 8a477f597d28d172789f06886806bc55"), ("large", "x" * size)):
            with open(os.path.join(target, name), "w") as file:
                file.write(said)
        with open(os.path.join(folder, "Cargo.toml"), "w") as file:
            file.write("[package]")

    def free(said):
        d.heard[-1] = (d.heard[-1][0], json.loads(re.sub(r"projects are: [\d.]+ GB", "projects are: much", json.dumps(d.heard[-1][1]))))

    d.asked("switch_tool_group", group="storage", on=True)
    d.use(one, "clean_build_folder", path=os.path.join(d.work, "target"))
    free(d.use(one, "storage_status"))
    builds(d.work, 3_300_000)
    free(d.use(one, "storage_status"))
    d.use(one, "clean_build_folder", path=os.path.join(d.work, "target"))
    d.yes(one, "change_project", act="clone", folder=os.path.join(d.data, "Cloned"), address=d.work)
    d.yes(one, "change_project", act="clone", folder=os.path.join(d.data, "Cloned"), address=d.work)
    d.yes(one, "change_project", act="clone", folder=os.path.join(d.data, "Another"), address=os.path.join(d.data, "nothing"))
    d.use(one, "list_projects")
    with open(os.path.join(d.work, "loose.txt"), "w") as file:
        file.write("not committed")
    d.use(one, "thread_worktree", act="enter", branch="moved", then="First things")
    ends("it stopped to move")
    goes_on("First things")
    stands("in a worktree")
    d.begins(one, "hang", "running")
    d.use(one, "thread_worktree", act="enter", branch="main", carry=False, then="Second things")
    ends("it stopped to move to a branch that is taken")
    goes_on("Second things")
    stands("still there")
    builds(d.threads[one]["workdir"], 10_000)
    free(d.use(one, "storage_status"))
    own = os.path.join(d.threads[one]["workdir"], "target")
    d.begins(one, "hang", "running")
    d.use(one, "clean_build_folder", path=own)
    ends("it stopped to be tidied up")
    d.use(one, "clean_build_folder", path=own)
    d.begins(one, "hang", "running")
    d.use(one, "thread_worktree", act="leave", carry=False)
    ends("it stopped to leave")
    d.until(lambda: d.threads[one]["workdir"] == d.work, "it is back")
    stands("in the folder of the project")
    d.use(one, "thread_worktree", act="leave")
    d.begins(one, "hang", "running")
    d.use(one, "machine_go_back", why="It is done.", first="Go on.")
    ends("it stopped to go to another computer")
    goes_back(d, one)


def goes_back(d, one):
    """A thread is handed over, here to the same daemon. The agent there can ask to go back."""
    id, known = number(3, 1), set(d.threads)
    parcel = d.ask("hand_out", thread=one, handover=id)["ok"]
    d.ask("take_over", parcel=parcel, project=P, account="claude", **{"from": "here", "story": "What was said"})
    d.ask("handed_over", thread=one, handover=id, to="there")
    d.until(lambda: set(d.threads) - known, "it came")
    new = next(iter(set(d.threads) - known))
    d.ask("arrived", thread=new, handover=id)
    d.send(new, "Hello")
    d.token(new)
    d.note("whether it can go back", [[it["name"] for it in d.ask("own_tools", token=d.token(holder))["ok"]["tools"] if "back" in it["name"]] for holder in (one, new)])
    d.begins(new, "hang", "running")
    for more in ({}, {"why": "It is done."}, {"why": "It is done.", "first": " Go on. "}):
        d.use(new, "machine_go_back", **more)
    d.about_wish(new)
    d.run(command="stop", thread=new)
    d.until(lambda: d.rests(new), "it stopped to go back")


def story(d):
    d.begin()
    other = number(1, 2)
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    d.run(command="add_project", id=other, name="Two", root=os.path.join(d.data))
    one, two, far = d.new(1), d.new(2), d.new(3, other)
    d.run(command="rename", thread=two, title="Second")
    for group in ("thread-control", "projects"):
        d.asked("switch_tool_group", group=group, on=True)
    for it in (one, two):
        d.send(it, "Hello")
        d.token(it)
    d.old = set(d.threads)
    d.use(one, "tell_user", text="Nobody works")
    d.use(one, "request_secret", label="Key", reason="x")
    d.use(one, "thread_change", act="archive")
    d.begins(one, "hang", "running")
    try:
        PARTS[os.environ.get("PART", "")](d, one, two, far)
        d.run(command="stop", thread=one)
        d.until(lambda: d.state(one) != "running", "it stopped")
        d.about(one)
        d.end()
    finally:
        d.note("in the end", [(it.get("title"), d.state(id), it.get("queue")) for id, it in d.threads.items()])
        told = [it for it in d.told if it[0] == "conversation"]
        d.told, d.said = [], d.heard + told + d.said


PARTS = {
    "": lambda d, one, two, far: (secrets(d, one), letters(d, one, two, far), threads(d, one, two, far), projects(d, one)),
    "places": lambda d, one, two, far: places(d, one, two),
    "teams": lambda d, one, two, far: (tasks(d, one, two), teams(d, one)),
}
agent["Daemon"] = Daemon
if __name__ == "__main__":
    agent["main"](story)
