"""Asks the daemon in Rust and the one in Blood how the programs of the agents came to a computer and to update them.

    python installs.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, takes about half a minute, and ends with 1 if something differs. Nothing but stand-ins can be found, so nothing
is installed and nobody is asked.
"""
import json
import os
import re
import shutil
import sys
import time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
if __name__ == "__main__":
    source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
    space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
    exec(compile(source, "agent.py", "exec"), space)
    Daemon, ROOT, STAND_IN = space["Daemon"], space["ROOT"], space["STAND_IN"]

# Where each program lies below the folder of the user, and what lies there besides.
LAYOUTS = [
    {
        "claude": (".local\\bin\\claude.exe", []),
        "codex": ("npm\\codex.cmd", ["npm\\node_modules\\@openai\\codex\\package.json"]),
        "opencode": ("AppData\\Local\\pnpm\\opencode.cmd", []),
        "agy": ("AppData\\Local\\agy\\bin\\agy.exe", []),
        "fx": ("some where\\fx.cmd", []),
        "grok": ("npm\\grok.cmd", ["npm\\node_modules\\@xai-official\\grok\\package.json"]),
        "kiro-cli": ("some where\\kiro-cli.cmd", []),
        "muse": ("some where\\muse.cmd", []),
        "pi": ("some where\\pi.cmd", []),
    },
    {
        "claude": ("AppData\\Local\\Microsoft\\WinGet\\Links\\claude.exe", []),
        "codex": (".codex\\packages\\standalone\\current\\codex.cmd", []),
        "opencode": (".opencode\\bin\\opencode.cmd", []),
        "fx": ("tools\\node_modules\\.bin\\fx.cmd", []),
        "grok": ("mise\\shims\\grok.cmd", []),
        "muse": ("mise\\installs\\muse\\1\\muse.cmd", []),
        "pi": ("AppData\\Local\\Yarn\\Data\\global\\node_modules\\.bin\\pi.cmd", []),
    },
    {
        "codex": (".bun\\bin\\codex.cmd", []),
        "opencode": ("volta\\bin\\opencode.cmd", ["volta\\tools\\image\\packages\\opencode-ai\\package.json"]),
        "grok": ("free\\grok.cmd", []),
        "pi": ("free\\pi.cmd", ["free\\export-html\\x"]),
        "kiro-cli": ("chocolatey\\bin\\kiro-cli.cmd", []),
        "claude": ("old\\lib\\node_modules\\@anthropic-ai\\claude-code\\claude.exe", []),
    },
]
VERSIONS = [
    {"claude": "2.0.0 (Claude Code)", "codex": "codex-cli 3.9.0", "opencode": "2.0.0-beta.3", "agy": "1.2.3-R5", "fx": "fx 0.0.9", "grok": "grok 1.2.3 (abc)", "kiro-cli": "kiro-cli 1.0.0",
     "muse": "1.0.0", "pi": "0.9.0"},
    {"claude": "3.0.0 (Claude Code)", "codex": "codex-cli 9.1.0", "opencode": "1.2.3", "fx": "fx 0.0.1", "grok": "grok 5.0.0-rc.1", "muse": "1.0.0-R4", "pi": "5.0.0"},
    {"claude": "2.0.1 (Claude Code)", "opencode": "0.9.0", "grok": "grok 6.0.0", "kiro-cli": "kiro-cli 1.0.0", "pi": "v5"},
]


def script(path, name, more=""):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\r\n") as file:
        file.write('@rem %s\n@"%%STAND_IN_PYTHON%%" "%s" %s %%*\n' % (more, os.path.join(HERE, "installers.py"), name))


class Place(Daemon):
    def __init__(self, name, program, at):
        super().__init__(os.path.join(name, str(at)), program)
        self.home = os.path.join(ROOT, name, str(at), "home")
        self.notes = os.path.join(ROOT, name, str(at), "notes")
        os.makedirs(self.notes)
        tools = os.path.join(self.home, "tools-first")
        for tool in ("npm", "pnpm", "yarn", "bun", "volta", "curl", "powershell"):
            script(os.path.join(tools, tool + ".cmd"), tool)
        folders = [tools]
        for agent, (path, others) in LAYOUTS[at].items():
            path = os.path.join(self.home, path)
            if path.endswith(".exe"):
                os.makedirs(os.path.dirname(path), exist_ok=True)
                shutil.copy(os.path.join(STAND_IN, "claude.exe"), path)
            else:
                script(path, agent, "muse-code/launcher-1" if agent == "muse" and at == 0 else "")
            for it in others:
                it = os.path.join(self.home, it)
                os.makedirs(os.path.dirname(it), exist_ok=True)
                open(it, "w").close()
            folders.append(os.path.dirname(path))
        # The program that stands in for one that is an `.exe` gets no name, so each has a script of its own.
        environment = self.space["ENVIRONMENT"]
        for agent in ("claude", "agy"):
            file = os.path.join(self.notes, "as-%s.py" % agent)
            with open(file, "w", encoding="utf-8") as out:
                out.write("import runpy, sys\nsys.argv[1:1] = [%r]\nrunpy.run_path(%r, run_name='__main__')\n" % (agent, os.path.join(HERE, "installers.py")))
            environment["STAND_IN_" + agent.upper()] = file
        environment.update(PATH=";".join(folders), LOCALAPPDATA=os.path.join(self.home, "AppData", "Local"), TOOLS=self.notes, VERSIONS=json.dumps(VERSIONS[at]),
                           npm_config_user_agent="npx", AGY_CLI_DISABLE_AUTO_UPDATE="1", CODEX_HOME=os.path.join(self.home, "other"))
        self.heard = []

    def even(self, it, key=""):
        if isinstance(it, str):
            for folder in (os.path.dirname(self.home), json.dumps(os.path.dirname(self.home))[1:-1], os.path.dirname(self.home).replace("\\", "/")):
                it = it.replace(folder, "<folder>")
            it = it.replace(os.environ["TEMP"], "<temp>")
        return super().even(it, key)

    def ask(self, call, **more):
        self.at += 1
        number = 100000 + self.at
        self.client.send({"id": number, "call": call, **more})
        self.heard.append((json.dumps([call, more]), self.answer(number)))
        # What was asked for it, in no certain order.
        done = []
        for name in os.listdir(self.notes):
            if re.match(r"\d+-.*json", name):
                with open(os.path.join(self.notes, name), encoding="utf-8") as file:
                    done.append(self.even(json.load(file)))
                os.remove(os.path.join(self.notes, name))
        self.heard.append(("what was run for " + call, sorted(done, key=json.dumps)))
        return self.heard[-2][1]

    def answer(self, number):
        while (answer := self.client.next()).get("id") != number:
            pass
        answer.pop("id")
        if answer.get("ok", {}).get("checked"):
            answer["ok"]["checked"] = "a time"
        return answer

    def next(self, says, code, waits=False):
        with open(os.path.join(self.notes, "next.txt"), "w", encoding="utf-8") as file:
            json.dump({"says": says, "code": code, "waits": waits}, file)


def story(d, at):
    d.begin()
    d.ask("check_accounts")
    d.ask("installs")
    d.ask("installs")
    d.ask("installs", fresh=True)
    d.ask("set_upkeep", upkeep={"every": 300, "updates": False, "installs": False})
    d.ask("installs", fresh=True)
    d.ask("install", provider="nobody")
    for provider in ("claude", "codex", "opencode", "antigravity", "fx", "grok", "kiro", "muse", "pi"):
        d.ask("install", provider=provider)
    if at:
        return d.end()
    d.next([("out", "adding\rlinking\r\n"), ("err", "npm error code EBUSY\nnpm error path C:\\x\nnpm error  it is in use\nnpm error A complete log\n")], 1)
    d.ask("install", provider="codex")
    d.next([("out", "\x1b[31mAn Error  happened\x1b[0m\nand more\n")], 3)
    d.ask("install", provider="pi")
    d.next([("err", "one\ntwo\x07three " + "ä" * 300)], 1)
    d.ask("install", provider="pi")
    d.next([], 7)
    d.ask("install", provider="pi")
    # Two at once, of which the second one waits.
    d.next([("out", "first\n\x1b[2Ksecond\n"), ("out", "not yet a line")], 0, waits=True)
    d.client.send({"id": 1, "call": "install", "provider": "pi"})
    end = time.time() + 10
    while time.time() < end:
        d.client.send({"id": 2, "call": "installs"})
        found = d.answer(2)
        if any(it.get("running") == "second" for it in found["ok"]["installs"]):
            break
    d.heard.append(("while it runs", found))
    d.ask("install", provider="pi")
    d.client.send({"id": 3, "call": "install", "provider": "fx"})
    time.sleep(0.2)
    d.client.send({"id": 4, "call": "installs"})
    d.heard.append(("while two run", d.answer(4)))
    open(os.path.join(d.notes, "go"), "w").close()
    for _ in range(2):
        answer = d.client.next()
        # Whether the next one runs by then depends on the time.
        for it in answer["ok"]["installs"]:
            it.pop("running", None)
        d.heard.append(("the end of %d" % answer.pop("id"), answer))
    # Which one ends first, too.
    d.heard[-2:] = sorted(d.heard[-2:], key=lambda it: it[0])
    d.ask("installs")
    d.ask("check_accounts")
    d.end()


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    wrong, told = [], []
    places = [[Place(name, program, at) for at in range(len(LAYOUTS))] for name, program in (("rust", space["RUST"]), ("blood", space["BLOOD"]))]

    def run(d, at):
        try:
            story(d, at)
        except Exception as error:
            wrong.append("%s: %s: %s" % (d.name, type(error).__name__, error))
            d.process.kill()

    with ThreadPoolExecutor(3) as pool:
        for all in places:
            for at, d in enumerate(all):
                pool.submit(run, d, at)
    for name, all in zip(("rust", "blood"), places):
        said = [("%d %s" % (at, what), d.even(it)) for at, d in enumerate(all) for what, it in d.heard]
        told.append(said)
        with open(os.path.join(ROOT, name + ".txt"), "w", encoding="utf-8") as file:
            file.write("\n".join(json.dumps(it, sort_keys=True, ensure_ascii=False) for it in said))
    rust, blood = told
    if len(rust) != len(blood):
        wrong.append("%d and %d answers" % (len(rust), len(blood)))
    for ours, theirs in zip(rust, blood):
        if ours != theirs:
            one, other = (json.dumps(it[1], sort_keys=True, ensure_ascii=False) for it in (ours, theirs))
            at = max(0, len(os.path.commonprefix([one, other])) - 120)
            wrong.append("DIFFERENT %s\n  rust:  %s\n  blood: %s" % (ours[0], one[at:at + 700], other[at:at + 700]))
    print("\n".join(wrong) if wrong else "%d answers, all the same" % len(rust))
    sys.exit(1 if wrong else 0)


main()
