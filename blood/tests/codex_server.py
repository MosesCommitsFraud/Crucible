"""Behaves like `codex app-server`, as far as codex.py needs it. The message says what to do. No model is asked."""
import json
import os
import sys
import time

sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8", newline="\n")
ARGUMENTS = sys.argv[1:]
HOME = os.environ.get("CODEX_HOME")
AUTH = os.path.join(HOME or os.path.join(os.environ["USERPROFILE"], ".codex"), "auth.json")
heard = []
thread = None
turns = 0
made = 0
total = 0
goal = None
ended = set()


def say(**line):
    print(json.dumps(line, ensure_ascii=False), flush=True)


def tell(method, **params):
    say(method=method, params={"threadId": thread, **params})


def hear():
    text = sys.stdin.readline()
    if not text:
        sys.exit(0)
    line = json.loads(text)
    note({"heard": line})
    return line


def note(it):
    """Kept until it is known that this is a session: whoever only looks at the account leaves nothing in its folder."""
    heard.append(it)
    if thread and os.environ.get("STAND_IN_NOTES"):
        with open("heard", "a", encoding="utf-8") as file:
            for it in heard:
                print(json.dumps(it, sort_keys=True), file=file)
        heard.clear()


def new(prefix):
    global made
    made += 1
    return "%s-%d" % (prefix, made)


def account():
    """Who is signed in stands in the file of the login, as the test wants it."""
    if not os.path.exists(AUTH):
        return None
    with open(AUTH, encoding="utf-8") as file:
        return json.load(file)


def limits(used, name="codex"):
    return {"limitId": name, "primary": {"usedPercent": used, "windowDurationMins": 300, "resetsAt": 2000000000},
            "secondary": {"usedPercent": 100, "windowDurationMins": 10080, "resetsAt": 2000500000}}


def models():
    efforts = [{"reasoningEffort": it, "description": it} for it in ("low", "medium", "high")]
    return [{"id": "gpt-best", "model": "gpt-best", "displayName": "GPT-Best", "description": "The best one", "hidden": False, "isDefault": True,
             "supportedReasoningEfforts": efforts, "defaultReasoningEffort": "medium", "serviceTiers": [{"id": "fast", "name": "Fast", "description": "1.5x speed"}]},
            {"id": "gpt-small", "model": "gpt-small", "displayName": "gpt-small", "hidden": False, "isDefault": False, "supportedReasoningEfforts": efforts[:1]},
            {"id": "gpt-secret", "model": "gpt-secret", "displayName": "Secret", "hidden": True, "isDefault": False, "supportedReasoningEfforts": efforts}]


def answer(line):
    """Answers what does not begin or end a turn. False if it is something else."""
    global thread, goal
    id, method, params = line.get("id"), line.get("method"), line.get("params", {})
    result = {}
    if method in ("initialized", None):
        return True
    if method == "initialize":
        result = {"userAgent": "stand-in"}
    elif method == "model/list":
        result = {"data": models(), "nextCursor": None}
    elif method == "account/read":
        result = {"account": account(), "requiresOpenaiAuth": True}
    elif method == "account/rateLimits/read":
        if (account() or {}).get("type") != "chatgpt":
            say(id=id, error={"code": -32600, "message": "chatgpt authentication required to read rate limits"})
            return True
        result = {"rateLimits": limits(25), "rateLimitsByLimitId": {"codex": limits(25), "codex_small": limits(5.5, "codex_small")},
                  "rateLimitResetCredits": {"availableCount": 2, "credits": [{"status": "available", "expiresAt": 2000000100}, {"status": "used", "expiresAt": 5}]}}
    elif method == "account/rateLimitResetCredit/consume":
        # A file says what comes of it. The key stays the same until something did.
        path = os.path.join(os.environ["USERPROFILE"], "credit.txt")
        with open(path, encoding="utf-8") as file:
            outcome, *keys = file.read().split()
        with open(path, "w", encoding="utf-8") as file:
            file.write(" ".join([outcome, *keys, params["idempotencyKey"]]))
        if outcome == "refuse":
            say(id=id, error={"code": -32600, "message": "not now"})
            return True
        result = {"outcome": outcome}
    elif method == "skills/list":
        path = "/x/.codex/skills/tidy/SKILL.md"
        result = {"data": [{"cwd": os.getcwd(), "errors": [], "skills": [
            {"name": "tidy", "description": "Tidies up", "enabled": True, "path": path, "scope": "user"},
            {"name": "off", "description": "Not used", "enabled": False, "path": path, "scope": "user"},
            {"name": "app", "description": "Long", "interface": {"shortDescription": "Short"}, "enabled": True, "path": "C:\\x\\plugins\\cache\\a\\SKILL.md", "scope": "user"},
            {"name": "here", "description": "Of the project", "enabled": True, "path": "/x", "scope": "repo"}]}]}
    elif method == "mcpServerStatus/list":
        result = {"data": [{"name": "docs", "authStatus": "unsupported", "tools": {"search": {}, "find": {}}}, {"name": "mail", "authStatus": "unsupported", "runtimeStatus": "disabled", "tools": {}},
                           {"name": "bad", "authStatus": "unsupported", "tools": {}, "toolsError": "It does not start"}]}
    elif method in ("thread/start", "thread/resume"):
        if method == "thread/resume" and os.path.exists("lost"):
            os.remove("lost")
            say(id=id, error={"code": -32600, "message": "no rollout found for thread id " + params["threadId"]})
            return True
        if os.path.exists("closed"):
            os.remove("closed")
            say(id=id, error={"code": -32600, "message": "the settings are broken"})
            return True
        thread = params.get("threadId") or "session-%d" % os.getpid()
        note({"arguments": ARGUMENTS, "home": HOME})
        result = {"thread": {"id": thread, "turns": []}, "model": "gpt-best"}
    elif method == "thread/goal/get":
        result = {"goal": goal}
    elif method == "thread/goal/set":
        goal = {**(goal or {"tokensUsed": 7, "tokenBudget": None, "timeUsedSeconds": 3}), "status": params["status"]}
        if "objective" in params:
            goal["objective"] = params["objective"]
        tell("thread/goal/updated", turnId=None, goal=goal)
        result = {"goal": goal}
    elif method == "thread/goal/clear":
        result = {"cleared": goal is not None}
        goal = None
        tell("thread/goal/cleared")
    elif method in ("turn/start", "turn/steer", "turn/interrupt", "thread/compact/start"):
        return False
    else:
        say(id=id, error={"code": -32601, "message": "unknown method " + method})
        return True
    say(id=id, result=result)
    return True


def item(done, **it):
    tell("item/completed" if done else "item/started", turnId=turn(), item=it)


def turn():
    return "turn-%d" % turns


def begin(line=None):
    global turns
    turns += 1
    if line:
        say(id=line["id"], result={"turn": {"id": turn(), "status": "inProgress", "items": [], "error": None}} if line["method"] == "turn/start" else {})
    tell("turn/started", turn={"id": turn(), "status": "inProgress", "items": [], "error": None})


def end(status="completed", error=None):
    global total
    ended.add(turn())
    total += 1150
    last = {"totalTokens": 1150, "inputTokens": 1100, "cachedInputTokens": 1000, "cacheWriteInputTokens": 40, "outputTokens": 50, "reasoningOutputTokens": 20}
    for _ in range(2):
        tell("thread/tokenUsage/updated", turnId=turn(), tokenUsage={"total": {"totalTokens": total}, "last": last, "modelContextWindow": 272000})
    tell("turn/completed", turn={"id": turn(), "status": status, "items": [], "error": error})


def speak(text, pieces=3):
    id = new("message")
    item(False, type="agentMessage", id=id, text="")
    size = len(text) // pieces + 1
    for at in range(0, len(text), size):
        tell("item/agentMessage/delta", turnId=turn(), itemId=id, delta=text[at:at + size])
    item(True, type="agentMessage", id=id, text=text)


def think(*parts):
    id = new("reasoning")
    item(False, type="reasoning", id=id, summary=[], content=[])
    for index, part in enumerate(parts):
        tell("item/reasoning/summaryPartAdded", turnId=turn(), itemId=id, summaryIndex=index)
        for piece in (part[:5], part[5:]):
            tell("item/reasoning/summaryTextDelta", turnId=turn(), itemId=id, summaryIndex=index, delta=piece)
    item(True, type="reasoning", id=id, summary=list(parts), content=[])


def command(id, text, actions, output="", status="completed", ends=True):
    it = {"type": "commandExecution", "id": id, "command": "bash -lc '%s'" % text, "cwd": os.getcwd(), "commandActions": actions}
    item(False, **it, status="inProgress", aggregatedOutput=None)
    if ends:
        if output:
            tell("item/commandExecution/outputDelta", turnId=turn(), itemId=id, delta=output[:4])
        item(True, **it, status=status, aggregatedOutput=output, exitCode=0 if status == "completed" else 1)


CHANGES = [{"path": "src/a.txt", "kind": {"type": "update", "move_path": None}, "diff": "@@ -1,2 +1,2 @@\n x\n-a\n+b\n"},
           {"path": "new.txt", "kind": {"type": "add"}, "diff": "1\n2\n"}, {"path": "old.txt", "kind": {"type": "delete"}, "diff": "gone\n"},
           {"path": "from.txt", "kind": {"type": "update", "move_path": "to.txt"}, "diff": "@@ -1 +1 @@\n-a\n+b\n\n\nMoved to: to.txt"}]


helper = None


def helps():
    """An agent that goes on, with a command that still runs when the turn is over."""
    global helper
    helper = new("helper")
    it = {"type": "collabAgentToolCall", "id": "spawns " + helper, "tool": "spawnAgent", "prompt": "Look around.\nEverywhere.", "receiverThreadIds": [helper]}
    item(False, **it, status="inProgress")
    of_helper("turn/started", turn={"id": "of " + helper})
    item(True, **it, status="completed")
    step(1)
    speak("It looks around.")


def of_helper(method, **params):
    say(method=method, params={"threadId": helper, **params})


def step(at, code=None):
    """What the agent does: a command that begins, or what came of it."""
    it = {"type": "commandExecution", "id": "step %d" % at, "command": "bash -lc 'make %d'" % at, "commandActions": []}
    if code is None:
        return of_helper("item/started", item={**it, "status": "inProgress"})
    of_helper("item/completed", item={**it, "status": "failed", "aggregatedOutput": "It is broken", "exitCode": code})


def helps_on():
    """The next turn, while the agent goes on. Its last command never tells how it ended."""
    speak("Meanwhile.")
    step(1, 1)
    step(2)
    of_helper("item/completed", item={"type": "agentMessage", "id": "words", "text": "I go on."})
    speak("That was mine.")
    end()
    time.sleep(0.2)
    step(2, 2)
    step(3)
    of_helper("turn/completed", turn={"id": "of " + helper, "status": "completed"})


def tools():
    think("**Looking**\nat it", "And then \u00e4\u4e2d\U0001f600")
    think()
    speak("I will change it \u00e4\u4e2d\U0001f600.")
    command("c1", "cat src/a.txt", [{"type": "read", "command": "cat src/a.txt", "name": "a.txt", "path": os.path.join(os.getcwd(), "src", "a.txt")}], "one\ntwo\n")
    command("c2", "rg x src", [{"type": "search", "command": "rg x src", "query": "x", "path": "src"}, {"type": "listFiles", "command": "ls", "path": None}], "nothing", "failed")
    command("c3", "make it", [{"type": "unknown", "command": "make it"}], "\u00e4" * 40000)
    command("c4", "echo '\\''no'\\''", [], "", "declined")
    changes = [{**it, "path": os.path.join(os.getcwd(), it["path"].replace("/", os.sep))} for it in CHANGES]
    item(False, type="fileChange", id="e1", changes=changes, status="inProgress")
    item(True, type="fileChange", id="e1", changes=changes, status="completed")
    call = {"type": "mcpToolCall", "id": "m1", "server": "docs", "tool": "find", "arguments": {"query": "blood", "a": 1}}
    item(False, **call, status="inProgress", result=None, error=None)
    item(True, **call, status="completed", result={"content": [{"type": "text", "text": "found"}, {"type": "text", "text": "more"}]}, error=None)
    item(True, **{**call, "id": "m2"}, status="failed", result=None, error={"message": "no such page"})
    item(True, type="dynamicToolCall", id="d1", tool="own", arguments={"path": "a\nb"}, status="completed")
    item(True, type="webSearch", id="w1", query="", action={"type": "openPage", "url": "https://example.com"})
    item(True, type="webSearch", id="w2", query="blood", action={"type": "search", "query": "blood"})
    item(True, type="newThing", id="n1", text="?")
    agent = {"type": "collabAgentToolCall", "id": "a1", "tool": "spawnAgent", "prompt": "Look around\nwell", "model": "gpt-small", "senderThreadId": thread}
    item(False, **agent, status="inProgress", receiverThreadIds=[])
    item(True, **agent, status="completed", receiverThreadIds=["child"])
    say(method="turn/started", params={"threadId": "child", "turn": {"id": "t"}})
    for it in ({"type": "commandExecution", "id": "c1", "command": "ls", "commandActions": [], "status": "completed", "aggregatedOutput": "a"},
               {"type": "agentMessage", "id": "x", "text": "There is a file."}, {"type": "reasoning", "id": "y", "summary": ["Hm"]}):
        say(method="item/completed", params={"threadId": "child", "turnId": "t", "item": it})
    say(method="turn/completed", params={"threadId": "child", "turn": {"id": "t", "status": "completed"}})
    item(True, type="collabAgentToolCall", id="a2", tool="wait", status="completed", receiverThreadIds=["child"])
    for state in ("pending", "inProgress", "completed"):
        tell("turn/plan/updated", turnId=turn(), explanation=None, plan=[{"step": "Look", "status": "completed"}, {"step": "Change", "status": state}])
    item(False, type="plan", id="p1", text="")
    tell("item/plan/delta", turnId=turn(), itemId="p1", delta="# Plan")
    item(True, type="plan", id="p1", text="# Plan\n1. Do it")
    say(method="account/rateLimits/updated", params={"rateLimits": {**limits(90), "secondary": None}})
    say(method="mcpServer/startupStatus/updated", params={"name": "bad", "status": "ready", "error": None})
    say(method="mcpServer/startupStatus/updated", params={"name": "docs", "status": "failed", "error": "It ended"})
    tell("some/newThing", a=1)
    speak("Done.")


def interrupted(line):
    if line.get("method") != "turn/interrupt":
        return False
    say(id=line["id"], result={})
    end("interrupted")
    return True


def ask(method, **params):
    """Asks, and says what was answered. Nothing if the user stopped instead."""
    id = new("request")
    say(id=id, method=method, params={"threadId": thread, "turnId": turn(), **params})
    said = wait(lambda line: line.get("id") == id and "method" not in line)
    if said:
        say(method="serverRequest/resolved", params={"threadId": thread, "requestId": id})
        speak(json.dumps(said.get("result", said.get("error")), sort_keys=True))


def wait(what):
    """The line that was waited for, or nothing if the turn was stopped."""
    while True:
        line = hear()
        if what(line):
            return line
        if interrupted(line):
            return None
        if line.get("method") == "turn/steer":
            say(id=line["id"], result={"turnId": turn()})
            speak("Heard: " + line["params"]["input"][0]["text"])
        else:
            answer(line)


QUESTIONS = [{"id": "colour", "header": "Colour", "question": "Which colour?", "options": [{"label": "Red", "description": "Warm"}, {"label": "Blue", "description": ""}]},
             {"id": "why", "header": "", "question": "Why?", "options": None}]
FORM = {"type": "object", "required": ["size"], "properties": {
    "size": {"type": "string", "title": "Size", "enum": ["s", "m"], "enumNames": ["Small", "Middle"]}, "count": {"type": "integer", "title": "How many?"},
    "sure": {"type": "boolean", "description": "Really?"}, "tags": {"type": "array", "items": {"type": "string", "enum": ["a", "b"]}}}}


def message(line):
    global goal
    parts = line["params"].get("input", [])
    text = parts[0]["text"] if parts else ""
    first = text.split("\n")[0]
    if first == "refuse":
        return say(id=line["id"], error={"code": -32600, "message": "The model is not there."})
    begin(line)
    item(True, type="userMessage", id=new("user"), content=parts)
    if line["method"] == "thread/compact/start":
        item(False, type="contextCompaction", id="compact")
        item(True, type="contextCompaction", id="compact")
    elif first == "tools":
        tools()
    elif first == "ask":
        ask("item/commandExecution/requestApproval", itemId="c1", command="bash -lc 'rm -r x'", cwd=os.getcwd(), reason="It is not needed")
    elif first == "network":
        ask("item/commandExecution/requestApproval", itemId="c1", networkApprovalContext={"host": "example.com", "protocol": "https"})
    elif first == "edit":
        item(False, type="fileChange", id="e1", changes=CHANGES[:2], status="inProgress")
        ask("item/fileChange/requestApproval", itemId="e1", reason=None, grantRoot=None)
    elif first == "rights":
        ask("item/permissions/requestApproval", itemId="r1", permissions={"network": {"enabled": True}, "fileSystem": {"write": ["/x"]}})
    elif first == "question":
        ask("item/tool/requestUserInput", itemId="q1", questions=QUESTIONS)
    elif first == "server":
        ask("mcpServer/elicitation/request", serverName="docs", mode="form", message="Allow docs to run find?", requestedSchema={"type": "object", "properties": {}},
            _meta={"persist": ["session", "always"], "tool_params": {"query": "x"}})
    elif first == "form":
        ask("mcpServer/elicitation/request", serverName="docs", mode="form", message="What do you want?", requestedSchema=FORM)
    elif first == "page":
        ask("mcpServer/elicitation/request", serverName="docs", mode="url", message="Sign in", url="https://example.com")
    elif first == "unknown":
        ask("item/tool/call", tool="x", arguments={})
    elif first == "withdraw":
        say(id=77, method="item/commandExecution/requestApproval", params={"threadId": thread, "itemId": "c1", "command": "ls"})
        time.sleep(0.2)
        say(method="serverRequest/resolved", params={"threadId": thread, "requestId": 77})
        speak("Never mind.")
    elif first == "retry":
        for attempt in (1, 2):
            tell("error", turnId=turn(), willRetry=True, error={"message": "Reconnecting... %d/5" % attempt, "additionalDetails": "stream closed",
                                                               "codexErrorInfo": {"responseStreamDisconnected": {"httpStatusCode": 429}}})
        speak("Now it works.")
    elif first == "background":
        command("b1", "serve", [], ends=False)
        speak("It runs.")
        end()
        time.sleep(0.4)
        it = {"type": "commandExecution", "id": "b1", "command": "bash -lc 'serve'", "commandActions": []}
        item(True, **it, status="completed", aggregatedOutput="served")
        time.sleep(0.2)
        begin()
        speak("It has ended.")
    elif first == "helps":
        helps()
    elif first == "helps on":
        helps_on()
    elif first == "steer":
        speak("Waiting.")
        more = hear()
        while more.get("method") != "turn/steer":
            answer(more)
            more = hear()
        say(id=more["id"], result={"turnId": turn()})
        speak("You said: " + more["params"]["input"][0]["text"])
    elif first == "late":
        speak("Waiting.")
        more = hear()
        while more.get("method") != "turn/steer":
            answer(more)
            more = hear()
        # It comes just as the turn is over.
        end()
        return say(id=more["id"], error={"code": -32600, "message": "no active turn to steer"})
    elif first == "hang":
        speak("Working.")
        wait(lambda line: False)
        return
    elif first == "crash":
        speak("Oh no")
        print("out of memory", file=sys.stderr)
        sys.exit(3)
    elif first == "vanish":
        sys.exit(4)
    elif first == "fail":
        error = {"message": "The model is overloaded.", "additionalDetails": "Try later", "codexErrorInfo": "serverOverloaded"}
        tell("error", turnId=turn(), willRetry=False, error=error)
        return end("failed", error)
    elif first == "odd":
        print("this is no JSON", flush=True)
        print("[1]", flush=True)
        say(method="error", params={"message": "Something"})
        return end("failed", {})
    elif first == "forget":
        for name in ("lost", "closed")[:1 if text == first else 2]:
            open(name, "w").close()
        speak("I forget everything.")
    elif first.startswith("This thread's goal is already set."):
        speak("On it.")
        # The answer to what comes with the turn.
        time.sleep(0.2)
        while goal["status"] != "active":
            answer(hear())
        end()
        begin()
        speak("Reached.")
        goal = {**goal, "status": "complete"}
        tell("thread/goal/updated", turnId=turn(), goal=goal)
    else:
        speak("You said: " + text)
    if turn() not in ended:
        end()


def main():
    if ARGUMENTS[:1] == ["--version"]:
        return print("codex-cli 0.179.0")
    if ARGUMENTS[:1] == ["logout"]:
        os.remove(AUTH)
        return print("Successfully logged out")
    if "app-server" not in ARGUMENTS:
        sys.exit("no such command")
    while True:
        line = hear()
        if line.get("method") in ("turn/start", "thread/compact/start"):
            message(line)
        elif line.get("method") == "turn/interrupt" and line["params"]["threadId"] == helper:
            say(id=line["id"], result={})
            of_helper("turn/completed", turn={"id": line["params"]["turnId"], "status": "interrupted"})
        elif line.get("method") in ("turn/steer", "turn/interrupt"):
            say(id=line["id"], error={"code": -32600, "message": "no active turn"})
        else:
            answer(line)


main()
