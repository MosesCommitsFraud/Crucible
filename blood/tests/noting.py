"""What the stand-ins share: lines of JSON, and notes of what they were started with and told."""
import json
import os
import sys
import time

ARGUMENTS = sys.argv[1:]
NOTES = os.path.join(os.environ["STAND_IN_NOTES"], "%d-%d" % (time.time_ns(), os.getpid()))
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8", newline="\n")


def note(**what):
    with open(NOTES, "a", encoding="utf-8", newline="\n") as file:
        file.write(json.dumps(what, ensure_ascii=False) + "\n")


def started(*names):
    """Notes how it was started, with these variables of its environment."""
    folder = os.getcwd() if "run-" not in os.getcwd() or os.path.basename(os.getcwd()) == "work" else "elsewhere"
    note(arguments=ARGUMENTS, folder=os.path.basename(folder), variables={name: os.environ.get(name) for name in names})


def say(**line):
    print(json.dumps(line, ensure_ascii=False), flush=True)


def hear():
    line = sys.stdin.readline()
    if not line:
        sys.exit(0)
    line = json.loads(line)
    note(told=line)
    return line
