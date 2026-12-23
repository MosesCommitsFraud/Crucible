"""Behaves like Codex for writing.py: a cheap model, limits that are not reached, and answers to single questions."""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def load(name, *changes):
    source = open(os.path.join(HERE, name), encoding="utf-8").read()
    for before, after in changes:
        source = source.replace(before, after)
    exec(compile(source, name, "exec"), globals())


if "exec" in sys.argv:
    load("writing_side.py")
    try:
        answer = asked("codex", sys.argv[1:], sys.stdin.buffer.read().decode("utf-8"))
    except Refused as why:
        sys.exit(str(why))
    with open(sys.argv[sys.argv.index("--output-last-message") + 1], "w", encoding="utf-8") as file:
        file.write("Here it is: " + json.dumps(answer))
elif sys.argv[-3:] == ["mcp", "list", "--json"]:
    print(json.dumps([{"name": "docs", "enabled": True}, {"name": "a.b"}, {"name": "off", "enabled": False}]))
else:
    load("codex_server.py", ('"usedPercent": 100', '"usedPercent": 10'), ("gpt-small", "gpt-luna"))
