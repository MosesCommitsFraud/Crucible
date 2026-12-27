"""Behaves like OpenCode, as far as opencode.py needs it: version 2 with its server, version 1 only when asked what it is.

The message says what to do. It listens on 127.0.0.1 only, and no model is asked.
"""
import base64
import json
import os
import queue
import re
import socket
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from noting import ARGUMENTS, note, started

SCRIPTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "crates", "opencode", "src", "talk", "scripts.json")
KEPT = os.path.join(os.path.dirname(os.environ["STAND_IN_NOTES"]), "sessions")
IS = os.environ.get("STAND_IN_IS", "")
started("OPENCODE_CONFIG_CONTENT", "OPENCODE_PERMISSION", "OPENCODE_SERVER_PASSWORD")
if ARGUMENTS == ["--version"]:
    if IS == "broken":
        sys.exit(1)
    print("1.18.3" if IS.startswith("old") else "opencode v2.9.8")
    sys.exit(0)
if ARGUMENTS == ["models"]:
    print("Looking for models / one moment\nsome/model\nother/a/b" if IS == "old" else "")
    sys.exit(0)
assert ARGUMENTS[0] == "serve", ARGUMENTS
if IS == "dead":
    print("no such option", file=sys.stderr, flush=True)
    sys.exit(3)
PASSWORD = os.environ["OPENCODE_PASSWORD"]
assert len(PASSWORD) == 64

lock = threading.RLock()
listeners = []
waiting = {}  # what is asked, until it is answered
steered = queue.Queue()
stopped = threading.Event()
tries = 0
session = None
at_work = False
refused = False


def file_of(id):
    return os.path.join(KEPT, id + ".json")


def keep():
    os.makedirs(KEPT, exist_ok=True)
    with open(file_of(session["id"]), "w", encoding="utf-8") as file:
        json.dump(session, file)


def chunk(stream, data):
    stream.sendall(b"%x\r\n%s\r\n" % (len(data), data))


def tell(kind, **data):
    if session:
        data.setdefault("sessionID", session["id"])
    event = ("event: message\ndata: %s\n\n" % json.dumps({"id": "evt", "type": kind, "data": data}, ensure_ascii=False)).encode()
    with lock:
        for it in listeners:
            # A piece may end anywhere.
            half = len(event) // 2
            chunk(it, event[:half])
            chunk(it, event[half:])


def message_id():
    session["made"] += 1
    keep()
    return "msg_%s_%d" % (session["id"], session["made"])


def step(**more):
    model = session.get("model") or {"providerID": "p", "id": "one"}
    tell("session.step.started", assistantMessageID=message_id(), model=model, **more)


def step_ends(**more):
    tokens = {"input": 10, "output": 50, "reasoning": 5, "cache": {"read": 1000, "write": 90}}
    tell("session.step.ended", cost=0.25, tokens=tokens, **more)


def write(kind, text, at, **more):
    part = {"assistantMessageID": "m%d" % session["made"], "ordinal": at, **more}
    for cut in range(0, len(text), 7):
        tell("session.%s.delta" % kind, delta=text[cut:cut + 7], **part)
    tell("session.%s.ended" % kind, text=text, **part)


def words(text):
    step()
    write("text", text, 0)
    step_ends()


made = 0


def begins(name, input, **more):
    global made
    made += 1
    id = "call_%d" % made
    tell("session.tool.input.started", id=id, name=name, **more)
    tell("session.tool.input.delta", id=id, delta="{", **more)
    tell("session.tool.called", id=id, input=input, **more)
    return id


def ends(id, text="", error=None, metadata=None, **more):
    about = {"metadata": metadata} if metadata is not None else {}
    if error:
        tell("session.tool.failed", id=id, error=error, **about, **more)
    else:
        content = [{"type": "text", "text": text}] if isinstance(text, str) else text
        tell("session.tool.success", id=id, content=content, **about, **more)


def tool(name, input, text="", **more):
    ends(begins(name, input), text, **more)


def inside(name):
    return os.path.join(os.getcwd(), *name.split("/"))


def change(name, status, patch):
    return {"file": inside(name), "status": status, "patch": "Index: %s\n====\n--- a\n+++ b\n%s" % (name, patch)}


def tools():
    step()
    write("reasoning", "Let me look at it.", 0)
    write("text", "I will change it \u00e4\u4e2d\U0001f600.", 1)
    tool("read", {"path": inside("src/a.txt")}, "one\ntwo\n")
    tool("grep", {"pattern": "x\"y", "path": "src"}, error={"type": "tool", "message": "nothing found"})
    tool("glob", {"pattern": "*.rs"}, [{"type": "image"}, {"type": "text", "text": "a"}, {"type": "text", "text": "b"}])
    tool("edit", {"path": inside("src/a.txt"), "oldString": "a", "newString": "b"}, "Edited", metadata={"files": [change("src/a.txt", "modified", "@@ -1 +1 @@\n-a\n+b\n\n")]})
    tool("write", {"path": "new.txt", "content": "1\n2"}, "Written", metadata={"files": [change("new.txt", "added", "@@ -0,0 +1,2 @@\n+1\n+2\n")]})
    tool("patch", {"patchText": "many"}, "Done", metadata={"files": [change("old.txt", "deleted", "@@ -1 +0,0 @@\n-1\n"), change("b.txt", "modified", "@@ -1 +1 @@\n-1\n+2")]})
    tool("write", {"path": "empty.txt", "content": ""}, "Written", metadata={"files": [change("empty.txt", "added", "")]})
    tool("webfetch", {"url": "https://example.com"}, "a page")
    tool("websearch", {"query": "blood"}, "found")
    tool("skill", {"name": "pdf"}, "read")
    tool("docs_find", {"query": "blood"}, "found")
    tool("weird", {}, [])
    tool("weird", {"a": [1.5, None, True]}, error={"type": "aborted", "message": "Stopped"})
    id = begins("shell", {"command": "\n  make all\nmake test", "description": "Builds"})
    tell("session.tool.progress", id=id, metadata={"output": "mak"})
    ends(id, "\u00e4" * 40000, metadata={"shellID": "sh_0", "exit": 0})
    ends("unknown", "x")
    for status in ("in_progress", "completed"):
        todos = [{"content": "One", "status": "completed"}, {"content": "Two", "status": status}, {"content": "Three", "status": "cancelled"}, {"content": "Four", "status": "pending"}]
        tool("todowrite", {"todos": todos}, "ok", metadata={"todos": todos})
    step_ends()
    tell("session.usage.recorded", cost=0.5, tokens={"input": 1, "output": 2})
    step()
    # The whole text counts, whatever came before.
    tell("session.text.delta", assistantMessageID="x", ordinal=0, delta="Do")
    tell("session.text.ended", assistantMessageID="x", ordinal=0, text="Done!")
    tell("session.text.ended", assistantMessageID="x", ordinal=1, text="")
    step_ends()


helper = None
helpers = 0


def helps():
    """A subagent that goes on in the background, with a command that still runs when the turn is over."""
    global helper, helpers
    helpers += 1
    step()
    id = begins("subagent", {"description": "Look around", "agent": "explore", "prompt": "Look", "background": True})
    helper = {"sessionID": "%s_%d_late" % (session["id"], helpers)}
    ends(id, "It works", metadata={**helper, "status": "running"})
    tell("session.execution.started", **helper)
    helper["runs"] = begins("shell", {"command": "make 1"}, sessionID=helper["sessionID"])
    words("It looks around.")


def goes_wrong(why):
    ends(helper["runs"], error={"type": "tool", "message": why}, sessionID=helper["sessionID"])


def helps_on():
    """The next turn, while the subagent goes on. Its last command never tells how it ended."""
    of_it = {"sessionID": helper["sessionID"]}
    words("Meanwhile.")
    goes_wrong("It is broken")
    helper["runs"] = begins("shell", {"command": "make 2"}, **of_it)
    write("text", "I go on.", 0, **of_it)
    words("That was mine.")

    def later():
        time.sleep(0.4)
        goes_wrong("It is broken too")
        begins("shell", {"command": "make 3"}, **of_it)
        tell("session.execution.succeeded", **of_it)
    threading.Thread(target=later, daemon=True).start()


def subagent(stays):
    step()
    # Its first call can come before anyone knows whose it is.
    id = begins("subagent", {"description": "Look around", "agent": "explore", "prompt": "Look"})
    other = {"sessionID": session["id"] + "_%s" % ("late" if stays else "sub")}
    first = begins("read", {"path": "a.txt"}, **other)
    tell("session.tool.progress", id=id, metadata={"sessionID": other["sessionID"]})
    ends(first, "one", **other)
    write("text", "I found it.", 0, **other)
    step_ends(**other)
    if stays:
        ends(id, "It works", metadata={"sessionID": other["sessionID"], "status": "running"})
        words("It goes on.")
        return other
    tell("session.execution.succeeded", **other)
    ends(id, "It found it", metadata={"sessionID": other["sessionID"], "status": "completed"})
    words("It is back.")


def ask(name, event, **data):
    """Asks, and returns what was answered: the end of the path and what came with it. Nothing if it was stopped."""
    waiting[name] = queue.Queue()
    tell(event, **data)
    while not stopped.is_set():
        try:
            return waiting[name].get(timeout=0.05)
        except queue.Empty:
            pass
    waiting.pop(name, None)


def may(id, action, call=None, *resources):
    more = {"source": {"type": "tool", "id": call}} if call else {}
    said = ask(id, "permission.asked", id=id, action=action, resources=list(resources), **more)
    if said:
        tell("permission.replied", requestID=id, reply=said[1].get("decision"))
    return said


def script(name):
    """Tells what OpenCode really said of a script, see the tests in Rust. The turn is still open if it returns True."""
    with open(SCRIPTS, encoding="utf-8") as file:
        run = json.dumps(json.load(file)[name])
    short = name.replace(" ", "")
    own = lambda found: session["id"] if found[0] == "ses_1" else "%s_%s_%s" % (found[1], short, found[2])
    run = json.loads(re.sub(r"\b(ses|msg|call|cm|per|sh)_(\d+)\b", own, run))
    *run, last = run[next(at for at, it in enumerate(run) if it["type"] == "session.inbox.delivered") + 1:]
    for it in run:
        kind, data = it["type"], it["data"]
        if kind == "permission.asked":
            waiting[data["id"]] = queue.Queue()
        tell(kind, **data)
        if kind == "permission.asked":
            waiting[data["id"]].get()
        elif kind == "shell.exited":
            # What it said is asked for now.
            time.sleep(0.2)
        elif kind == "session.execution.succeeded" and data["sessionID"] == session["id"]:
            time.sleep(0.4)
    if last["type"] == "session.execution.succeeded":
        return True
    tell(last["type"], **last["data"])


def form(id, title, *fields):
    said = ask(id, "form.created", form={"id": id, "sessionID": session["id"], "title": title, "fields": list(fields)})
    if said:
        tell("form.cancelled" if said[0] != "reply" else "form.replied", id=id)
    return said


def shown(said):
    words(json.dumps(said, sort_keys=True, ensure_ascii=False))


def turn(text):
    """What a message brings about. The turn is still open if it returns True."""
    if text == "tools":
        tools()
    elif text == "script on":
        step()
        id = begins("execute", {"code": "\n// Counts for long\nreturn 1"})
        ends(id, "It goes on", metadata={"jobID": "cm_on"})
        words("It counts.")
    elif text == "script with much":
        step()
        id = begins("execute", {"code": "for (const it of all) await tools.read({ path: it })"})
        calls = [{"tool": "read", "status": "completed", "input": {"path": "%d.txt" % it}} for it in range(60)]
        calls += [{"tool": "edit", "status": "completed", "input": {"path": "./src/a.txt"}}, {"tool": "patch", "status": "completed", "input": {"patchText": "*** Update File: b.txt"}},
                  {"tool": "question", "status": "completed"}, {"tool": "fetch", "status": "error", "input": {"url": "https://example.com"}}]
        files = [change(it, "modified", "@@ -1 +1 @@\n-a\n+b\n") for it in ("src/a.txt", "b.txt", "c.txt")]
        ends(id, "all", metadata={"toolCalls": calls, "files": files})
        words("Read.")
    elif text.startswith("script "):
        return script(text[len("script "):])
    elif text == "ask":
        step()
        id = begins("shell", {"command": "rm -r x"})
        said = may("per_1", "shell", id, "rm *")
        if not said:
            return
        if said[1]["decision"] == "once":
            ends(id, "gone", metadata={"exit": 0})
        else:
            ends(id, error={"type": "tool", "message": "Unable to execute"})
        shown(said)
    elif text == "ask twice":
        step()
        id = begins("read", {"path": "/etc/hosts"})
        first = may("per_1", "external_directory", id, "/etc/*", "/more/*")
        second = first and may("per_2", "read", id, "/etc/hosts")
        if not second:
            return
        ends(id, "local")
        shown([first, second])
    elif text == "ask oddly":
        said = may("per_1", "docs_find")
        if not said:
            return
        shown(said)
    elif text == "question":
        said = form("frm_1", "Question", {"key": "k", "type": "string", "title": "Colour", "description": "Which one?",
                                          "options": [{"value": "r", "label": "Red", "description": "Like a rose"}, {"value": "b", "label": "Blue"}]})
        if not said:
            return
        shown(said)
    elif text == "form":
        said = form("frm_2", "Release", {"key": "what", "type": "multiselect", "options": [{"value": "x", "label": "X"}, {"value": "y"}]}, {"key": "sure", "type": "boolean", "title": "Sure?"},
                    {"key": "often", "type": "integer"}, {"key": "half", "type": "number"}, {"key": "secret", "type": "string", "hidden": True}, {"key": "page", "type": "external", "url": "https://example.com"})
        if not said:
            return
        shown(said)
    elif text == "odd form":
        shown(form("frm_3", "Odd", {"key": "k", "type": "something new"}))
    elif text == "picky form":
        shown(form("frm_4", "Picky", {"key": "k", "type": "string"}))
    elif text == "too late":
        tell("permission.asked", id="per_9", action="edit", resources=["a.txt"])
        time.sleep(0.4)
        tell("permission.replied", requestID="per_9", reply="once")
        words("Went on.")
    elif text == "subagent":
        subagent(False)
    elif text in ("background", "background agent"):
        other = None
        if text == "background":
            step()
            tool("shell", {"command": "serve"}, "started", metadata={"shellID": "sh_1"})
            words("It runs.")
        else:
            other = subagent(True)

        def later():
            time.sleep(0.4)
            tell("session.execution.succeeded", **other) if other else tell("shell.exited", id="sh_1")
            tell("session.execution.started")
            words("It ended.")
            tell("session.execution.succeeded")
        threading.Thread(target=later, daemon=True).start()
    elif text == "helps":
        helps()
    elif text == "helps on":
        helps_on()
    elif text in ("serve on", "agent on"):
        if text == "serve on":
            step()
            tool("shell", {"command": "serve"}, "started", metadata={"shellID": "sh_2"})
            words("It runs.")
        else:
            subagent(True)
    elif text == "hang":
        tool("read", {"path": "a.txt"}, "one")
        begins("shell", {"command": "sleep"})
        words("Working.")
        stopped.wait()
        return
    elif text == "steer":
        words("Waiting.")
        while not stopped.is_set():
            try:
                shown(steered.get(timeout=0.05))
                return True
            except queue.Empty:
                pass
        return
    elif text == "retry":
        for attempt in (1, 2):
            tell("session.retry.scheduled", attempt=attempt, error={"message": "overloaded"})
        words("Better now.")
    elif text == "fail":
        step()
        tell("session.step.failed", tokens={"input": 3}, error={"message": "overloaded"})
        tell("session.execution.failed", error={"type": "api", "message": "overloaded"})
        return
    elif text == "fail oddly":
        tell("session.execution.failed")
        return
    elif text == "compacts itself":
        words("Much.")
        tell("session.compaction.started", reason="auto")
        tell("session.compaction.ended", text="s")
        words("More.")
    elif text == "changes":
        for it in ("mcp.status", "command", "skill"):
            tell(it + (".changed" if it.startswith("mcp") else ".updated"), sessionID=None)
        time.sleep(0.3)
        words("Changed.")
    elif text == "moves":
        session["directory"] = os.path.dirname(os.getcwd())
        words("Elsewhere.")
    elif text == "locks":
        session["locked"] = True
        words("Locked.")
    elif text == "crash":
        print("out of memory", file=sys.stderr, flush=True)
        os._exit(3)
    elif text == "vanish":
        os._exit(0)
    elif text == "hang up":
        with lock:
            for it in listeners:
                it.shutdown(socket.SHUT_RDWR)
            listeners.clear()
        time.sleep(30)
    else:
        words("You said: " + text)
    return True


def works(text, message, command=False):
    global at_work
    at_work = True
    stopped.clear()
    tell("session.execution.started")
    if not command:
        tell("session.inbox.delivered", inboxID=message)
    if turn(text):
        tell("session.execution.succeeded")
    elif stopped.is_set():
        tell("session.execution.interrupted", reason="user")
    keep()
    at_work = False


def make(body):
    global session
    os.makedirs(KEPT, exist_ok=True)
    session = {"id": "ses_%d" % (len(os.listdir(KEPT)) + 1), "directory": body["location"]["directory"], "model": body.get("model"), "made": 0}
    keep()


def about():
    return {"data": {"id": session["id"], "location": {"directory": session["directory"]}}}


MODELS = [{"providerID": "p", "id": "one", "name": "One", "enabled": True, "status": "active", "capabilities": {"input": ["text"]}, "limit": {"context": 2000}},
          {"providerID": "p", "id": "a/b", "variants": [{"id": "low"}, {"id": "high"}], "capabilities": {"input": ["text", "image"]}, "limit": {"context": 0}},
          {"providerID": "p", "id": "old", "status": "deprecated"}, {"providerID": "p", "id": "off", "enabled": False}, {"id": "odd"}]


def reply(method, path, body):
    """The status and the answer."""
    global tries, session
    if path == "/api/model":
        tries += 1
        if IS == "refusing":
            return 500, {"message": "the models are out"}
        if IS == "refusing oddly":
            return 500, []
        return 200, {"data": [] if IS == "without models" or IS == "slow" and tries < 3 else MODELS}
    if path == "/api/model/default":
        return 200, {"data": {"providerID": "p", "id": "a/b"}}
    if path == "/api/command":
        return 200, {"data": [{"name": "review", "description": "Looks at changes"}, {"name": "quiet"}]}
    if path == "/api/skill":
        return 200, {"data": [{"id": "pdf", "name": "PDF files", "description": "Reads"}, {"id": "review", "name": "Review"}]}
    if path == "/api/mcp":
        return 200, {"data": [{"name": "docs", "status": {"status": "connected"}}, {"name": "later", "status": {"status": "pending"}}, {"name": "new", "status": {"status": "strange"}}]}
    if path.startswith("/api/experimental/job/"):
        info = {"kind": "codemode", "id": path.split("/")[-2], "status": "cancelled"}
        threading.Timer(0.05, tell, ("experimental.job.updated",), {"info": info}).start()
        return 204, None
    if path.startswith("/api/experimental/"):
        return 204, None
    if path.startswith("/api/shell/") and path.endswith("/output"):
        return 200, {"data": {"output": path.split("/")[-2] + " spoke\r\n", "truncated": False}}
    if path.startswith("/api/shell/"):
        threading.Timer(0.05, tell, ("shell.deleted",), {"id": path.split("/")[-1]}).start()
        return 204, None
    if (method, path) == ("POST", "/api/session"):
        make(body)
        return 200, about()
    parts = path.split("/")[3:]
    if not session or not session["id"] == parts[0] and not parts[0].startswith("ses_subagents"):
        if parts[0].endswith("_late"):
            if parts[1] != "interrupt":
                return 200, {"data": {}}
            threading.Timer(0.05, tell, ("session.execution.interrupted",), {"sessionID": parts[0]}).start()
            return 200, {"interrupted": True}
        if not os.path.exists(file_of(parts[0])):
            return 404, {"message": "Session not found: " + parts[0]}
        with open(file_of(parts[0]), encoding="utf-8") as file:
            session = json.load(file)
    if method == "GET":
        return 200, about()
    if method == "DELETE" and len(parts) == 1:
        os.remove(file_of(parts[0]))
        return 204, None
    if method == "PATCH":
        return (403, {"message": "it is locked"}) if session.get("locked") else (204, None)
    what = parts[1]
    if what == "move":
        session["directory"] = body["directory"]
    elif what == "model":
        if body["model"]["id"] == "none":
            return 400, {"message": "no such model"}
        session["model"] = body["model"]
    elif what == "prompt" and body.get("delivery") == "steer":
        steered.put(body)
    elif what == "prompt":
        if body["text"] == "refuse":
            return 500, {"message": "the disk is full"}
        if body["text"] == "never begins":
            return 200, {"data": {}}
        if "skills" in body:
            body["text"] += " with " + json.dumps(body["skills"])
        threading.Thread(target=works, args=(body["text"], body.get("id")), daemon=True).start()
    elif what == "compact":
        def compacts():
            tell("session.execution.started")
            tell("session.compaction.started", reason="manual")
            tell("session.compaction.ended", text="s")
            tell("session.execution.succeeded")
        threading.Thread(target=compacts, daemon=True).start()
    elif what == "command":
        if body["name"] == "review":
            works("reviews " + body["text"], None, True)
            time.sleep(0.05)
    elif what == "interrupt":
        was = at_work
        stopped.set()
        return 200, {"interrupted": was}
    elif what in ("permission", "form"):
        it = waiting.get(parts[2])
        if body and body.get("answer", {}).get("k") == "wrong":
            return 400, {"message": "too short"}
        if it:
            it.put((parts[3] if len(parts) > 3 else "withdrawn", body or {}))
    elif what not in ("environment", "synthetic", "inbox"):
        raise ValueError(path)
    return 200, {"data": {}}


def serve(stream):
    global refused
    reader = stream.makefile("rb")
    method, path, _ = reader.readline().decode().split()
    headers = {}
    while line := reader.readline().decode().strip():
        name, value = line.split(":", 1)
        headers[name.lower()] = value.strip()
    body = reader.read(int(headers.get("content-length", 0)))
    body = json.loads(body) if body else None
    login = headers.get("authorization") == "Basic " + base64.b64encode(("opencode:" + PASSWORD).encode()).decode()
    if not login:
        stream.sendall(b"HTTP/1.1 401 No\r\nContent-Length: 0\r\n\r\n")
        return stream.close()
    if path == "/api/event":
        with lock:
            stream.sendall(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\n\r\n")
            listeners.append(stream)
            tell("server.connected")
        return
    with lock:
        if not refused:
            if path.endswith("/environment"):
                body["variables"] = {name: value if name == "CRUCIBLE_THREAD" else "" for name, value in body["variables"].items()}
            note(told={"method": method, "path": path, "body": body})
    status, said = reply(method, path.split("?")[0], body)
    if status in (400, 403, 404) and not path.endswith("/reply"):
        # It is ended because of this, and may ask more until then or not.
        refused = True
    data = b"" if said is None else json.dumps(said, ensure_ascii=False).encode()
    if len(data) > 200:
        # In pieces, as long answers are.
        stream.sendall(b"HTTP/1.1 %d Any\r\nTransfer-Encoding: chunked\r\n\r\n" % status)
        for cut in range(0, len(data), 150):
            chunk(stream, data[cut:cut + 150])
        stream.sendall(b"0\r\n\r\n")
    else:
        stream.sendall(b"HTTP/1.1 %d Any\r\nContent-Length: %d\r\n\r\n%s" % (status, len(data), data))
    stream.close()


# Nothing is left behind if whoever started it is gone.
threading.Timer(100, os._exit, (1,)).start()
listener = socket.create_server(("127.0.0.1", 0))
print("Warning: this is a stand-in", flush=True)
print("opencode server listening on http://127.0.0.1:%d" % listener.getsockname()[1], flush=True)
while True:
    threading.Thread(target=serve, args=(listener.accept()[0],), daemon=True).start()
