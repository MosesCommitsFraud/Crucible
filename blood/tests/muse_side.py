"""Behaves like `muse serve`, as far as muse.py needs it. The message says what to do. No model is asked."""
import json
import os
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from noting import ARGUMENTS, hear, note, say, started

FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "crates", "muse", "fixtures")
KEPT = os.path.join(os.path.dirname(os.environ["STAND_IN_NOTES"]), "sessions")
started("MUSE_NO_AUTO_UPDATE", "META_API_KEY")
IS = os.environ.get("STAND_IN_IS", "")
if ARGUMENTS == ["--version"]:
    if IS == "broken":
        sys.exit(1)
    print("muse v1.4.3 (stand-in)")
    sys.exit(0)

session = None
made = 0
cost = 0
steered = []


def reply(line, result):
    say(jsonrpc="2.0", id=line["id"], result=result)


def refuse(line, message):
    say(jsonrpc="2.0", id=line["id"], error={"code": -32000, "message": message})


def tell(method, **params):
    say(jsonrpc="2.0", method=method, params={"sessionId": session, **params})


def new(prefix):
    global made
    made += 1
    return "%s-%d" % (prefix, made)


def item(what, turn, id, kind, revision, status, **more):
    tell("item/" + what, item={"itemId": id, "kind": kind, "turnId": turn, "revision": revision, "status": status, **more})


def words(turn, text):
    id = new("words")
    item("started", turn, id, "agentMessage", 1, "inProgress", text="")
    for at in range(0, len(text), 7):
        tell("item/delta", itemId=id, field="text", delta=text[at:at + 7])
    item("completed", turn, id, "agentMessage", 2, "completed", text=text)


def thought(turn, *parts):
    id = new("thought")
    item("started", turn, id, "reasoning", 1, "inProgress", summary=[])
    for at, part in enumerate(parts):
        for cut in (part[:4], part[4:]):
            tell("item/delta", itemId=id, field="summary.%d" % at, delta=cut)
    item("completed", turn, id, "reasoning", 2, "completed", summary=list(parts))


def call(turn, tool, args, status="completed", **more):
    id = new("call")
    item("started", turn, id, "toolCall", 1, "inProgress", tool=tool, args=json.dumps(args))
    item("completed", turn, id, "toolCall", 2, status, **more)


def end(turn, how="completed", **more):
    global cost
    cost += 0.25
    tell("session/tokenUsage", turnId=turn, usage={"inputTokens": 1100, "outputTokens": 50, "cachedTokens": 1000, "cacheReadTokens": 1000, "cacheWriteTokens": 90},
         cumulative={"cost": {"usd": cost}})
    tell("session/contextUsage", usedTokens=1150, windowTokens=100000, pressure="normal")
    tell("turn/completed", turnId=turn, terminal=how, **more)


def tools(turn):
    thought(turn, "Let me look at it.", "And then act.")
    words(turn, "I will change it \u00e4\u4e2d\U0001f600.")
    call(turn, "read_file", {"file_path": os.path.join(os.getcwd(), "src", "a.txt")}, visibleOutput="one\ntwo\n")
    call(turn, "grep", {"pattern": "x\"y", "path": "src"}, status="failed", failureReason="nothing found")
    call(turn, "edit_file", {"file_path": "src/a.txt", "old_string": "x\na\ny", "new_string": "x\nb\ny"}, visibleOutput="The file was changed.")
    call(turn, "write_file", {"path": "new.txt", "content": "1\n2"})
    call(turn, "edit_file", {"path": "src/a.txt", "old_string": "x", "new_string": "y"}, status="failed", visibleOutput="It is not there.", failureReason="no match")
    call(turn, "mcp__docs__find", {"query": "blood"}, result={"summary": "found"})
    call(turn, "web_search", {"query": "blood"}, text="much")
    call(turn, "weird", {}, fallbackText="odd")
    call(turn, "write_todos", {"todos": []})
    call(turn, "agent", {"subagent_type": "runner", "description": "Look"}, visibleOutput="looked")
    # A command says a part of it at a time, and in the end all of it in a report.
    id = new("call")
    item("started", turn, id, "toolCall", 1, "inProgress", tool="bash", args="{\"comm")
    item("updated", turn, id, "toolCall", 2, "inProgress", args=json.dumps({"command": "\n  make all\nmake test"}))
    item("updated", turn, id, "toolCall", 2, "inProgress", args="old news")
    for part in ("ma", "de\n"):
        tell("item/delta", itemId=id, field="output", delta=part)
    item("completed", turn, id, "toolCall", 3, "completed", visibleOutput=json.dumps({"exit_code": 0, "output": "\u00e4" * 40000}))
    item("completed", turn, new("shell"), "userShell", 1, "completed", commandText="ls -la", visibleOutput="a\nb")
    tell("session/todoListChanged", items=[{"text": "Look", "status": "completed"}, {"text": "Change", "status": "inProgress"}, {"text": "Test", "status": "pending"},
                                            {"text": "Never", "status": "cancelled"}])
    tell("session/todoListChanged", items=[{"text": "Look", "status": "completed"}, {"text": "Change", "status": "completed"}, {"text": "Test", "status": "inProgress"}])
    helper = new("helper")
    item("started", turn, helper, "subagent", 1, "inProgress", role="runner", objective="Look around\nand more", childSessionId="c", subagentId="s1")
    item("updated", turn, helper, "subagent", 2, "inProgress", controlStatus="resultReady", result={"text": "There is a file.\n"})
    item("completed", turn, helper, "subagent", 3, "completed")
    item("updated", "other", new("words"), "agentMessage", 1, "completed", text="of the helper")
    item("completed", turn, new("user"), "userMessage", 1, "completed", text="tools")
    words(turn, "Done.")
    tell("session/title", title="nothing to know")
    say(jsonrpc="2.0", method="usage/changed", params={"window": {"usedPercent": 90, "windowDurationMins": 300, "resetsAtMs": 2000000000000},
                                                       "weekly": {"usedPercent": 100, "resetsAtMs": 2000000500000}})
    end(turn)


def choice(id, decision, scope="once", feedback=True):
    return {"choiceId": id, "decision": decision, "scope": scope, "acceptsFeedback": feedback, "label": id}


CHOICES = [choice("always", "approved", "session"), choice("yes", "approved"), choice("no", "denied"), choice("stop", "abort")]


def wait_for(method, turn):
    """What it is told next of this kind. Nothing if it was stopped instead."""
    while True:
        line = hear()
        if line.get("method") == method:
            reply(line, {"status": "accepted"})
            return line["params"]
        if line.get("method") == "turn/interrupt":
            reply(line, {"status": "accepted"})
            end(turn, "cancelled")
            return None
        other(line)


def approval(turn, tool, args, subject, parts=1, **more):
    """Asks for each part, and says what was answered."""
    id = new("approval")
    about = {"approvalId": id, "turnId": turn, "toolName": tool, "rawArgs": json.dumps(args), "subject": subject, "availableChoices": CHOICES, **more}
    said = []
    for part in range(parts):
        about["currentRequirementId"] = {"approvalId": id, "sourceIndex": part}
        if part == 0:
            say(jsonrpc="2.0", id=700 + made, method="approval/request", params={"sessionId": session, **about})
            tell("approval/requested", **about)
        else:
            tell("approval/updated", approvalId=id, currentRequirementId=about["currentRequirementId"])
        told = wait_for("approval/decide", turn)
        if told is None:
            return None
        said.append({key: told.get(key) for key in ("choiceId", "requirementId", "feedback") if key in told})
        tell("approval/updated", approvalId=id, currentRequirementId=about["currentRequirementId"])
        if told["choiceId"] != "yes":
            break
    tell("approval/resolved", approvalId=id, turnId=turn)
    return re.sub(r"approval-\d+", "approval", json.dumps(said, sort_keys=True))


def questions(turn):
    id = new("input")
    options = [{"label": "Red", "description": "Warm"}, {"label": "Blue", "description": ""}]
    asked = [{"id": "q%d" % at, "header": header, "question": question, "options": options, "selection": {"mode": mode}}
             for at, (header, question, mode) in enumerate([("Colour", "Which colour?", "single"), ("", "Which ones?", "multiple")])]
    say(jsonrpc="2.0", id=800 + made, method="userInput/request", params={"sessionId": session, "userInputId": id, "turnId": turn, "questions": asked})
    told = None
    while told is None:
        line = hear()
        if line.get("method") in ("userInput/answer", "userInput/cancel"):
            reply(line, {"status": "accepted"})
            told = line
        elif line.get("method") == "turn/interrupt":
            reply(line, {"status": "accepted"})
            return end(turn, "cancelled")
        else:
            other(line)
    tell("userInput/settled", userInputId=id)
    words(turn, "%s %s" % (told["method"], json.dumps(told["params"].get("answers"), sort_keys=True)))
    end(turn)


def record(name, turn):
    """Plays a recorded session under today's names."""
    names = {}
    with open(os.path.join(FIXTURES, name + ".ndjson"), encoding="utf-8") as file:
        for line in file:
            it = json.loads(line)
            if "session" in it:
                names[it["session"]] = session
            elif "user" in it:
                if it["turn"] and turn is None:
                    return
                names[it["turn"]] = turn
                turn = None
            elif "decides" in it:
                wait_for("approval/decide", turn)
            elif "interrupts" in it:
                line = hear()
                reply(line, {"status": "accepted"})
            else:
                for old, now in names.items():
                    line = line.replace(old, now)
                it = json.loads(line)
                if "id" in it and "method" in it:
                    it["id"] += 900
                say(**it)


def message(turn, text):
    first = text.split("\n")[0]
    if first == "tools":
        tools(turn)
    elif first in ("ask", "ask file", "ask odd", "parts"):
        args = {"command": "ls"}
        subject = {"kind": "shell", "command": "ls -la"}
        if first == "ask file":
            args, subject = {"path": "a.txt", "content": "1"}, {"kind": "fileAccess", "access": "write", "path": "a.txt"}
        if first == "ask odd":
            args, subject = {"query": "x"}, {"kind": "other", "host": "example.org"}
        said = approval(turn, {"ask file": "write_file", "ask odd": "mcp__docs__find"}.get(first, "bash"), args, subject, 2 if first == "parts" else 1)
        if said is not None:
            words(turn, said)
            end(turn)
    elif first == "question":
        questions(turn)
    elif first == "withdraw":
        about = {"approvalId": "gone", "turnId": turn, "toolName": "bash", "rawArgs": "{}", "subject": {"kind": "shell", "command": "ls"}, "availableChoices": CHOICES,
                 "currentRequirementId": {"approvalId": "gone", "sourceIndex": 0}}
        tell("approval/requested", **about)
        time.sleep(0.2)
        tell("approval/resolved", approvalId="gone", turnId=turn)
        say(jsonrpc="2.0", id="odd", method="new/thing", params={})
        words(turn, json.dumps(hear(), sort_keys=True))
        end(turn)
    elif first == "hang":
        call(turn, "read_file", {"path": "a.txt"}, visibleOutput="one")
        item("started", turn, new("call"), "toolCall", 1, "inProgress", tool="bash", args="{\"command\":\"sleep\"}")
        words(turn, "Working.")
        line = hear()
        while line.get("method") != "turn/interrupt":
            if line.get("method") == "turn/steer":
                reply(line, {"status": "accepted"})
            else:
                other(line)
            line = hear()
        reply(line, {"status": "accepted"})
        end(turn, "cancelled")
    elif first == "steer":
        words(turn, "Waiting.")
        words(turn, "Heard " + json.dumps(wait_for("turn/steer", turn)["input"], sort_keys=True))
        end(turn)
    elif first == "late":
        words(turn, "Waiting.")
        while (line := hear()).get("method") != "turn/steer":
            other(line)
        end(turn)
        refuse(line, "no such turn")
    elif first == "background":
        flow = new("flow")
        item("started", turn, flow, "workflow", 1, "inProgress", entryId="ping-pong", workflowRunId="w1", children=[{"label": "one", "status": "scheduled"}, {"status": "running"}])
        words(turn, "It runs.")
        end(turn)
        time.sleep(0.2)
        item("completed", turn, flow, "workflow", 2, "completed", children=[{"label": "one", "terminal": "completed"}, {"terminal": "failed", "failureReason": "no"}], finalSummary="Both")
        own = new("own")
        tell("turn/started", turnId=own)
        words(own, "It is through.")
        end(own)
    elif first == "serve":
        item("started", turn, "served", "subagent", 1, "inProgress", role="server", childSessionId="c", subagentId="s7")
        end(turn)
    elif first == "helper asks":
        item("started", turn, new("helper"), "subagent", 1, "inProgress", role="helper", childSessionId="c", subagentId="s8")
        end(turn)
        time.sleep(0.1)
        approval("child", "bash", {"command": "ls"}, {"kind": "shell", "command": "ls"}, subagentOrigin={"subagentId": "s8"})
    elif first == "crash":
        print("out of memory", file=sys.stderr, flush=True)
        sys.exit(3)
    elif first == "vanish":
        sys.exit(0)
    elif first == "gap":
        tell("view/gap")
    elif first == "unseen":
        tell("session/viewHealthChanged", health="unavailable")
    elif first == "fail":
        end(turn, "failed", error={"message": "Out of credit"})
        # That counts for nothing any more.
        end(turn, "failed", error={"message": "Again"})
    elif first == "odd end":
        end(turn, "limited", reason="too long")
    elif first == "failed":
        end(turn, "failed")
    elif first.startswith("play "):
        record(first[5:], turn)
    else:
        with open(KEPT + "-" + session, "a", encoding="utf-8") as file:
            file.write(text + "\n")
        words(turn, "You said: " + text)
        end(turn)


def open_session(line):
    global session, cost
    params = line["params"]
    asked = params["sessionId"]
    path = KEPT + "-" + asked
    if line["method"] == "session/resume":
        if not os.path.exists(path) or "forget" in open(path, encoding="utf-8").read():
            return refuse(line, "Session not found")
        cost = 5
        session = asked
        return reply(line, {"session": {"sessionId": session, "modelId": "muse-other"}})
    session = asked
    open(path, "a").close()
    reply(line, {"session": {"sessionId": session, "modelId": params.get("modelId")}})


def other(line):
    method, params = line.get("method"), line.get("params", {})
    if method == "initialize" and IS == "older":
        refuse(line, "unknown method")
    elif method == "model/list" and IS == "unwilling":
        refuse(line, "not now")
    elif method == "model/list" and IS == "signed out":
        reply(line, {"providerId": "meta", "models": []})
    elif method == "initialize":
        reply(line, {"schema": {"version": 1}, "grantedCapabilities": params["capabilities"]["requestedCapabilities"]})
    elif method == "model/list":
        model = {"displayLabel": "", "providerId": "meta", "isDefault": False, "variants": ["low", "high"]}
        reply(line, {"providerId": "meta", "models": [{**model, "modelId": "muse-other"}, {**model, "modelId": "muse-spark-1.3", "displayLabel": "muse-spark-1.3", "isDefault": True},
                                                      {**model, "modelId": "named", "displayLabel": "The Named", "variants": "unknown"}, {**model, "modelId": "x", "providerId": "y"}]})
    elif method in ("session/start", "session/resume"):
        open_session(line)
    elif method == "skill/list":
        reply(line, {"skills": [{"selector": "tidy", "description": "Tidies up"}, {"selector": "x:y", "displayName": "X"}, {"description": "none"}]})
    elif method == "turn/start":
        turn = params["commandId"]
        text = params["input"][0].get("text", json.dumps(params["input"][0], sort_keys=True))
        if text == "refuse":
            return refuse(line, "Not with this account")
        reply(line, {"turnId": turn, "disposition": "started"})
        tell("turn/started", turnId=turn, commandId=turn)
        message(turn, text)
    elif method == "session/compact":
        if made == 0:
            return reply(line, {"status": "noop", "reason": "It is too short"})
        reply(line, {"status": "accepted"})
        id = new("compaction")
        item("started", None, id, "compaction", 1, "inProgress")
        item("completed", None, id, "compaction", 2, "completed", outcome="compacted")
    elif method in ("subagent/stop", "workflow/cancel"):
        reply(line, {"status": "accepted"})
        item("completed", None, "served", "subagent", 2, "cancelled")
    elif "id" in line and method:
        reply(line, {"status": "accepted"})


while True:
    other(hear())
