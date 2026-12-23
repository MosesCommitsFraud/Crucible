"""Behaves like Claude Code for writing.py: a cheap model, limits that are not reached, and answers to single questions."""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if "--json-schema" in sys.argv:
    exec(compile(open(os.path.join(HERE, "writing_side.py"), encoding="utf-8").read(), "writing_side.py", "exec"))
    answer = asked("claude", sys.argv[1:], sys.stdin.buffer.read().decode("utf-8"))
    print(json.dumps({"type": "result", "is_error": False, "structured_output": answer}))
else:
    source = open(os.path.join(HERE, "claude.py"), encoding="utf-8").read()
    source = source.replace('"utilization": 100.0', '"utilization": 10.0').replace('"value": "claude-opus-4-6"', '"value": "claude-haiku-5-5"')
    exec(compile(source, "claude.py", "exec"))
