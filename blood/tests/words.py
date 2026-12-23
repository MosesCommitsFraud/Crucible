"""Has both daemons use what a server knows while something is written, and compares them: pull requests whose words a model
finds, titles of threads that name an issue, what the user may refer to, and the notes of a release.

    python words.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe, codex.exe, gh.exe and op.exe> <folder of its own>

Windows only, needs Git, takes about half a minute, and ends with 1 if something differs. Nothing is ever sent to a model,
`gh` is a stand-in, and Git may not speak with any server.
"""
import json
import os
import time

HERE = os.path.dirname(os.path.abspath(__file__))
guides = {"__name__": "guides", "__file__": os.path.join(HERE, "guides.py")}
exec(compile(open(guides["__file__"], encoding="utf-8").read(), "guides.py", "exec"), guides)
P, writing, number = guides["P"], guides["writing"], guides["writing"]["number"]


class Daemon(guides["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.git("remote", "set-url", "origin", "https://ada:hush@github.com/o/r.git")
        self.git("config", "remote.origin.pushurl", self.server)

    def answers(self, *all):
        with open(self.notes + "-gh.says", "w", encoding="utf-8") as file:
            json.dump(all, file)

    def questions(self, kinds):
        """What `gh` was asked of these kinds."""
        path = self.notes + "-gh"
        if not os.path.exists(path):
            return []
        with open(path, encoding="utf-8") as file:
            found = [json.loads(it) for it in file]
        os.remove(path)
        found = [[it["args"], it["input"], it["in"].replace(os.path.normcase(os.path.realpath(self.work)), "<folder>")] for it in found]
        return sorted((self.even(it) for it in found if any(kind in " ".join(it[0]) for kind in kinds)), key=json.dumps)

    def wants(self, call, *kinds, **more):
        self.questions([])
        self.asks(call, **more)
        self.heard.append(("asked gh", self.questions(kinds)))


def looked_for(d):
    def found(**more):
        return json.dumps({"data": more})

    person = [{"login": "mona", "name": " Mona L "}, {"login": "ben", "name": None}, {"name": "x"}]
    some = [{"__typename": "PullRequest", "number": 4, "title": "Fix", "state": "MERGED"}, {"__typename": "Issue", "number": 5, "title": "Broken", "state": "CLOSED"}, {"__typename": "Issue", "number": 41, "title": "Old", "state": "OPEN"}, {}]
    d.answers(["mentionableUsers", 0, found(repository={"mentionableUsers": {"nodes": person}}), ""],
              ["labels(first", 0, found(repository={"labels": {"nodes": [{"name": "bug", "color": "d73a4a", "description": "Broken"}, {"name": "odd", "color": "", "description": None}, {}]}}), ""],
              ["issueOrPullRequest", 0, found(repository={"issueOrPullRequest": some[2]}), ""], ["type: ISSUE", 0, found(search={"nodes": some}), ""],
              ["generate-notes", 0, json.dumps({"name": "v2", "body": "## What's new\n- \u00fc"}), ""])
    every = ("mentionableUsers", "labels(first", "issueOrPullRequest", "type: ISSUE", "generate-notes")
    for what in ("People", "Labels", {"References": "#"}, {"References": "!"}):
        for words in ("", " mo ", "41", 'a" repo:other/one {owner}'):
            d.wants("suggest", *every, project=P, what=what, words=words)
    d.wants("suggest", *every, project=number(1, 99), what="People", words="")
    for tag, target in (("v2", "main"), (" v2 ", ""), ("-x", ""), ("a b", ""), ("", "")):
        d.wants("release_notes", *every, project=P, tag=tag, target=target)
    d.wants("release_notes", *every, project=P, tag="v2")
    d.answers(["issueOrPullRequest", 1, "", "no such thing"], ["type: ISSUE", 0, found(search={"nodes": some}), ""], ["generate-notes", 1, "", "HTTP 403"], ["mentionableUsers", 1, "", "no network"])
    d.wants("suggest", *every, project=P, what={"References": "#"}, words="7")
    d.wants("suggest", *every, project=P, what="People", words="7")
    d.wants("release_notes", *every, project=P, tag="v2")


def linked(d):
    pull = {"number": 7, "title": "Lay out", "url": "https://github.com/o/r/pull/7", "state": "OPEN", "baseRefName": "main", "headRefName": "topic", "headRefOid": "c0ffee", "body": "Why " + "\u00fc" * 1300}
    d.answers(["pr view", 0, json.dumps(pull), ""])
    address = "https://github.com/o/r/"
    for text in (address + "pull/7", "See %sissues/3#x, (%spull/7/files) and %sissues/4" % (address, address, address), "https://github.com/o/other/issues/3", "https://example.org/a"):
        d.new()
        d.begins_with(text, 1, title="About it")
    d.asks("write_title", thread=number(2, 1))
    d.shows("anew")
    d.answers(["pr view", 1, "", "gone"], ["issue", 1, "", "gone"])
    d.new()
    d.begins_with(address + "pull/7 " + address + "issues/3", 1, title="Gone")


def opened(d):
    d.answers()
    d.git("fetch", "-q", d.server, "main:refs/remotes/origin/main")

    def branch(name, text, commits, **says):
        d.git("switch", "-q", "--no-track", "-c", name, "origin/main")
        d.new()
        d.begins_with(text, 1, title="The " + text, **says)
        for at, it in enumerate(commits):
            d.write("%s-%d.txt" % (name.replace("/", "-"), at), it)
            d.git("add", ".")
            d.git("commit", "-qm", it)

    def opens(**more):
        d.wants("open_pull", "pr create", thread=d.thread, **{"title": "", "write": True, **more})
        d.shows("what was asked")

    d.run(command="trust_project", project=P, trusted=True)
    branch("both", "Both", ["one", "two"], body="Because.\n\nCo-Authored-By: Claude <noreply@anthropic.com>")
    opens()
    opens(body="Mine", draft=True)
    opens(title="Mine")
    opens(title=" Mine ", body=" Own ")
    opens(write=False)
    opens(body="Co-authored-by: Claude <noreply@anthropic.com>")
    branch("7-fix", "Fails", ["only"], fail="Quota exceeded")
    opens()
    branch("many", "Many", ["one", "two"], fail="Quota exceeded")
    opens()
    branch("none", "None", [])
    opens()
    d.asks("set_writing", writing={"templates": False, "style": "own", "style_words": "In German.", "forge_writer": {"account": "codex", "model": "gpt-luna"}})
    branch("other", "Other", ["one"], body="B")
    opens()
    d.wants("open_pull", thread=number(2, 99), title="", write=True)


def underway(d):
    """While the message of a commit is written, and after that."""
    d.git("switch", "-q", "both")
    d.write("slow.txt", '{{"subject": "Slow", "wait_subject": 2}}\n')
    d.at += 1
    id = 100000 + d.at
    d.client.send({"id": id, "call": "commit", "thread": number(2, 1), "message": "", "write": True})
    time.sleep(1.2)
    d.asks("underway", thread=number(2, 1))
    while d.client.next().get("id") != id:
        pass
    d.asks("underway", thread=number(2, 1))
    d.heard.append(("log", d.git("log", "-1", "--format=%s")))


def beside(d):
    """Another repository of the project."""
    docs = os.path.join(d.work, "docs")
    d.git("init", "-qb", "main", docs)
    d.git("-C", docs, "commit", "-q", "--allow-empty", "-m", "nothing")
    d.write("docs/a.txt", '{{"subject": "Begin the docs"}}\n')
    for repository in (docs, os.path.join(d.work, "gone")):
        d.asks("within", repository=repository, ask={"call": "commit", "thread": d.thread, "message": "", "write": True})
    d.heard.append(("log", d.git("-C", docs, "log", "--format=%s")))
    d.shows("beside")


def story(d):
    d.tell("check_accounts")
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    looked_for(d)
    linked(d)
    opened(d)
    beside(d)
    underway(d)


if __name__ == "__main__":
    writing.update(Daemon=Daemon, story=story)
    writing["main"]()
