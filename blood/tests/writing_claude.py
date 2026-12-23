"""Behaves like Claude Code for writing.py: a cheap model, limits that are not reached, and answers to single questions."""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def load(name, *changes):
    source = open(os.path.join(HERE, name), encoding="utf-8").read()
    for before, after in changes:
        source = source.replace(before, after)
    exec(compile(source, name, "exec"), globals())


if "--json-schema" in sys.argv:
    load("writing_side.py")
    try:
        answer = {"is_error": False, "structured_output": asked("claude", sys.argv[1:], sys.stdin.buffer.read().decode("utf-8"))}
    except Refused as why:
        answer = {"is_error": True, "result": str(why)}
    print(json.dumps({"type": "result", **answer}))
    sys.exit(answer["is_error"])
load("claude.py", ('"utilization": 100.0', '"utilization": 10.0'), ('"value": "claude-opus-4-6"', '"value": "claude-haiku-5-5"'))
