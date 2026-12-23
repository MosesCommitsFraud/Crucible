"""Runs the program for the command line in Rust and the one in Blood against one daemon, and compares what they say.

    python commands.py <crucible.exe in Rust> <crucible.exe in Blood> <crucibled.exe> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, takes a few seconds, and ends with 1 if something differs. Nothing is ever sent to a model.
"""
import json
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
PROGRAMS = {"Rust": sys.argv[1], "Blood": sys.argv[2]}
sys.argv[1:] = [PROGRAMS["Rust"], *sys.argv[3:]]
tools = {"__name__": "tools", "__file__": os.path.join(HERE, "tools.py")}
exec(compile(open(tools["__file__"], encoding="utf-8").read(), "tools.py", "exec"), tools)
P = tools["P"]
wrong, count = [], 0


def differs(what, said):
    global count
    count += 1
    if said["Rust"] != said["Blood"]:
        wrong.append(what)
        print("DIFFERENT: %s\n  Rust  %.900r\n  Blood %.900r" % (what, said["Rust"], said["Blood"]))


def even(text):
    # Every one of them leaves a line in the log.
    text = re.sub(r"(?m)^.* connected\r?\n", "", text)
    text = re.sub(r"crucible \d+\.\d+\.\d+", "crucible VERSION", text)
    return re.sub(r"\(os error \d+\)|\d+ min", "SOME", text.replace("\r\n", "\n"))


class Bridge:
    """An agent that uses `crucible mcp`."""

    def __init__(self, program, environment):
        self.process = subprocess.Popen([program, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=environment)

    def tell(self, line, answers=1):
        self.process.stdin.write((line + "\n").encode())
        self.process.stdin.flush()
        return [self.process.stdout.readline() for _ in range(answers)]

    def end(self):
        rest = self.process.communicate(timeout=20)[0]
        return self.process.returncode, rest


def one(program, environment, *arguments):
    ran = subprocess.run([program, *arguments], capture_output=True, env=environment, timeout=60)
    return ran.returncode, even(ran.stdout.decode()), even(ran.stderr.decode())


def lines(name, id=1, **arguments):
    return json.dumps({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": arguments}}, ensure_ascii=False)


def main():
    d = tools["Daemon"]("one", sys.argv[2])
    try:
        return compare(d)
    finally:
        # One that something went wrong with stays otherwise.
        if getattr(d, "process", None) and d.process.poll() is None:
            d.process.kill()


def compare(d):
    bare = {key: value for key, value in d.space["ENVIRONMENT"].items() if key not in ("CRUCIBLE_TOKEN", "CRUCIBLE_NOTE")}
    folder = bare["CRUCIBLE_DATA"]

    def both(what, *arguments, environment=bare):
        differs(what, {name: one(program, environment, *arguments) for name, program in PROGRAMS.items()})

    both("status without a daemon", "status")
    both("stop without a daemon", "stop")
    for arguments in ([], ["help"], ["-h"], ["--version"], ["-V"], ["start"], ["logs", "-n"], ["logs", "-n", "many"], ["logs", "-n", ""], ["logs", "-n", "+"],
                      ["logs", "-n", "99999999999999999999999"], ["storage", "clean"], ["stop", "nöw", "wörld"], ["mcp"]):
        both("crucible " + " ".join(arguments), *arguments)
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    thread = d.new(1)
    d.send(thread, "Hello")
    for name in PROGRAMS:
        target = os.path.join(d.work, name.ljust(5, "x"), "target")
        os.makedirs(os.path.join(target, "debug"))
        for file, text in (("CACHEDIR.TAG", "Signature: 8a477f597d28d172789f06886806bc55\n"), (".rustc_info.json", "{}"), ("debug/program", "x" * 1_260_000), ("debug/.cargo-lock", "")):
            open(os.path.join(target, file), "w").write(text)
    with open(os.path.join(folder, "crucibled.log"), "a", encoding="utf-8") as log:
        log.write("".join("Zeile %d: größer 漢字\n" % i for i in range(3000)))
    for arguments in (["status"], ["status", "--json"], ["logs", "-n", "0"], ["logs", "-n", "+100000"], ["storage"], ["storage", "--json"],
                      ["storage", "clean", "nowhere"], ["storage", "clean", ""], ["storage", "clean", d.work]):
        both("crucible " + " ".join(arguments), *arguments)
    said = {}
    for name, program in PROGRAMS.items():
        with open(os.path.join(folder, "crucibled.log"), "a", encoding="utf-8") as log:
            log.write("one\ntwo\nthree\n")
        said[name] = one(program, bare, "logs", "--lines", "3"), len(subprocess.run([program, "logs"], capture_output=True, env=bare).stdout.splitlines())
    differs("the end of the log", said)
    both("another way to write the folder", "status", environment=dict(bare, CRUCIBLE_DATA=folder.upper().replace("\\", "/")))
    said = {}
    for name, program in PROGRAMS.items():
        own = os.path.join(d.work, name.ljust(5, "x"), "target")
        ran = subprocess.run([program, "storage", "clean", os.path.join("..", os.path.basename(os.path.dirname(own)), "target")], capture_output=True, env=bare, cwd=os.path.dirname(own), timeout=60)
        said[name] = ran.returncode, ran.stdout.decode().replace("\r\n", "\n"), ran.stderr.decode(), os.path.exists(own)
    differs("a build folder is deleted", said)

    note = "You run in “Crucible”.\nBe kind."
    inside = dict(bare, CRUCIBLE_TOKEN=d.token(thread), CRUCIBLE_NOTE=note)
    said = {}
    for name, program in PROGRAMS.items():
        # As the other one found it.
        d.run(command="rename", thread=thread, title="Hello")
        d.asked("switch_tool_group", group="mcp-control", on=True)
        heard = []

        def tell(bridge, line, answers=1):
            all = []
            for it in bridge.tell(line, answers):
                it = json.loads(it)
                if isinstance(it.get("result"), dict):
                    it["result"].get("serverInfo", {}).pop("version", None)
                    for part in it["result"].get("content", []):
                        part["text"] = re.sub(r"Crucible \S+ runs since \d+|\d+(\.\d+)?", "N", part["text"])
                all.append(it)
            heard.append((line, all))

        bridge = Bridge(program, inside)
        for line in ('{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05"}}', '{"jsonrpc":"2.0","id":"a\\"b","method":"initialize"}',
                     '{"id":null,"method":"ping"}', '{"id":{"a":[1]},"method":"ping","params":7}', "{", "nonsense", '{"id":2,"method":"no/such"}', '{"id":3,"method":"tools/list"}',
                     '{"id":4,"method":"tools/call"}', '{"id":5,"method":"tools/call","params":{"name":"about_thread"}}', '{"id":6,"method":"tools/call","params":{"name":5,"arguments":null}}',
                     '{"id":6,"method":"tools/call","params":{"name":"rename_thread","arguments":7}}',
                     lines("about_thread"), lines("no_such_tool"), lines("machine_status"), lines("find_tools", query="nothing like it"), lines("rename_thread", title="Größe 漢字 \U0001f600 \"quoted\" \\ \n"),
                     lines("about_thread"), lines("rename_thread", title="x" * 300_000), "  " + lines("list_threads") + "\r"):
            tell(bridge, line)
        # Neither of these gets an answer, so the next one belongs to the last.
        tell(bridge, '\n   \n{"method":"notifications/initialized"}\n{"id":7,"result":{}}\n[]\n7\n{"id":8,"method":5}\n{"id":9,"method":"ping"}')
        tell(bridge, lines("find_tools", query="servers"), 2)
        tell(bridge, '{"id":10,"method":"tools/list"}')
        d.asked("switch_tool_group", group="mcp-control", on=False)
        tell(bridge, '{"id":11,"method":"tools/list"}')
        # Another daemon is there after a while, and knows the token no more.
        d.end()
        time.sleep(0.2)
        tell(bridge, '{"id":12,"method":"tools/list"}')
        tell(bridge, lines("about_thread"))
        d.begin()
        until = time.time() + 5
        while b'"error"' in (last := bridge.tell('{"id":13,"method":"tools/list"}')[0]) and b"lost" in last and time.time() < until:
            time.sleep(0.05)
        tell(bridge, '{"id":13,"method":"tools/list"}')
        bridge.process.stdin.write(b'{"id":14,"method":"ping"}')
        code, rest = bridge.end()
        heard.append(("the last line has no end", code, json.loads(rest)))
        said[name] = heard
        d.send(thread, "Hello")
        d.holders[name] = d.holders.pop(thread)
        inside["CRUCIBLE_TOKEN"] = d.token(thread)
    differs("how many answers", {name: len(it) for name, it in said.items()})
    for rust, blood in zip(said["Rust"], said["Blood"]):
        differs("the answer to %.80s" % rust[0], {"Rust": rust, "Blood": blood})

    # How long one takes, the fastest of many.
    for name, program in PROGRAMS.items():
        times = []
        for _ in range(30):
            begun = time.perf_counter()
            subprocess.run([program, "status"], capture_output=True, env=bare)
            times.append(time.perf_counter() - begun)
        print("%-5s crucible status: %.1f ms, usually %.1f ms" % (name, min(times) * 1000, sorted(times)[15] * 1000))
    said = {}
    for name, program in PROGRAMS.items():
        if name == "Blood":
            d.begin()
        said[name] = one(program, bare, "stop"), d.process.wait(20)
    differs("the daemon is stopped", said)
    print("%d things compared, %d differ" % (count, len(wrong)))
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
