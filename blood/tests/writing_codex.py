"""Behaves like Codex for writing.py: a cheap model, limits that are not reached, and answers to single questions."""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if "exec" in sys.argv:
    exec(compile(open(os.path.join(HERE, "writing_side.py"), encoding="utf-8").read(), "writing_side.py", "exec"))
    answer = asked("codex", sys.argv[1:], sys.stdin.buffer.read().decode("utf-8"))
    with open(sys.argv[sys.argv.index("--output-last-message") + 1], "w", encoding="utf-8") as file:
        json.dump(answer, file)
elif sys.argv[-3:] == ["mcp", "list", "--json"]:
    print(json.dumps([{"name": "docs", "enabled": True}, {"name": "off", "enabled": False}]))
else:
    source = open(os.path.join(HERE, "codex_server.py"), encoding="utf-8").read()
    exec(compile(source.replace('"usedPercent": 100', '"usedPercent": 10').replace("gpt-small", "gpt-luna"), "codex_server.py", "exec"))
