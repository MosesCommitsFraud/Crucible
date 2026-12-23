"""Behaves like Pi in its RPC mode, as far as pi.py needs it. The message says what to do. No model is asked."""
import json
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from noting import ARGUMENTS, hear, note, say, started

FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "crates", "pi", "fixtures")
KEPT = os.path.join(os.path.dirname(os.environ["STAND_IN_NOTES"]), "sessions")
IS = os.environ.get("STAND_IN_IS", "")
started("CRUCIBLE_PI")
if ARGUMENTS == ["--version"]:
    if IS == "broken":
        sys.exit(1)
    print({"old": "0.84.2"}.get(IS, "v0.99.1"))
    sys.exit(0)


def given(name):
    return ARGUMENTS[ARGUMENTS.index(name) + 1] if name in ARGUMENTS else None


LOOKS = "--no-session" in ARGUMENTS
os.makedirs(KEPT, exist_ok=True)
FILE = None
if not LOOKS:
    with open(given("--extension"), encoding="utf-8") as file:
        text = file.read()
        note(extension=[len(text), text[-60:]])
    FILE = given("--session") or os.path.join(KEPT, "%d-%d.jsonl" % (time.time_ns(), os.getpid()))
    if given("--session") and "damaged" in open(FILE, encoding="utf-8").read():
        print("No session found matching '%s'" % FILE, file=sys.stderr, flush=True)
        sys.exit(1)
    open(FILE, "a").close()
elif IS == "silent":
    sys.exit(0)

MODELS = [{"provider": "p", "id": "one", "name": "One", "contextWindow": 1000, "input": ["text"]},
          {"provider": "p", "id": "a/b", "name": "B", "contextWindow": 2000, "input": ["text", "image"], "reasoning": True,
           "thinkingLevelMap": {"minimal": None, "max": "max"}}, {"provider": "q", "id": "x"}]
if IS == "signed out" or IS == "only with extensions" and "--no-extensions" in ARGUMENTS:
    MODELS = []
model = {"provider": "p", "id": "a/b", "contextWindow": 2000}
level = "medium"
busy = 0
made = 0


def new(prefix):
    global made
    made += 1
    return "%s-%d" % (prefix, made)


def answer(line, data=None, error=None):
    more = {"success": True, "data": data} if error is None else {"success": False, "error": error}
    say(type="response", id=line["id"], command=line["type"], **more)


def piece(what, at, **more):
    say(type="message_update", usage={"totalTokens": 0}, assistantMessageEvent={"type": what, "contentIndex": at, **more})


def write(at, text, kind="text"):
    piece(kind + "_start", at)
    for cut in range(0, len(text), 7):
        piece(kind + "_delta", at, delta=text[cut:cut + 7])
    piece(kind + "_end", at, content=text)


def message(**more):
    say(type="message_end", message={"role": "assistant", "content": [], "stopReason": "stop",
                                     "usage": {"input": 10, "output": 50, "cacheRead": 1000, "cacheWrite": 90, "totalTokens": 1150, "cost": {"total": 0.25}}, **more})


def words(text):
    say(type="message_start", message={"role": "assistant"})
    write(0, text)
    message()


def tool(name, args, content=None, error=False, more=None, **about):
    id = new("call")
    say(type="tool_execution_start", toolCallId=id, toolName=name, args=args, **about)
    content = [{"type": "text", "text": content}] if isinstance(content, str) else content
    say(type="tool_execution_end", toolCallId=id, toolName=name, result={"content": content, **(more or {})}, isError=error)


def through():
    say(type="agent_end", messages=[], willRetry=False)
    say(type="agent_settled")


def tools():
    say(type="message_start", message={"role": "assistant"})
    write(0, "Let me look at it.", "thinking")
    write(1, "I will change it \u00e4\u4e2d\U0001f600.")
    message()
    tool("read", {"path": os.path.join(os.getcwd(), "src", "a.txt")}, "one\ntwo\n")
    tool("grep", {"pattern": "x\"y", "path": "src"}, "nothing found", error=True)
    tool("find", {"pattern": "*.rs"}, [{"type": "image"}, {"type": "text", "text": "a"}, {"type": "text", "text": "b"}])
    tool("edit", {"path": "@src/a.txt", "edits": [{"oldText": "a", "newText": "b"}]}, "Edited", more={"details": {"patch": "--- a\n+++ a\n-a\n+b"}})
    tool("write", {"path": "new.txt", "content": "1\n2"}, "Written", more={"details": {"patch": " "}})
    tool("subagent", {"agent": "runner", "task": "Look"}, "looked")
    tool("mcp__docs__find", {"query": "blood"}, "found")
    tool("weird", {}, None)
    id = new("call")
    say(type="tool_execution_start", toolCallId=id, toolName="bash", args={"command": "\n  make all\nmake test"})
    tool("ls", {"path": "."}, "a", parentToolCallId=id)
    say(type="tool_execution_update", toolCallId=id, partialResult={"content": [{"type": "text", "text": "mak"}]})
    say(type="tool_execution_end", toolCallId=id, toolName="bash", result={"content": "\u00e4" * 40000}, isError=False)
    say(type="tool_execution_end", toolCallId="unknown", toolName="bash", result={}, isError=False)
    say(type="message_end", message={"role": "custom", "display": True, "content": [{"type": "text", "text": "From an extension"}]})
    say(type="message_end", message={"role": "custom", "display": False, "content": "Not to be seen"})
    say(type="extension_error", extensionPath="C:\\pi\\nice.ts", error="it broke")
    # The connection breaks, and it writes the same again.
    piece("text_start", 0)
    piece("text_delta", 0, delta="Do")
    piece("text_start", 0)
    piece("text_delta", 0, delta="Done.")
    piece("text_end", 0, content="Done!")
    message()


def dialog(**more):
    """Asks, and says what was answered."""
    say(type="extension_ui_request", id=new("ask"), **more)
    while (line := hear())["type"] != "extension_ui_response":
        if other(line):
            return False
    line.pop("id")
    words(json.dumps(line, sort_keys=True))
    return True


def may(tool, input, builtin=True):
    return dialog(method="confirm", title="Crucible", message=json.dumps({"crucible": {"call": "none", "tool": tool, "input": input, "builtin": builtin}}))


def prompt(line):
    """What a message brings about. The turn is still open if it returns True."""
    global busy, FILE
    text = line["message"]
    first = text.split("\n")[0]
    if first == "/name x":
        return answer(line, {"disposition": "handled"})
    if first == "/broken":
        return answer(line, error="no such command")
    answer(line, {"disposition": "started"})
    say(type="agent_start")
    busy = 1
    if first == "tools":
        tools()
    elif first == "ask":
        if not may("bash", {"command": "ls -la"}):
            return
    elif first == "ask inside":
        may("write", {"path": "src/new.txt", "content": "1"})
        may("edit", {"path": os.path.join(os.getcwd(), "a.txt")})
    elif first == "ask outside":
        if not may("write", {"path": "../a.txt"}):
            return
    elif first == "ask other":
        if not may("write", {"path": "a.txt"}, builtin=False):
            return
    elif first == "extension asks":
        if not dialog(method="confirm", title="Deploy", message="Really?"):
            return
    elif first == "question":
        if not dialog(method="select", title="Which colour?", options=["Red", "Blue"]):
            return
    elif first == "input":
        if not dialog(method="input", title="Name", placeholder="of the file"):
            return
    elif first == "too late":
        say(type="extension_ui_request", id="late", method="editor", title="Text", message="Write", timeout=200)
        time.sleep(0.5)
        words("Went on.")
    elif first == "notify":
        say(type="extension_ui_request", id="n", method="notify", message="Look here")
        say(type="extension_ui_request", id="s", method="setStatus", text="x")
        words("ok")
    elif first == "hang":
        tool("read", {"path": "a.txt"}, "one")
        say(type="tool_execution_start", toolCallId="hangs", toolName="bash", args={"command": "sleep"})
        words("Working.")
        return
    elif first == "steer":
        words("Waiting.")
        while (more := hear())["type"] != "prompt":
            other(more)
        answer(more, {"disposition": "queued"})
        words("Heard " + json.dumps({key: more.get(key) for key in ("message", "streamingBehavior")}, sort_keys=True))
    elif first == "refuse steer":
        words("Waiting.")
        while (more := hear())["type"] != "prompt":
            other(more)
        answer(more, error="not now")
        words("Went on.")
    elif first == "retry":
        message(stopReason="error", errorMessage="overloaded")
        say(type="auto_retry_start", attempt=1)
        words("Better now.")
        say(type="auto_retry_end", success=True)
    elif first == "fail":
        message(stopReason="error", errorMessage="overloaded")
        say(type="auto_retry_end", success=False, finalError="gave up")
    elif first == "fail oddly":
        message(stopReason="error")
    elif first == "compacts itself":
        words("Much.")
        say(type="compaction_start", reason="threshold")
        say(type="compaction_end", result={"summary": "s", "estimatedTokensAfter": 77})
        words("More.")
    elif first == "slow":
        busy = 2
        words("Slowly.")
        say(type="agent_settled")
        time.sleep(0.1)
        return
    elif first == "own":
        words("I will come back.")
        busy = 0
        through()
        for want in ("get_state", "get_entries"):
            while (more := hear())["type"] != want:
                other(more)
            other(more)
        time.sleep(0.3)
        say(type="agent_start")
        words("Here I am.")
    elif first == "moves":
        FILE = os.path.join(KEPT, "moved-%d.jsonl" % time.time_ns())
        open(FILE, "a").close()
        words("Elsewhere.")
    elif first == "crash":
        print("out of memory", file=sys.stderr, flush=True)
        sys.exit(3)
    elif first == "vanish":
        sys.exit(0)
    else:
        with open(FILE, "a", encoding="utf-8") as file:
            file.write(text + "\n")
        words("You said: " + text + " to " + model["id"] + " at " + str(level))
    busy = 0
    through()


def other(line):
    """Answers. True if the turn was stopped."""
    global model, level, busy
    kind = line["type"]
    if kind == "get_state":
        if busy == 2:
            # It says once more that it is not through.
            answer(line, {"model": model, "thinkingLevel": level, "sessionFile": FILE, "isStreaming": True})
            busy = 0
            return
        answer(line, {"model": model, "thinkingLevel": level, "sessionFile": FILE, "isStreaming": bool(busy), "isCompacting": False, "pendingMessageCount": 0})
    elif kind == "get_available_models":
        answer(line, {"models": MODELS})
    elif kind == "get_commands":
        answer(line, {"commands": [{"name": "skill:tidy", "description": "Tidies up", "source": "skill"}, {"name": "compact"}, {"name": "deploy", "description": "Deploys"}, {"x": 1}]})
    elif kind == "get_entries":
        answer(line, {"entries": [], "leafId": new("leaf")})
    elif kind == "set_model":
        if line["modelId"] == "none":
            return answer(line, error="no such model")
        model = {"provider": line["provider"], "id": line["modelId"], "contextWindow": 3000}
        answer(line, model)
    elif kind == "set_thinking_level":
        level = line["level"]
        answer(line)
    elif kind == "prompt":
        prompt(line)
    elif kind == "compact":
        if line.get("customInstructions") == "nothing":
            return answer(line, error="Nothing to compact (session too small)")
        say(type="compaction_start", reason="manual")
        if line.get("customInstructions") == "slowly":
            time.sleep(1.5)
        result = {"summary": "s", "estimatedTokensAfter": 99}
        say(type="compaction_end", result=result)
        answer(line, result)
    elif kind == "abort":
        busy = 0
        message(stopReason="aborted")
        through()
        answer(line)
        return True
    elif kind != "extension_ui_response":
        answer(line)


while True:
    other(hear())
