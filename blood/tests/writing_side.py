"""The part of the stand-ins of writing.py that answers single questions. Loaded by writing_claude.py and writing_codex.py.

What is asked about says how it is answered, as `{{"title": "Better", "wait_title": 1}}` in its text.
"""
import json
import os
import re
import time

NAMED = re.compile(r"(shape|answer|settings)-[0-9a-z-]+\.json")


class Refused(Exception):
    pass


def value_after(arguments, name):
    return arguments[arguments.index(name) + 1] if name in arguments else None


def asked(agent, arguments, told):
    """Notes what it was asked, and says the answer."""
    images = 0
    if value_after(arguments, "--input-format") == "stream-json":
        content = json.loads(told)["message"]["content"]
        images = sum(it["type"] == "image" for it in content)
        told = "".join(it.get("text", "") for it in content)
    shape = value_after(arguments, "--json-schema")
    if agent == "codex":
        with open(value_after(arguments, "--output-schema"), encoding="utf-8") as file:
            shape = file.read()
    settings = value_after(arguments, "--settings")
    if settings and os.path.exists(settings):
        with open(settings, encoding="utf-8") as file:
            settings = json.load(file)
    # Which of these it is told is seen from what they hold.
    schema = value_after(arguments, "--json-schema")
    arguments = ["the shape" if it == schema else NAMED.sub(r"\1", it) for it in arguments]
    note = {"agent": agent, "arguments": arguments, "told": told, "images": images, "shape": json.loads(shape), "settings": settings, "in": os.getcwd(),
            # Of the others, only the daemon in Blood keeps it.
            "inside": agent == "claude" and os.environ.get("CLAUDECODE", "") + os.environ.get("CLAUDE_CODE_ENTRYPOINT", "")}
    folder = os.environ["STAND_IN_ASKED"]
    before = [it for it in os.listdir(folder) if it.endswith(".json")]
    path = os.path.join(folder, "%d-%d" % (time.time_ns(), os.getpid()))
    with open(path + ".new", "w", encoding="utf-8") as file:
        file.write(json.dumps(note) + "\n")
    os.rename(path + ".new", path + ".json")
    found = re.search(r"\{\{(.*?)\}\}", told)
    says = json.loads("{" + found[1] + "}") if found else {}
    keys = json.loads(shape)["required"]
    time.sleep(says.get("wait_" + keys[0], 0))
    if says.get("fail") or says.get("once") and not before:
        raise Refused(says.get("fail") or says["once"])
    return {key: says[key] for key in keys if key in says}
