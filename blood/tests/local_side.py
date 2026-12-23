"""Behaves like Ollama and llama-server for local.py. No model is loaded and nothing listens."""
import json
import os
import sys
import time

KEPT = os.environ["STAND_IN_LOCAL"]
MODEL = "NAME               ID              SIZE      MODIFIED\nllama3.2:latest    a80c4f17acd5    2.0 GB    3 weeks ago\nqwen2.5-coder:7b   2b0496514337    4.7 GB    2 days ago\n"


def note(what):
    with open(os.path.join(KEPT, "ran.txt"), "a", encoding="utf-8") as file:
        file.write(json.dumps(what) + "\n")


def llama():
    if sys.argv[1:] == ["--version"]:
        print("load_backend: loaded\nversion: 6123 (abc)\nbuilt with nothing", file=sys.stderr if open(os.path.join(KEPT, "is.txt")).read() == "fine" else sys.stdout)
        return
    note(sys.argv[1:])
    print("\n".join("line %d" % it for it in range(60)), flush=True)
    time.sleep(0.1)
    print("main: server is listening", file=sys.stderr, flush=True)
    name = os.path.basename(sys.argv[2])
    if name == "ends.gguf":
        print("no memory left", file=sys.stderr, flush=True)
        sys.exit(3)
    # The daemon in Rust only ends the program that started this one, and then waits for this one too.
    end = time.time() + 160
    while time.time() < end and not os.path.exists(os.path.join(KEPT, "over")):
        time.sleep(0.05)


def ollama():
    is_ = open(os.path.join(KEPT, "is.txt")).read()
    if sys.argv[1] == "--version":
        print("ollama version is 0.12.3" if is_ != "away" else "Warning: could not connect to a running Ollama instance\nWarning: client version is 0.12.3")
        return
    if is_ == "away":
        sys.exit("Error: ollama server not responding")
    if sys.argv[1] == "list":
        print(MODEL)
    elif sys.argv[1] == "ps":
        print("NAME               ID              SIZE      PROCESSOR    CONTEXT    UNTIL")
        if is_ != "empty":
            print("qwen2.5-coder:7b   2b0496514337    6.0 GB    100% GPU     4096       4 minutes from now")
    else:
        note(sys.argv[1:])
        if is_ == "stuck" or sys.argv[2] == "gone":
            sys.exit("Error: model '%s' not found" % sys.argv[2])


llama() if os.environ["STAND_IN_IS"] == "llama" else ollama()
