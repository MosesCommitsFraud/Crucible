"""Runs the comparisons of the daemon in Rust and the one in Blood side by side, and says how each ended.

    python all.py <folder with the programs in Rust> <folder with the programs in Blood> <folder of its own> [name…]

Windows only, needs Git, Pillow and `rustc`, takes about a quarter of an hour, and ends with 1 if something differs. Both
folders hold crucibled.exe and crucible.exe. The folder of its own must be empty or not there. The names are those of the
scripts, or `acp-<agent>`, and `2/4` stands for the second quarter of all. One that fails gets a second try with the computer
for itself, since some depend on how busy it is, and is named then.
"""
import difflib
import os
import shutil
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
RUST, BLOOD, ROOT = map(os.path.abspath, sys.argv[1:4])
AT_ONCE = 3
LONGEST = 600

# Which programs each folder of stand-ins has. Whatever else lies there would be found too, and change what is said.
STANDS = {
    "claude": ["claude"],
    "codex": ["codex"],
    "opencode": ["opencode"],
    "muse": ["muse"],
    "pi": ["pi"],
    "azure": ["claude", "curl"],
    "local": ["claude", "codex", "llama-server", "ollama", "opencode"],
    "most": ["claude", "codex", "gh", "op", "ssh"],
}
OWN_STAND = {"agent": "claude", "codex": "codex", "opencode": "opencode", "muse": "muse", "pi": "pi", "azure": "azure", "local": "local"}
AGENTS = ["antigravity", "fx", "grok", "kiro", "mine"]
NAMES = ["boundary", "state", "commands", "agent", "parts", "codex", "opencode", "muse", "pi", "follows", *("acp-" + it for it in AGENTS),
         "choices", "words", "guides", "local", "accounts", "starting", "quotas", "installs", "running", "files", "trees", "turns", "branches",
         "moving", "stirs", "terminals", "declared", "forge", "gitlab", "azure", "forging", "watch", "usage", "documents", "bygone",
         "storage", "attach", "tools", "mcp", "together", "browser", "machines", "machine_tools", "machine_updates", "broken"]


def stand(name):
    return os.path.join(ROOT, "stand", name)


def call(name, folder):
    rust, blood = (os.path.join(it, "crucibled.exe") for it in (RUST, BLOOD))
    if name == "boundary":
        return ["boundary.py", blood, folder]
    if name in ("state", "files", "stirs"):
        return [name + ".py", rust, blood, folder]
    if name == "commands":
        return ["commands.py", os.path.join(RUST, "crucible.exe"), os.path.join(BLOOD, "crucible.exe"), blood, stand("most"), folder]
    if name.startswith("acp-"):
        return ["acp.py", rust, blood, stand("most"), folder, name.removeprefix("acp-")]
    return [name + ".py", rust, blood, stand(OWN_STAND.get(name, "most")), folder]


def differences(folder):
    """Many of them write down all that each daemon said."""
    folder = next((at for at, _, files in os.walk(folder) if "rust.txt" in files and "blood.txt" in files), None)
    if not folder:
        return []
    told = []
    for it in ("rust.txt", "blood.txt"):
        with open(os.path.join(folder, it), encoding="utf-8", errors="replace") as file:
            told.append(file.read().splitlines())
    return list(difflib.unified_diff(*told, "rust", "blood", lineterm="", n=2))[:40]


def attempt(name, number):
    began = time.perf_counter()
    script, *more = call(name, os.path.join(ROOT, "%s-%d" % (name, number)))
    said = os.path.join(ROOT, "said", "%s-%d.txt" % (name, number))
    with open(said, "wb") as file:
        running = subprocess.Popen([sys.executable, os.path.join(HERE, script), *more], stdout=file, stderr=subprocess.STDOUT)
        try:
            code = running.wait(LONGEST)
        except subprocess.TimeoutExpired:
            # Its daemons would stay behind.
            subprocess.run(["taskkill", "/T", "/F", "/PID", str(running.pid)], capture_output=True)
            code = "none after %d s" % LONGEST
    with open(said, encoding="utf-8", errors="replace") as file:
        lines = file.read().splitlines()
    if code != 0:
        lines += differences(os.path.join(ROOT, "%s-%d" % (name, number)))
    return code, time.perf_counter() - began, lines


def first(name):
    code, took, lines = attempt(name, 1)
    if code == 0:
        print("ok     %-16s %4d s  %s" % (name, took, lines[-1][:200] if lines else ""), flush=True)
    return code, lines


def second(name, before, said):
    code, took, lines = attempt(name, 2)
    if code == 0:
        print("SECOND %-16s %4d s  ended with %s the first time:" % (name, took, before))
        lines = said
    else:
        print("WRONG  %-16s %4d s  exit %s" % (name, took, code))
    print("\n".join("    " + it[:600] for it in lines[-45:]), flush=True)
    return code == 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    names = sys.argv[4:] or NAMES
    if len(names) == 1 and "/" in names[0]:
        part, parts = map(int, names[0].split("/"))
        names = NAMES[part - 1::parts]
    unknown = [it for it in names if it not in NAMES]
    if unknown:
        sys.exit("not known: " + ", ".join(unknown))
    os.makedirs(os.path.join(ROOT, "said"))
    program = os.path.join(ROOT, "stand_in.exe")
    subprocess.run(["rustc", "-O", os.path.join(HERE, "stand_in.rs"), "-o", program], check=True)
    for folder, programs in STANDS.items():
        os.makedirs(stand(folder))
        for it in programs:
            shutil.copy(program, os.path.join(stand(folder), it + ".exe"))
    os.environ["PYTHONUTF8"] = "1"
    with ThreadPoolExecutor(AT_ONCE) as pool:
        failed = [(name, *it) for name, it in zip(names, pool.map(first, names)) if it[0] != 0]
    wrong = [name for name, code, lines in failed if not second(name, code, lines)]
    late = [name for name, *_ in failed if name not in wrong]
    if late:
        print("Needed a second try: " + ", ".join(late))
    if wrong:
        print("Differ: " + ", ".join(wrong))
    print("%d of %d are fine" % (len(names) - len(wrong), len(names)))
    sys.exit(bool(wrong))
