"""Stands in the place of what installs programs, and of the agents that would be installed: see `installs.py`.

    python installers.py <name of the tool> <its arguments>

Writes down what it was asked to do. A file `next.json` says what the next installation says and how it ends.
"""
import json
import os
import re
import sys

name, arguments = sys.argv[1], sys.argv[2:]
notes = os.environ["TOOLS"]
SEEN = ("BUN_INSTALL", "CODEX_HOME", "AGY_CLI_DISABLE_AUTO_UPDATE", "npm_config_user_agent", "MUSE_SYNC_UPDATE", "MUSE_NO_AUTO_UPDATE", "MUSE_UPDATE_INTERVAL_SECONDS", "HOME")
AGENTS = ("claude", "codex", "opencode", "agy", "fx", "grok", "kiro-cli", "muse", "pi")


def note():
    about = {"tool": name, "arguments": arguments, "folder": os.getcwd(), **{it: os.environ.get(it) for it in SEEN}}
    with open(os.path.join(notes, "%d-%s.json" % (os.getpid(), name)), "w", encoding="utf-8") as file:
        json.dump(about, file)


def work():
    """Does what the test wants, line by line."""
    note()
    path = os.path.join(notes, "next.txt")
    if not os.path.exists(path):
        print("installed")
        return 0
    with open(path, encoding="utf-8") as file:
        wanted = json.load(file)
    for where, text in wanted["says"]:
        stream = sys.stdout if where == "out" else sys.stderr
        stream.buffer.write(text.encode("utf-8"))
        stream.flush()
    while wanted.get("waits") and not os.path.exists(os.path.join(notes, "go")):
        import time
        time.sleep(0.02)
    return wanted["code"]


def fetch(url):
    note()
    if "claude-code-releases" in url:
        print("2.9.9" if url.endswith("latest") else "2.0.1")
    elif "releases.fx.sh" in url:
        print("v0.0.9\n")
    elif "codex/channels" in url:
        print(json.dumps({"tag_name": "rust-v9.1.0"}))
    elif "antigravity" in url:
        print(json.dumps({"version": "1.2.3-R7"}))
    elif "muse-code" in url:
        return 22
    elif url.endswith("%2Fcli/latest") or "opencode" in url:
        print(json.dumps({"version": "2.0.0-beta.4"}))
    elif "registry.npmjs.org" in url:
        print(json.dumps({"version": "5.0.0"}))
    else:
        print("nonsense")
    return 0


def outdated():
    note()
    package = arguments[-1]
    if "codex" in package:
        print(json.dumps({package: {"current": "0.1.0", "wanted": "3.0.0", "latest": "4.0.0"}}))
    elif "grok" in package:
        print(json.dumps({package: [{"latest": "1.2.4"}, {"latest": "9.9.9"}]}))
    elif "claude" in package:
        print(json.dumps({"error": {"code": "E404"}}))
    else:
        print("{}")
    return 1


def agent():
    if "--version" not in arguments and arguments[:1] not in (["update"], ["upgrade"]):
        return 1
    if "--version" in arguments and "MUSE_SYNC_UPDATE" not in os.environ:
        said = json.loads(os.environ["VERSIONS"]).get(name)
        if said is None:
            sys.stderr.write("Error: Missing optional dependency @openai/codex-win32-x64\n")
            return 1
        print(said)
        return 0
    return work()


if name in AGENTS:
    sys.exit(agent())
if name == "curl":
    sys.exit(fetch(arguments[-1]))
if arguments[:1] == ["outdated"]:
    sys.exit(outdated())
sys.exit(work())
