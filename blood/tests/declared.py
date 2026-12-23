"""Asks the daemon in Rust and the one in Blood for the actions that projects offer in a file, and compares what they say.

    python declared.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with the stand-ins> <folder of its own>

Windows only, takes a second, and ends with 1 if something differs.
"""
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(open(space["__file__"], encoding="utf-8").read(), "agent.py", "exec"), space)
P, ROOT = space["P"], space["ROOT"]


def story(d):
    d.process, d.client, _ = d.space["start"]()
    d.run(command="add_project", id=P, name="One", root=d.work)
    heard = []

    def ask(what, project=P):
        d.at += 1
        d.client.send({"id": 100000 + d.at, "call": "declared_actions", "project": project})
        while (answer := d.client.next()).get("id") != 100000 + d.at:
            pass
        answer.pop("id")
        heard.append((what, answer))

    ask("no such project", space["number"](1, 9))
    ask("nothing")
    folder = os.path.join(d.work, ".crucible")
    with open(folder, "w") as file:
        file.write("x")
    ask("a file in place of the folder")
    os.remove(folder)
    os.makedirs(folder)
    ask("no file")
    path = os.path.join(folder, "actions.json")

    def says(what, content):
        with open(path, "wb") as file:
            file.write(content if isinstance(content, bytes) else content.encode())
        ask(what)

    def one(**more):
        return json.dumps({"actions": [{"name": "Test", "command": "cargo test", **more}]})

    says("all of it", one(sign="test", keys="mod+t", page="localhost:80", opens_page=True, on_worktree=True, first=True, on_settle=True, ends=True))
    says("with a mark at the start", "\ufeff" + one())
    says("more than is known", one(more=[1]))
    says("no actions", '{"actions":[]}')
    says("50", json.dumps({"actions": [{"name": str(i), "command": "a"} for i in range(50)]}))
    says("51", json.dumps({"actions": [{"name": str(i), "command": "a"} for i in range(51)]}))
    says("twice", json.dumps({"actions": [{"name": "a", "command": "a"}] * 2}))
    for content in ("", "{", "[]", "{}", "null", '{"actions":{}}', '{"actions":[1]}', '{"actions":[{"name":"a"}]}', b"\xff", b'{"actions":[{"name":"\xff","command":"a"}]}'):
        says("odd: %r" % content, content)
    for more in ({"name": " "}, {"command": " "}, {"name": "a\nb"}, {"name": "a\tb"}, {"command": "a\n\tb"}, {"command": "a\rb"}, {"command": "a\u202eb"}, {"command": "a\u200bb"}, {"page": "a\u00adb"}, {"name": "a\U000e0041"}, {"name": "Tür 🎉"}, {"sign": "odd"}, {"sign": 1}):
        says(json.dumps(more), one(**more))
    says("large", one() + " " * (65536 - len(one())))
    says("too large", one() + " " * (65537 - len(one())))
    os.remove(path)
    os.mkdir(path)
    ask("a folder in place of the file")
    os.rmdir(path)
    os.rmdir(folder)
    outside = os.path.join(d.work, "..", "outside")
    os.makedirs(outside)
    with open(os.path.join(outside, "actions.json"), "w") as file:
        file.write(one())
    subprocess.run(["cmd", "/c", "mklink", "/J", folder, os.path.abspath(outside)], check=True, stdout=subprocess.DEVNULL)
    ask("a link to somewhere else")
    d.client.send({"id": 1, "call": "shutdown"})
    d.process.wait(20)
    return heard


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    rust, blood = (story(space["Daemon"](name, space[name.upper()])) for name in ("rust", "blood"))
    wrong = ["DIFFERENT %s\n  rust:  %s\n  blood: %s" % (a[0], a[1], b[1]) for a, b in zip(rust, blood) if a != b]
    print("\n".join(wrong) if wrong else "%d answers, all the same" % len(rust))
    sys.exit(1 if wrong else 0)


main()
