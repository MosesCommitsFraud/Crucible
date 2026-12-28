"""Behaves like `claude -p` with stream-json, as far as agent.py needs it. The message says what to do. No model is asked."""
import json
import os
import sys
import time

sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8", newline="\n")
ARGUMENTS = sys.argv[1:]
MODEL = "claude-best-1"
SESSION = ARGUMENTS[ARGUMENTS.index("--resume") + 1] if "--resume" in ARGUMENTS else "session-%d" % os.getpid()
made = 0
cost = 0


def say(**line):
    print(json.dumps(line, ensure_ascii=False), flush=True)


def stream(**event):
    say(type="stream_event", event=event, parent_tool_use_id=None)


def new(prefix):
    global made
    made += 1
    return "%s-%d" % (prefix, made)


def begin():
    message = new("message")
    usage = {"input_tokens": 10, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 90,
             "cache_creation": {"ephemeral_5m_input_tokens": 90}}
    stream(type="message_start", message={"id": message, "model": MODEL, "usage": usage})
    return message


def end(message, content):
    say(type="assistant", uuid=new("place"), parent_tool_use_id=None, message={"id": message, "model": MODEL, "content": content})
    stream(type="message_delta", usage={"output_tokens": 50})


def words(index, text, pieces=3):
    stream(type="content_block_start", index=index, content_block={"type": "text", "text": ""})
    size = len(text) // pieces + 1
    for at in range(0, len(text), size):
        stream(type="content_block_delta", index=index, delta={"type": "text_delta", "text": text[at:at + size]})
    stream(type="content_block_stop", index=index)
    return {"type": "text", "text": text}


def thought(index, text):
    stream(type="content_block_start", index=index, content_block={"type": "thinking", "thinking": ""})
    if text:
        for part in (text[:5], text[5:]):
            stream(type="content_block_delta", index=index, delta={"type": "thinking_delta", "thinking": part})
    stream(type="content_block_stop", index=index)
    return {"type": "thinking", "thinking": text}


def call(index, id, name, input):
    stream(type="content_block_start", index=index, content_block={"type": "tool_use", "id": id, "name": name, "input": {}})
    written = json.dumps(input)
    for part in (written[:7], written[7:]):
        stream(type="content_block_delta", index=index, delta={"type": "input_json_delta", "partial_json": part})
    stream(type="content_block_stop", index=index)
    return {"type": "tool_use", "id": id, "name": name, "input": input}


def answered(id, content, more=None, failed=False):
    block = {"type": "tool_result", "tool_use_id": id, "content": content, "is_error": failed}
    say(type="user", message={"role": "user", "content": [block]}, parent_tool_use_id=None, tool_use_result=more)


def result(**more):
    global cost
    cost += 0.25
    usage = {"input_tokens": 10, "output_tokens": 50, "cache_read_input_tokens": 1000, "cache_creation_input_tokens": 90,
             "output_tokens_details": {"thinking_tokens": 20}}
    say(**{"type": "result", "subtype": "success", "is_error": False, "terminal_reason": "completed", "result": "", "usage": usage,
           "total_cost_usd": cost, "modelUsage": {MODEL + "[1m]": {"contextWindow": 1000000}}, **more})


def speak(text):
    message = begin()
    end(message, [words(0, text)])


def tools():
    message = begin()
    content = [thought(0, "Let me look at it."), thought(1, ""), words(2, "I will change it \u00e4\u4e2d\U0001f600."),
               call(3, "c1", "Read", {"file_path": os.path.join(os.getcwd(), "src", "a.txt")}),
               call(4, "c2", "Grep", {"pattern": "x\"y", "path": "src"})]
    end(message, content)
    answered("c1", [{"type": "text", "text": "one"}, {"type": "text", "text": "two\n"}])
    answered("c2", "<tool_use_error>nothing found</tool_use_error>", failed=True)
    message = begin()
    todos = [{"content": "Look", "status": "completed"}, {"content": "Change", "status": "in_progress"}, {"content": "Test", "status": "pending"}]
    edit = {"file_path": "src/a.txt", "old_string": "a", "new_string": "b"}
    content = [call(0, "c3", "Edit", edit), call(1, "c4", "Write", {"file_path": "new.txt", "content": "1\n2"}),
               call(2, "c5", "TodoWrite", {"todos": todos}), call(3, "c6", "mcp__docs__find", {"query": "blood"}),
               call(4, "c7", "Bash", {"command": "\n  make all\nmake test", "description": "Builds"}),
               call(5, "c8", "Task", {"description": "Look around", "prompt": "Look"}),
               call(6, "c9", "TaskCreate", {"subject": "Later"}), call(7, "c10", "Weird", {})]
    end(message, content)
    patch = [{"oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 2, "lines": [" x", "-a", "+b"]}]
    answered("c3", "The file was changed.", {"filePath": "src/a.txt", "structuredPatch": patch})
    answered("c4", "Created.", {"type": "create", "content": "1\n2"})
    answered("c5", "Todos changed.")
    answered("c6", [{"type": "image"}, {"type": "text", "text": "found"}])
    answered("c7", "\u00e4" * 40000)
    say(type="assistant", parent_tool_use_id="c8", message={"id": "sub", "model": MODEL, "content": [
        {"type": "text", "text": "Looking."}, {"type": "tool_use", "id": "s1", "name": "Glob", "input": {"pattern": "**/*.rs"}}]})
    say(type="user", parent_tool_use_id="c8", message={"content": [{"type": "tool_result", "tool_use_id": "s1", "content": "a.rs"}]})
    answered("c8", "There is a file.")
    answered("c9", "Task #3 created successfully: Later")
    speak("Done.")
    say(type="rate_limit_event", rate_limit_info={"rateLimitType": "five_hour", "status": "allowed_warning", "resetsAt": 2000000000, "utilization": 0.9})
    result()


def at_length():
    """Tools that give back much, in all the ways it may be cut."""
    said = {"Read": "\u00e4 line of it \U0001f600\n" * 300, "Bash": "\u20ac" * 1000, "Task": "It is long.\n" * 400, "Grep": "a" * 2048,
            "WebFetch": "b" * 1500 + "\n" + "c" * 1023 + "\n.", "Glob": "d" * 1025 + "\n" + "e" * 1023}
    message = begin()
    end(message, [call(at, "long%d" % at, name, {"command": "x"}) for at, name in enumerate(said)])
    for at, (name, text) in enumerate(said.items()):
        answered("long%d" % at, text, failed=name == "Bash")
    result()


def much(size):
    """A subagent, whose answer is never cut, and a command that said as much."""
    message = begin()
    asked = [call(0, new("much"), "Task", {"description": "Look", "prompt": "Look"}), call(1, new("much"), "Bash", {"command": "x"})]
    end(message, asked)
    for it in asked:
        answered(it["id"], (it["name"] + " says \u00e4.\n") * (size // 14))
    speak("That was much.")
    result()


def ask(tool, input, **more):
    """Asks, and says what was answered."""
    request = new("request")
    say(type="control_request", request_id=request, request={"subtype": "can_use_tool", "tool_name": tool, "input": input, **more})
    while True:
        line = hear()
        if line["type"] == "control_response":
            return line["response"]
        if interrupts(line):
            return None


def hear():
    line = sys.stdin.readline()
    if not line:
        sys.exit(0)
    return json.loads(line)


def interrupts(line):
    if line["type"] == "control_request" and line["request"]["subtype"] == "interrupt":
        result(is_error=True, terminal_reason="aborted_streaming")
        return True
    return False


def replay(line):
    say(type="user", uuid=line["uuid"], message=line["message"], isReplay=True)


def background():
    message = begin()
    end(message, [call(0, "b1", "Bash", {"command": "serve", "run_in_background": True})])
    task = {"task_id": "t1", "task_type": "local_bash", "description": "Serves\nall"}
    say(type="system", subtype="background_tasks_changed", tasks=[task, {"task_id": "t2", "task_type": "x", "ambient": True}])
    say(type="system", subtype="task_started", task_id="t1", tool_use_id="b1")
    answered("b1", "Command running in background with ID: t1. Output is being written to: C:\\temp\\tasks\\t1.output. You will hear.")
    speak("It runs.")
    result()


helper = None


def helps():
    """A subagent that goes on in the background, with a command that still runs when the turn is over."""
    global helper
    helper = new("helper")
    end(begin(), [call(0, helper, "Agent", {"description": "Look around", "prompt": "Look", "run_in_background": True})])
    say(type="system", subtype="task_started", task_id="of " + helper, tool_use_id=helper)
    say(type="system", subtype="background_tasks_changed", tasks=[{"task_id": "of " + helper, "task_type": "local_agent", "description": "Look around"}])
    answered(helper, "It works in the background.")
    step(1)
    speak("It looks around.")
    result()


def step(at, said=None):
    """What the subagent does: a command that begins, or what came of it."""
    id = "%s step %d" % (helper, at)
    if said is None:
        content = [{"type": "tool_use", "id": id, "name": "Bash", "input": {"command": "make %d" % at}}]
        return say(type="assistant", parent_tool_use_id=helper, message={"id": new("sub"), "model": MODEL, "content": content})
    say(type="user", parent_tool_use_id=helper, message={"content": [{"type": "tool_result", "tool_use_id": id, "content": said, "is_error": True}]})


def helps_on():
    """The next turn, while the subagent goes on. Its last command never tells how it ended."""
    speak("Meanwhile.")
    step(1, "Exit code 1\nIt is broken")
    step(2)
    say(type="assistant", parent_tool_use_id=helper, message={"id": new("sub"), "model": MODEL, "content": [{"type": "text", "text": "I go on."}]})
    speak("That was mine.")
    result()
    time.sleep(0.2)
    step(2, "Exit code 2")
    step(3)
    say(type="system", subtype="background_tasks_changed", tasks=[])


def request(**what):
    """Asks for something of its own, and says what was answered."""
    id = new("request")
    say(type="control_request", request_id=id, request=what)
    while (line := hear())["type"] != "control_response":
        if interrupts(line):
            return None
    return line["response"]["response"]


def echo(answer):
    if answer is not None:
        speak(json.dumps(answer, sort_keys=True))
        result()


def itself(text):
    say(type="assistant", uuid=new("place"), parent_tool_use_id=None, message={"id": new("message"), "model": "<synthetic>", "content": [{"type": "text", "text": text}]})


goal = None
PNG = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEUlEQVR4nGP4z8AARGDiPwMAHfAD/aAzCYkAAAAASUVORK5CYII="


def pursue(wish):
    """What `/goal` does: sets it, clears it, or tells it."""
    global goal
    if wish == "clear":
        itself("Goal cleared: " + goal if goal else "No goal set")
        goal = None
    elif wish:
        goal = wish
        itself("Goal set: " + wish)
        speak("I begin.")
        say(type="user", isSynthetic=True, parent_tool_use_id=None, message={"role": "user", "content": "Stop hook feedback:\n[%s]: not yet" % wish})
        speak("I go on.")
        if "capped" in wish:
            say(type="system", subtype="notification", key="stop-hook-block-cap")
    elif goal:
        itself("Goal active: %s (2 turns)" % goal)
    else:
        itself("No goal set")
    result()


def flow(how):
    message = begin()
    end(message, [call(0, "w1", "Workflow", {"name": "review", "script": "agent('x')"})])
    say(type="system", subtype="background_tasks_changed", tasks=[{"task_id": "f1", "task_type": "local_workflow", "description": "Reviews all"}])
    say(type="system", subtype="task_started", task_id="f1", tool_use_id="w1", task_type="local_workflow", workflow_name="review", description="Reviews all")
    answered("w1", "Workflow launched in background.")

    def goes(kind="task_progress", more=(), **line):
        say(type="system", subtype=kind, task_id="f1", workflow_progress=list(more), **line)

    one = {"type": "workflow_agent", "index": 1, "label": " Reads ", "phaseIndex": 1}
    two = {**one, "index": 2, "label": "Checks"}
    goes(more=[{"type": "workflow_phase", "index": 2, "title": "Check"}, {"type": "workflow_phase", "index": 1, "title": "Read"},
               {**one, "state": "queued", "promptPreview": "Read it"}, {**two, "state": "start"}])
    goes(more=[{**one, "state": "start", "startedAt": 1000, "model": "small"}])
    goes(more=[{**one, "state": "start", "startedAt": 1000}])
    speak("It works on it.")
    goes(more=[{**one, "state": "done", "lastProgressAt": 5000, "resultPreview": "Fine"}])
    goes(more=[{**one, "state": "progress"}, {**two, "state": "error", "startedAt": 2000, "lastProgressAt": 3000, "error": "Broken"}])
    goes(more=[{**two, "state": "start", "attempt": 2, "startedAt": 6000}])
    result()
    time.sleep(0.2)
    if how == "stopped":
        goes("task_updated", patch={"status": "killed"}, more=[{**two, "state": "error", "attempt": 2}])
    else:
        goes("task_notification", status="completed", more=[{**two, "state": "done", "attempt": 2, "lastProgressAt": 9000, "resultPreview": "Good"}])
    say(type="system", subtype="background_tasks_changed", tasks=[])
    speak("The workflow is over.")
    result()


def aside():
    """A long command, a message meanwhile, and what the daemon asks then."""
    message = begin()
    end(message, [call(0, "l1", "Read", {"file_path": "a"}), call(1, "l2", "Bash", {"command": "sleep 100"})])
    answered("l1", "read")
    more = hear()
    while more["type"] != "user":
        more = hear()
    asked = []
    for known in (False, True):
        line = hear()
        asked.append(line["request"])
        say(type="control_response", response={"subtype": "success", "request_id": line["request_id"], "response": {"backgrounded": known}})
    answered("l2", "Moved to the background.")
    replay(more)
    speak(json.dumps(asked, sort_keys=True) + told(more))
    result()


FORM = {"type": "object", "required": ["name"], "properties": {
    "name": {"type": "string", "title": "Name", "enum": ["One", "Two"]}, "sure": {"type": "boolean", "description": "Are you sure?"}}}


def told(line):
    """What a message says. Images are named by their length."""
    parts = line["message"]["content"]
    return " ".join(it["text"] if it["type"] == "text" else "<%s of %d>" % (it["source"]["media_type"], len(it["source"]["data"])) for it in parts)


def message(line):
    text = told(line)
    first = text.split("\n")[0]
    more = {}
    if first == "brings":
        more = {"skills": ["deploy"], "tools": ["Read", "mcp__docs__find"], "mcp_servers": [{"name": "docs", "status": "connected"}, {"name": "web", "status": "failed", "error": "no"}],
                "plugins": [{"name": "notes", "path": "C:\\x\\cache\\market\\notes\\1"}]}
    if first.startswith("servers "):
        more = {"mcp_servers": [{"name": name, "status": status} for name, status in (it.rsplit(":", 1) for it in first[8:].split(","))]}
    say(type="system", subtype="init", session_id=SESSION, **more)
    if first == "tools":
        tools()
    elif first == "at length":
        at_length()
    elif first.startswith("much "):
        much(int(first[5:]))
    elif first == "ask":
        speak("May I?")
        rules = [{"type": "setMode", "mode": "acceptEdits"},
                 {"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "ls:*"}], "behavior": "allow", "destination": "localSettings"}]
        said = ask("Bash", {"command": "ls"}, permission_suggestions=rules)
        if said:
            speak(json.dumps(said["response"], sort_keys=True))
            result()
    elif first == "question":
        questions = [{"header": "Colour", "question": "Which colour?", "options": [{"label": "Red", "description": "Warm"}, {"label": "Blue"}]},
                     {"question": "Which ones?", "multiSelect": True, "options": [{"label": "A"}, {"label": "B"}]}]
        said = ask("AskUserQuestion", {"questions": questions})
        if said:
            speak(json.dumps(said["response"], sort_keys=True))
            result()
    elif first == "plan":
        said = ask("ExitPlanMode", {"plan": "# Plan\n1. Do it"})
        if said:
            speak(json.dumps(said["response"], sort_keys=True))
            result()
    elif first.startswith("/goal"):
        pursue(first[5:].strip())
    elif first.startswith("flow"):
        flow(first[5:])
    elif first == "aside":
        aside()
    elif first == "form":
        echo(request(subtype="elicitation", mcp_server_name="docs", mode="form", message="Who is it?", requested_schema=FORM))
    elif first == "leave":
        echo(request(subtype="elicitation", mcp_server_name="docs", display_name="Docs", message="May I?", requested_schema={"type": "object", "properties": {}}))
    elif first == "page":
        echo(request(subtype="elicitation", mcp_server_name="docs", mode="url", message="Open it", requested_schema=None))
    elif first == "return":
        said = request(subtype="request_user_dialog", dialog_kind="resume_return", payload={"sessionAgeMinutes": 125.5, "estimatedTokens": 1234567})
        if said and said.get("result") == "compact":
            say(type="system", subtype="compact_boundary")
        echo(said)
    elif first == "picture":
        message = begin()
        end(message, [call(0, "p1", "Read", {"file_path": "a.png"})])
        answered("p1", [{"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": PNG}}])
        result()
    elif first == "withdraw":
        say(type="control_request", request_id="w1", request={"subtype": "can_use_tool", "tool_name": "mcp__a__b", "input": {}})
        time.sleep(0.2)
        say(type="control_cancel_request", request_id="w1")
        say(type="control_request", request_id="w3", request={"subtype": "new_thing"})
        speak(json.dumps(hear(), sort_keys=True))
        result()
    elif first == "retry":
        for attempt in (1, 2):
            say(type="system", subtype="api_retry", attempt=attempt, max_retries=10, retry_delay_ms=500, error="rate_limit", error_status=429)
        speak("Now it works.")
        result()
    elif first == "background":
        background()
        time.sleep(0.4)
        say(type="system", subtype="background_tasks_changed", tasks=[])
        speak("It has ended.")
        result()
    elif first == "serve":
        background()
    elif first == "helps":
        helps()
    elif first == "helps on":
        helps_on()
    elif first == "asks later":
        # What works in the background needs leave, and Claude only waits for it.
        background()
        time.sleep(0.4)
        said = ask("Bash", {"command": "ls"})
        say(type="system", subtype="background_tasks_changed", tasks=[])
        speak(json.dumps(said["response"], sort_keys=True))
        result()
    elif first == "halted":
        # A limit stops what goes on in the background, and Claude is not told until somebody writes.
        background()
        time.sleep(0.4)
        why = "You've hit your 5-hour limit"
        say(type="rate_limit_event", rate_limit_info={"rateLimitType": "five_hour", "status": "rejected", "resetsAt": int(time.time()) + 3})
        say(type="system", subtype="task_notification", task_id="t1", tool_use_id="b1", status="failed", summary="It ended early: " + why, failure={"message": why})
        say(type="system", subtype="background_tasks_changed", tasks=[])
    elif first == "steer":
        speak("Waiting.")
        more = hear()
        while more["type"] != "user":
            more = hear()
        replay(more)
        speak("You said: " + told(more))
        result()
    elif first == "opens":
        message = begin()
        end(message, [call(0, "o1", "Bash", {"command": "git push -q; gh pr create --title \"Don't\" --body-file it.md | tail -1"}),
                      call(1, "o2", "Bash", {"command": "gh pr view 8 --json url -q .url"})])
        answered("o1", "remote: https://github.com/o/r/pull/new/topic\nhttps://github.com/o/r/pull/7")
        answered("o2", "https://github.com/o/r/pull/8")
        speak("Opened.")
        result()
    elif first == "hang":
        speak("Working.")
        while not interrupts(hear()):
            pass
    elif first == "deaf":
        speak("I do not listen.")
        time.sleep(60)
    elif first == "crash":
        speak("Oh no")
        print("out of memory", file=sys.stderr)
        sys.exit(3)
    elif first == "vanish":
        sys.exit(4)
    elif first == "fail":
        result(is_error=True, result="The model is overloaded.")
    elif first == "odd":
        print("this is no JSON", flush=True)
        say(type="new_thing", a=1)
        result(is_error=True, subtype="error_max_turns", terminal_reason="", errors=["[ede_diagnostic] x"])
    elif first == "forget":
        open("forgotten", "w").close()
        speak("I forget everything.")
        result()
    elif first == "/compact":
        say(type="system", subtype="compact_boundary")
        result()
    elif first.startswith("write "):
        _, path, more = first.split(" ", 2)
        with open(path, "w", newline="\n") as file:
            file.write(more + "\n")
        speak("Written.")
        result()
    elif first.startswith("builds "):
        end(begin(), [call(0, "b1", "Bash", {"command": first[7:]})])
        answered("b1", "Finished")
        speak("Built.")
        result()
    elif first.startswith("remove "):
        os.remove(first[7:])
        speak("Removed.")
        result()
    elif first.startswith("long"):
        begin()
        stream(type="content_block_start", index=0, content_block={"type": "text", "text": ""})
        for at in range(int(first.split()[0][4:])):
            stream(type="content_block_delta", index=0, delta={"type": "text_delta", "text": "word %d " % at})
            if text.endswith("slowly"):
                time.sleep(0.01)
        stream(type="content_block_stop", index=0)
        result()
    else:
        speak("You said: " + text)
        result()


def main():
    # Right after the computer has started, everything takes a while.
    time.sleep(float(os.environ.get("STAND_IN_WAITS", 0)))
    if ARGUMENTS[:1] == ["--version"]:
        return print("9.8.7 (Claude Code)")
    if ARGUMENTS[:2] == ["auth", "status"]:
        return print(json.dumps({"loggedIn": True, "email": "someone@example.com", "subscriptionType": "max", "orgId": "o"}))
    if ARGUMENTS in ([], ["auth", "login"], ["login"], ["login", "--device-auth"]) or ARGUMENTS[:2] == ["mcp", "login"]:
        # In a terminal, where the user signs in. It may run in the place of Codex too.
        print("signing in with %s to %s in %s" % (ARGUMENTS, [os.environ.get(it) for it in ("CLAUDE_CONFIG_DIR", "CODEX_HOME")], os.getcwd()))
        return input("and then? ")
    if "--resume" in ARGUMENTS and os.path.exists("forgotten"):
        os.remove("forgotten")
        print("No conversation found with session ID: " + SESSION, file=sys.stderr)
        sys.exit(1)
    if "STAND_IN_NOTES" in os.environ and "--no-session-persistence" not in ARGUMENTS:
        with open("arguments", "a") as file:
            print(json.dumps(ARGUMENTS), file=file)
    while True:
        line = hear()
        if line["type"] == "user":
            message(line)
        elif line["type"] == "control_request":
            request, answer = line["request"]["subtype"], {}
            if request == "initialize":
                if "STAND_IN_BEGINS" in os.environ:
                    with open("begins", "a") as file:
                        print(json.dumps(line["request"], sort_keys=True), file=file)
                models = [{"value": "default", "displayName": "Default"},
                          {"value": "best", "displayName": "Best", "supportsEffort": True, "supportedEffortLevels": ["low", "high"], "supportsFastMode": True},
                          {"value": "claude-opus-4-6", "displayName": "Opus", "supportsThinkingOff": True}]
                answer = {"models": models, "commands": [{"name": "deploy", "description": "Ships it (project)"}, {"name": "review", "description": "Looks (bundled)"}]}
            elif request == "get_usage":
                windows = {"five_hour": {"utilization": 25, "resets_at": "2033-05-18T03:33:20Z"}, "seven_day": {"utilization": 100.0},
                           "other": {"utilization": 1}, "model_scoped": [{"display_name": "Best", "utilization": 50}]}
                answer = {"rate_limits": windows}
            elif request == "get_context_usage":
                categories = [{"id": "system_prompt", "kind": "used", "tokens": 3000}, {"id": "messages", "kind": "used", "tokens": 5},
                              {"id": "mcp_tools", "kind": "used", "tokens": 700}, {"id": "memory_files", "kind": "used", "tokens": 20}]
                answer = {"categories": categories, "isAutoCompactEnabled": True, "autoCompactThreshold": 900000,
                          "mcpTools": [{"name": "mcp__docs__find", "serverName": "docs", "tokens": 200}, {"name": "mcp__docs__read", "serverName": "docs", "tokens": 500}],
                          "memoryFiles": [{"path": os.path.join(os.getcwd(), "CLAUDE.md"), "tokens": 20}]}
            elif interrupts(line):
                continue
            say(type="control_response", response={"subtype": "success", "request_id": line["request_id"], "response": answer})


main()
