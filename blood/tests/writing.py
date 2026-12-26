"""Has stand-ins for agents write titles, names of branches and messages of commits for both daemons, and compares it.

    python writing.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe, codex.exe and op.exe> <folder of its own>

Windows only, needs Git, takes about a minute, and ends with 1 if something differs. Nothing is ever sent to a model. With
`slow` behind the others, it also waits for a model that never says how a branch is called.
"""
import base64
import json
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
base = {"__name__": "turns", "__file__": os.path.join(HERE, "turns.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "turns.py", "exec"), base)
choices = {"__name__": "choices", "__file__": os.path.join(HERE, "choices.py")}
exec(compile(open(choices["__file__"], encoding="utf-8").read(), "choices.py", "exec"), choices)
P, number = base["P"], base["number"]
PIXEL = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")


class Daemon(base["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        choices["prepare"](self)
        self.notes = os.path.join(os.path.dirname(self.data), "asked")
        os.makedirs(self.notes)
        self.space["ENVIRONMENT"].update(STAND_IN_ASKED=self.notes, CLAUDECODE="1", CLAUDE_CODE_ENTRYPOINT="cli")
        self.last_thread = 0

    def asked(self):
        """All that was asked since, in an order that does not depend on the time."""
        found = []
        for name in sorted(os.listdir(self.notes)):
            with open(os.path.join(self.notes, name), encoding="utf-8") as file:
                found.append(json.loads(file.readline()))
            os.remove(os.path.join(self.notes, name))
        return [self.even(it) for it in sorted(found, key=lambda it: it["told"])]

    def waits(self, most):
        end = time.perf_counter() + 12
        while len([it for it in os.listdir(self.notes) if it.endswith(".json")]) < most:
            if time.perf_counter() > end:
                raise RuntimeError("%s: only %s of %d were asked" % (self.name, os.listdir(self.notes), most))
            time.sleep(0.02)
        time.sleep(0.4)

    def shows(self, what):
        it = self.threads[self.thread]
        self.heard.append((what, {"title": it["title"], "branch": it.get("branch"), "asked": self.asked()}))
        if it.get("branch"):
            self.heard.append(("branches", self.git("branch", "--format=%(refname:short)")))

    def new(self, name=None, **more):
        self.last_thread += 1
        self.thread = number(2, self.last_thread)
        if name:
            more = {"branch": name.replace("END", self.thread[-6:]), "base": "main", "workdir": "", **more}
        self.run(**{"command": "create_thread", "id": self.thread, "project": P, "account": "claude", "workdir": self.work, **more})
        return self.thread

    def begins_with(self, text, most, **says):
        """The first message, and then until so many questions were asked."""
        if says:
            text = "%s {%s}" % (text, json.dumps(says))
        self.turn(self.thread, command="send", text=text)
        self.waits(most)
        self.shows(text)

    def asks(self, call, **more):
        answer = self.tell(call, **more)
        self.heard.append((call, [more, self.said[-1][1]]))
        return answer


def titles(d):
    d.new()
    d.begins_with("Fix the login", 1, title="  \"Login   Repair\" \nmore")
    for name, data in (("shot.png", PIXEL), ("notes.txt", b"notes")):
        with open(os.path.join(d.data, name), "wb") as file:
            file.write(data)
    d.new()
    files = [{"name": it, "path": os.path.join(d.data, it), "image": it.endswith("png")} for it in ("shot.png", "notes.txt")]
    d.turn(d.thread, command="send", text='Look at this {{"title": "Pixels"}}', attachments=files)
    d.waits(1)
    d.shows("with files")
    d.new()
    d.begins_with("It is none", 1, title="New thread")
    d.new()
    d.begins_with("Not at once", 2, title="Second Try", once="status 500")
    d.new()
    d.begins_with("Never", 1, title="No", fail="You've hit your limit")
    d.new()
    d.begins_with("/compact", 0)
    d.new()
    d.run(command="send", thread=d.thread, text='Slow {{"title": "Too late", "wait_title": 1}}')
    d.run(command="rename", thread=d.thread, title="Mine")
    d.waits(1)
    time.sleep(1.2)
    d.shows("renamed meanwhile")
    d.new(account="codex")
    d.asks("write_title", thread=d.thread)
    d.asks("write_title", thread=number(2, 99))
    d.asks("write_title", thread="none")
    d.turn(number(2, 1), command="send", text='And the logout [the words](answer:x) {{"title": "Login and Logout"}}')
    d.asked()
    for at in (1, 3, 5):
        d.thread = number(2, at)
        d.asks("write_title", thread=d.thread)
        time.sleep(0.2)
        d.shows("anew")


def branches(d):
    def writing(**more):
        d.asks("set_writing", writing=more)

    for more, text, says in (
            ({}, "Add a search", {"branch": "Add Search!"}), ({}, "Add a search again", {"branch": "add search"}), ({"prefix": "me/work/"}, "Prefix", {"branch": "Feat/Prefix"}),
            ({"naming": "kind"}, "Kind", {"branch": "fix/kind-of"}), ({"naming": "own", "naming_words": "Begin with me."}, "Own", {"branch": "me/ABC-1_x"}),
            ({"naming": "own"}, "Taken", {"branch": "me/ABC-1_x"}), ({"naming": "own"}, "Bad", {"branch": "a b"}), ({"prefix": "x"}, "No answer", {"other": 1}),
            ({"prefix": "x"}, "Empty", {"branch": " - "})):
        writing(**more)
        d.new("crucible/%s-END" % text.lower().replace(" ", "-"))
        d.begins_with(text, 2, **{"title": "The " + text, **says})
    d.new("crucible/failed-END")
    d.begins_with("Failed", 2, fail="Quota")
    for name in ("crucible/issue-7-crash-END", "task/fix-END", "crucible/other"):
        d.new(name)
        d.begins_with("Issue #7: Named", 1, title="Stays", branch="Never")
    # Only words of the message, so the pull request must not close an issue.
    d.new("crucible/issue-2-of-the-list-END")
    d.begins_with("Issue 2 of the list", 2, fail="Quota")
    # Somebody else has it already.
    d.git("branch", "crucible/there-%s" % number(2, d.last_thread + 1)[-6:])
    d.new("crucible/there-END")
    d.begins_with("There", 1, title="There", branch="known")
    d.new("crucible/stops-END")
    d.run(command="send", thread=d.thread, text='Stop {{"title": "Stops", "branch": "never", "wait_branch": 2}}')
    d.waits(2)
    d.run(command="stop", thread=d.thread)
    d.until(lambda: d.rests(d.thread), "it stopped")
    d.shows("stopped")
    d.send(d.thread, "nothing")
    d.shows("and goes on")
    if "slow" in sys.argv:
        d.new("crucible/slow-END")
        d.run(command="send", thread=d.thread, text='Wait {{"title": "Waits", "branch": "never", "wait_branch": 24}}')
        d.until(lambda: d.rests(d.thread), "it began without a name", 30)
        d.shows("slow")


def commits(d):
    def commit(text, call="commit", files={}, **more):
        for path, words in files.items():
            d.write(path, words)
        d.asks(call, thread=d.thread, message=text, write=True, **more)
        d.heard.append(("log", [d.git("log", "-1", "--format=%s%n%b", "--name-only"), d.git("status", "--porcelain"), d.git("branch", "--show-current")]))
        d.shows("a commit")

    d.asks("set_writing", writing={"writer": {"account": "claude", "model": "best", "effort": "high"}})
    d.write("AGENTS.md", " Be brief.\n")
    d.write("CLAUDE.md", "Be kind.")
    d.git("add", "-A")
    d.git("commit", "-qm", "Know the rules")
    d.new()
    d.begins_with("Write commits", 1, title="Commits")
    commit("", files={"one.txt": '{{"subject": "Add one.", "body": "- one\\n\\nCo-Authored-By: Claude <noreply@anthropic.com>"}}\n'})
    commit("  ", files={"two.txt": '{{"subject": "%s"}}\n' % ("long " * 20), "three.txt": "3"}, paths=["two.txt"], call="commit_part")
    commit("")
    commit("Mine", files={"four.txt": "4"})
    d.asks("set_writing", writing={"style": "conventional"})
    commit("", files={"\u00e4 five.txt": '{{"subject": "feat: Add five", "body": "b"}}\n'})
    commit("", files={"six.txt": '{{"subject": "...", "body": "b"}}\n'})
    d.asks("set_writing", writing={"style": "own", "style_words": "In German.", "forge_writer": {"account": "claude", "model": "best"}, "writer": {"account": "codex", "model": "gpt-best"}})
    commit("", files={"seven.txt": '{{"fail": "Too busy", "body": "b"}}\n'})
    commit("", files={"eight.txt": '{{"subject": "Go: apart", "body": ""}}\n'}, apart=True, call="commit_part")
    commit("")
    d.asks("commit", thread=number(2, 99), message="", write=True)
    d.run(command="trust_project", project=P, trusted=False)
    d.asks("commit", thread=d.thread, message="", write=True)
    d.run(command="trust_project", project=P, trusted=True)
    # Nothing that is said to a model on this computer goes to another one.
    d.asks("set_writing", writing={})
    d.asks("model_class", account="claude", model="best", **{"class": "local"})
    d.new(model="best")
    d.begins_with("Alone", 0, title="Never")
    commit("", files={"nine.txt": '{{"subject": "Never"}}\n'})


def story(d):
    choices["ask"](d, "check_accounts", silent=True)
    d.run(command="add_project", id=P, name="The \"shop\"", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    d.asks("set_writing", writing={"titles": "Short."})
    titles(d)
    branches(d)
    commits(d)


def main():
    def tell(d):
        d.begin()
        try:
            story(d)
            d.end()
        finally:
            d.heard = [(what, d.even(it)) for what, it in d.heard]

    choices["space"]["Daemon"] = Daemon
    choices["compare"](tell, lambda d: [])


if __name__ == "__main__":
    main()
