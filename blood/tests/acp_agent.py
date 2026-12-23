"""Speaks like agents of the Agent Client Protocol for acp.py: Antigravity, fx, Grok Build, Kiro, and one that is not known
and is started with `mine`. What a message says decides what it does. All it hears goes to a file in the user's folder."""
import json
import os
import sys

WORDS = sys.argv[1:]
HOME = os.environ["USERPROFILE"]
IMAGE = "iVBORw0KGgo="


def which():
    if WORDS[:1] == ["mine"]:
        return "mine"
    if "AGY_CLI_DISABLE_AUTO_UPDATE" in os.environ:
        return "agy"
    if "--agent-engine=v3" in WORDS or WORDS[:1] in (["whoami"], ["chat"], ["logout"]):
        return "kiro"
    return "grok" if "stdio" in WORDS or WORDS == ["models"] else "fx"


KIND = which()


def is_set(name):
    """Whether the test wants this to be so."""
    return os.path.exists(os.path.join(HOME, name))


def note(name, text):
    with open(os.path.join(HOME, name), "a", encoding="utf-8") as file:
        file.write(text + "\n")


def option(id, category, now, values):
    return {"id": id, "category": category, "type": "select", "currentValue": now, "options": [{"value": it, "name": it.title()} for it in values]}


STATE = {"currentModelId": "grok-5", "availableModels": [
    {"modelId": "grok-5", "name": "Grok 5", "_meta": {"totalContextTokens": 1000, "supportsReasoningEffort": True, "reasoningEfforts": [{"value": "high"}, {"value": "low"}]}},
    {"modelId": "grok-4", "name": "Grok 4", "_meta": {"totalContextTokens": 500}}]}


def asked_about_itself():
    """Answers what is asked before any session."""
    if WORDS == ["--version"]:
        if not is_set("mute"):
            print("agent v1.5.0 (abc)" if is_set("old") else "agent v3.4.5 (abc)")
    elif WORDS == ["status", "--json"]:
        backend = os.environ.get("FX_PROVIDER")
        if backend is None:
            print(json.dumps({"modes": [{"id": "ask"}, {"id": "full-access"}], "model": "two", "model_source": "Codex subscription"}) + "\nRun fx login")
        else:
            print(json.dumps({"auth": "oauth" if backend in ("codex", "own") and not is_set("out") else "missing"}))
    elif WORDS == ["models", "--json"]:
        print(json.dumps({"ids": ["one", "two"], "models": [{"id": "one", "name": "One", "efforts": ["low", "high"]}]}))
    elif WORDS == ["models"]:
        print("You are not logged in." if is_set("out") else "Available models:\n* grok-5 (default)\n- grok-4", file=sys.stderr if is_set("out") else sys.stdout)
    elif WORDS[:1] == ["whoami"]:
        print(json.dumps({"account": None} if is_set("out") else {"account": "x", "email": "Me@Example.com"}))
    elif WORDS[:1] == ["chat"]:
        print(json.dumps({"default_model": "auto", "models": [{"model_id": "claude-opus-5.5", "model_name": "Claude Opus 5.5"}, {"model_id": "auto", "model_name": "Auto"}]}))
    elif WORDS == ["logout"]:
        note("out", "")
    else:
        return False
    return True


class Agent:
    def __init__(self):
        self.session, self.at, self.waits, self.memory = None, 100, [], {}
        # Several may be looked at at once, and how often is not always the same.
        works = "CRUCIBLE_THREAD" in os.environ
        self.kept = os.path.join(HOME, "sessions-%s.json" % (KIND if works or is_set("keeps") else os.getpid()))
        self.log = "heard-" + KIND if works else "asked-%s-%d" % (KIND, os.getpid())
        self.settings = {}

    def tell(self, **message):
        sys.stdout.buffer.write((json.dumps({"jsonrpc": "2.0", **message}, ensure_ascii=False) + "\n").encode())
        sys.stdout.buffer.flush()

    def hear(self):
        line = sys.stdin.buffer.readline()
        if not line:
            sys.exit(0)
        message = json.loads(line)
        note(self.log, json.dumps(message, ensure_ascii=False, sort_keys=True))
        return message

    def update(self, what, session=None, about=None, **more):
        params = {"sessionId": session or self.session, "update": {"sessionUpdate": what, **more}}
        if about:
            params["_meta"] = about
        self.tell(method="session/update", params=params)

    def say(self, *texts, **more):
        for it in texts:
            self.update("agent_message_chunk", content={"type": "text", "text": it}, **more)

    def call(self, id, title, kind=None, given=None, **more):
        self.update("tool_call", toolCallId=id, title=title, **({"kind": kind} if kind else {}), **({"rawInput": given} if given is not None else {}), **more)

    def done(self, id, text=None, status="completed", **more):
        if text is not None:
            more["content"] = [{"type": "content", "content": {"type": "text", "text": text}}]
        self.update("tool_call_update", toolCallId=id, status=status, **more)

    def ask(self, method, **params):
        """Asks and waits for the answer, or for a stop if that comes first."""
        self.at += 1
        self.tell(id=self.at, method=method, params={"sessionId": self.session, **params})
        while True:
            message = self.hear()
            if message.get("id") == self.at and "method" not in message:
                return message.get("result", {"error": message.get("error")})
            self.waits.append(message)

    def sessions(self):
        return json.load(open(self.kept, encoding="utf-8")) if os.path.exists(self.kept) else {}

    def keep(self):
        all = self.sessions()
        all[self.session] = self.memory
        with open(self.kept, "w", encoding="utf-8") as file:
            json.dump(all, file)

    # How it begins.

    def hello(self):
        able = {"loadSession": KIND != "fx", "promptCapabilities": {"image": KIND in ("agy", "kiro")}, "mcpCapabilities": {"http": True}, "sessionCapabilities": {}}
        about = {"protocolVersion": 1, "agentInfo": {"name": KIND, "version": "3.4.5"}, "agentCapabilities": able, "authMethods": []}
        if KIND == "agy":
            able["_meta"] = {"antigravity": {"systemPrompt": {"append": True}}}
            able["sessionCapabilities"] = {"resume": {}}
            about["authMethods"] = [{"id": "oauth-personal"}]
        elif KIND == "fx":
            able["_meta"] = {"fx": {"steering": True}}
            able["sessionCapabilities"] = {"resume": {}}
        elif KIND == "grok":
            about["_meta"] = {"modelState": STATE, "availableCommands": [{"name": "always-approve"}, {"name": "review", "description": "Looks at it"}]}
        elif KIND == "kiro":
            able["sessionCapabilities"] = {"fork": {"_meta": {"kiro": {"messageId": True}}}}
            able["_meta"] = {"kiro": {"extensionMethods": ["_kiro/session/compact"]}}
        else:
            able["sessionCapabilities"] = {"list": {}, "delete": {}, "resume": {}}
            able["auth"] = {"logout": {}}
            about["authMethods"] = [{"id": "key", "type": "env_var", "vars": [{"name": "MINE_KEY"}]}] if is_set("keyed") else [
                {"id": "shell", "type": "terminal", "args": ["login"], "env": {"A": "b"}}, {"id": "web", "name": "In the browser"}]
        return about

    def options(self):
        now = self.settings
        if KIND == "agy":
            return [option("model", "model", now.get("model", "flash"), ["flash", "pro"]), option("think", "thought_level", now.get("think", "low"), ["low", "high"]),
                    option("mode", "mode", now.get("mode", "plan"), ["plan", "default", "auto"])]
        if KIND == "fx":
            return [option("provider", "model", now.get("provider", "codex"), ["codex", "own"]), option("model", "model", now.get("model", "one"), ["one", "two"]),
                    option("effort", "thought_level", now.get("effort", "auto"), ["auto", "low", "high"]), option("mode", "mode", now.get("mode", "ask"), ["ask", "auto", "full-access"])]
        if KIND == "kiro":
            all = [option("mode", "mode", "vibe", ["vibe", "spec"]), option("autopilot", None, now.get("autopilot", "on"), ["on", "off"])]
            if "model" in now:
                all += [option("model", "model", now["model"], ["auto", "claude-opus-5.5"]), option("effortLevel", "thought_level", now.get("effortLevel", "high"), ["low", "high"])]
            return all
        if KIND == "grok":
            return [option("reasoning_effort", "thought_level", now.get("reasoning_effort", "high"), ["low", "high"])]
        return [option("m", "model", now.get("m", "a"), ["a", "b"]), option("t", "thought_level", now.get("t", "low"), ["low", "high"])]

    def opened(self, id, session, answers=True):
        self.session = session
        self.memory = self.sessions().get(session, {"said": []})
        self.keep()
        result = {"configOptions": self.options()}
        if answers:
            result["sessionId"] = session
        if KIND == "grok":
            result["models"] = STATE
        self.tell(id=id, result=result)
        self.update("available_commands_update", availableCommands=[{"name": "compact"}, {"name": "init", "description": "Begins"}, {"description": "nameless"}])

    def begins(self, message):
        id, method, params = message["id"], message.get("method"), message.get("params", {})
        locked = KIND == "mine" and is_set("locked") and not is_set("unlocked")
        if method == "initialize":
            self.tell(id=id, result=self.hello())
        elif method == "authenticate":
            if is_set("refuses"):
                self.tell(id=id, error={"code": -32603, "message": "Nobody signed in"})
            else:
                self.keyed = True
                self.tell(id=id, result={})
        elif locked and not getattr(self, "keyed", False):
            self.tell(id=id, error={"code": -32000, "message": "Authentication required"})
        elif method == "session/new":
            count = len(self.sessions()) + 1
            self.opened(id, "%08d-0000-4000-8000-%012d" % (count, count))
        elif method in ("session/resume", "session/load"):
            if params["sessionId"] not in self.sessions():
                self.tell(id=id, error={"code": -32603, "message": "Internal error", "data": {"details": "Session not found: " + params["sessionId"]}})
                return
            self.session = params["sessionId"]
            if method == "session/load":
                self.update("user_message_chunk", content={"type": "text", "text": "long ago"})
                self.say("From before.")
            self.opened(id, params["sessionId"], answers=False)
        elif method == "session/list":
            all = sorted(self.sessions())
            if is_set("no lists"):
                self.tell(id=id, error={"code": -32603, "message": "Not today"})
                return
            after = params.get("cursor")
            part = [{"sessionId": it, "title": "  Session %s " % it[:8], "cwd": params["cwd"], "updatedAt": "2026-05-01T10:00:0%d+00:00" % at} for at, it in enumerate(all)]
            self.tell(id=id, result={"sessions": part[1:] if after else part[:1] + [{"title": "nameless"}], **({} if after or len(all) < 2 else {"nextCursor": "more"})})
        elif method == "session/delete":
            all = self.sessions()
            all.pop(params["sessionId"], None)
            with open(self.kept, "w", encoding="utf-8") as file:
                json.dump(all, file)
            self.tell(id=id, result=None)
        elif method == "logout":
            self.tell(id=id, **({"error": {"code": -32603, "message": "Not today"}} if is_set("stays") else {"result": {}}))
        elif method in ("session/set_config_option", "session/set_model"):
            name = params.get("configId", "model")
            self.settings[name] = params.get("value", params.get("modelId"))
            self.tell(id=id, result={"configOptions": self.options()} if KIND != "kiro" else {})
            if KIND == "kiro":
                self.update("config_option_update", configOptions=self.options())
        elif method == "_kiro/session/compact":
            self.tell(id=id, result={"success": True})
        elif method == "session/prompt":
            self.turn(id, params)
        else:
            self.tell(id=id, error={"code": -32601, "message": "unknown method"})

    # What it does in a turn.

    def turn(self, id, params):
        text = "".join(it.get("text", "") for it in params["prompt"])
        self.prompt, self.also = id, []
        if KIND == "kiro":
            self.update("session_info_update", _meta={"kiro": {"kind": "turn_start"}})
            self.update("session_info_update", _meta={"kiro": {"kind": "user_message_id_assigned", "userMessageId": "u-%d" % id}})
        does = getattr(self, "on_" + text.split()[0].strip("/").lower(), self.on_say) if text.split() else self.on_say
        reason = does(text) or "end_turn"
        if isinstance(reason, dict):
            self.tell(id=id, error=reason)
        else:
            self.update("usage_update", used=70 + id, size=1000, cost={"amount": id / 4, "currency": "USD"})
            usage = {"inputTokens": 10, "outputTokens": 5, "thoughtTokens": 2, "cachedReadTokens": 3}
            for it in [id] + self.also:
                self.tell(id=it, result={"stopReason": reason, "usage": usage})
        self.after(text)

    def on_say(self, text):
        self.memory["said"].append(text)
        self.keep()
        self.update("agent_thought_chunk", content={"type": "text", "text": "Hm, "}, messageId="t")
        self.update("agent_thought_chunk", content={"type": "text", "text": "well."}, messageId="t")
        self.say("You ", "said: ", text, messageId="a")
        self.say("And more.", messageId="b")

    def on_which(self, text):
        self.say("You told me: " + " | ".join(self.memory["said"]))

    def on_tools(self, text):
        here = os.getcwd()
        file = os.path.join(here, "a.txt")
        self.call("r", "Read a.txt", "read", {"path": file}, locations=[{"path": file, "line": 3}])
        self.done("r", "one\ntwo")
        self.call("e", "Edit", "edit", {"path": file}, status="pending")
        self.done("e", None, content=[{"type": "diff", "path": file, "oldText": "one\ntwo\n", "newText": "one\n2\nthree\n"}])
        self.call("n", "Write", "edit", {"path": "b.txt"}, content=[{"type": "diff", "path": os.path.join(here, "b.txt"), "newText": "new\n"}])
        self.done("n")
        self.say("Between.")
        self.call("x", "run", "execute", {"command": "ls -la", "cwd": here})
        self.update("tool_call_update", toolCallId="x", status="in_progress", content=[{"type": "content", "content": {"type": "text", "text": "half"}}])
        self.done("x", "half and half", "failed")
        for at, (kind, given) in enumerate([("search", {"pattern": "x", "path": here}), ("fetch", {"url": "https://example.com"}), ("delete", {"path": file}), ("move", {"from": "a", "to": "b"}),
                                            ("think", {"thought": "x"}), ("other", {"any": 1}), (None, None), ("switch_mode", {})]):
            self.call("k%d" % at, "Does %s" % kind, kind, given)
            self.done("k%d" % at, "done " + str(kind))
        self.update("tool_call_update", toolCallId="p", content=[{"type": "content", "content": {"type": "image", "mimeType": "image/png", "data": IMAGE}}], status="completed", title="Picture")
        self.update("plan", entries=[{"content": "First", "status": "completed"}, {"content": "Second", "status": "in_progress"}, {"content": "Third", "status": "pending"}])
        self.update("plan", entries=[{"content": "First", "status": "completed"}, {"content": "Second", "status": "completed"}])
        self.call("todo", "Todos", "other", {"todos": [{"content": "x"}]})
        self.call("long", "Long", "execute", {"command": "x" * 300})
        self.done("long", "line\n" * 9000)
        self.call("never", "Goes on", "execute", {"command": "sleep"})
        self.own_tools()

    def own_tools(self):
        """What only this agent does in its own way."""
        child = "11111111-0000-4000-8000-000000000001"
        if KIND == "agy":
            self.call("s", "Running start_subagent", "other", {"Role": "Looker", "Prompt": "Look."})
            self.update("tool_call_update", toolCallId="s", rawOutput={"conversation_id": child})
            self.call(child + ":1", "Running view_file", "read", {"AbsolutePath": os.path.join(os.getcwd(), "a.txt")})
            self.done(child + ":1", "seen")
            self.done("s", "all seen")
            self.call("st", "Running update_steps", "other", {"steps": [{"title": "One", "status": "done"}, {"title": "Two", "status": "in_progress"}]})
            self.done("st")
            self.call("c", "Running run_command", "execute", {"CommandLine": "ls", "Cwd": os.getcwd()})
            self.done("c", rawOutput={"combinedOutput": "no such\n", "exitCode": 2})
        elif KIND == "fx":
            self.call("s", "subagent", "other", {"request": {"agent": "looker", "task": "Look."}}, name="subagent")
            self.done("s", '{"ok":true,"result":"All s')
        elif KIND == "grok":
            self.call("s", "spawn_subagent", None, {"description": "Look around", "prompt": "Look.", "subagent_type": "general"})
            self.done("s", rawOutput={"type": "Text", "text": "Subagent started in background.\nsubagent_id: %s\ntype: general" % child})
            self.tell(method="_x.ai/session/update", params={"sessionId": self.session, "update": {
                "sessionUpdate": "subagent_finished", "child_session_id": child, "status": "completed", "output": "35 files\nAgent ID: x"}})
            self.call("m", "use_tool", None, {"tool_name": "pencil__open", "tool_input": {"url": "a"}}, _meta={"x.ai/tool": {"name": "use_tool"}})
            self.done("m", status="failed", rawOutput={"type": "MCP", "output": {"Error": "Page not found"}})
            self.call("b", "Tool", "execute", None, rawOutput={"type": "Bash", "output": [104, 105], "exit_code": 2, "command": "ls"})
        elif KIND == "kiro":
            about = {"kiro": {"kind": "agent-subtask", "agentSubtaskId": child}}
            self.call("s", "Subagent", "other", {"name": "looker", "prompt": "Look."}, _meta=about)
            self.call("i", "Read", "read", {"path": "a.txt"}, _meta={"kiro": {"agentSubtaskId": child}})
            self.done("i", "seen", _meta={"kiro": {"agentSubtaskId": child}})
            self.say("not for you", _meta={"kiro": {"agentSubtaskId": child}})
            self.done("s", rawOutput="all seen", _meta=about)
            self.call("cloud", "Fetch", "other", {}, _meta={"kiro": {"toolId": "fetch_cloud_config"}})

    CHOICES = [{"optionId": "yes", "name": "Yes", "kind": "allow_once"}, {"optionId": "ever", "name": "Always", "kind": "allow_always"}, {"optionId": "no", "name": "No", "kind": "reject_once"}]

    def permitted(self, id, title, kind, given, options=CHOICES, **more):
        self.call(id, title, kind, given, status="pending")
        answer = self.ask("session/request_permission", toolCall={"toolCallId": id, "title": title, "kind": kind, "rawInput": given, **more}, options=options)
        self.stopped = answer.get("outcome", {}).get("outcome") == "cancelled"
        fine = answer.get("outcome", {}).get("optionId") in ("yes", "ever")
        self.done(id, "went" if fine else "refused", "completed" if fine else "failed")
        self.say("It is %s." % answer.get("outcome", {}).get("optionId", "cancelled"))

    def on_ask(self, text):
        """`ask`, `ask edit` for a file in the folder and `ask outside` for another one."""
        what = text.split()[1:]
        if what[:1] == ["edit"]:
            self.permitted("q", "Write a.txt", "edit", {"path": os.path.join(os.getcwd(), "a.txt")})
        elif what[:1] == ["outside"]:
            self.permitted("q", "Write out.txt", "edit", {"path": os.path.join(os.path.dirname(os.getcwd()), "out.txt")})
        elif what[:1] == ["further"]:
            self.permitted("q", "Go further", "execute", {"command": "x"}, [{"optionId": "ever", "name": "Always", "kind": "allow_always"}, {"optionId": "no", "name": "No", "kind": "reject_once"}])
        else:
            self.permitted("q", "Run it", "execute", {"command": "rm x"})
        return "cancelled" if self.stopped and any(it.get("method") == "session/cancel" for it in self.waits) else None

    def on_form(self, text):
        answer = self.ask("elicitation/create", mode="form", message="Who are you?", requestedSchema={"type": "object", "required": ["name"], "properties": {
            "name": {"type": "string", "title": "Name"}, "kind": {"type": "string", "enum": ["a", "b"]}, "sure": {"type": "boolean"}}})
        self.say(json.dumps(answer, sort_keys=True))

    def on_question(self, text):
        if KIND == "grok":
            answer = self.ask("_x.ai/ask_user_question", toolCallId="q", questions=[
                {"question": "One?", "multiSelect": False, "options": [{"label": "A", "description": "first"}, {"label": "B"}]}, {"question": "More?", "multiSelect": True, "options": [{"label": "C"}]}])
        else:
            answer = self.ask("fs/read_text_file", path="x")
        self.say(json.dumps(answer, sort_keys=True))

    def on_plan(self, text):
        answer = self.ask("x.ai/exit_plan_mode", toolCallId="p", planContent="# Plan") if KIND == "grok" else {}
        self.say(json.dumps(answer, sort_keys=True))

    def on_hang(self, text):
        self.call("h", "Sleeps", "execute", {"command": "sleep"})
        self.say("Working.")
        while True:
            message = self.waits.pop(0) if self.waits else self.hear()
            if message.get("method") == "session/cancel":
                self.done("h", "gone", "failed")
                return "cancelled"
            if "id" in message and "method" in message:
                self.also.append(message["id"]) if message["method"] == "session/prompt" else self.tell(id=message["id"], error={"code": -32603, "message": "no"})

    def on_steer(self, text):
        self.say("Waiting.")
        while True:
            message = self.hear()
            method, params = message.get("method"), message.get("params", {})
            if method == "session/cancel":
                return "cancelled"
            if method == "session/prompt":
                self.also.append(message["id"])
                self.say("Read: " + params["prompt"][0]["text"])
                return
            if method == "_x.ai/interject":
                self.tell(id=message["id"], result={"result": {"status": "queued"}})
                self.say("Read: " + params["text"])
                return
            if method == "_session/steer":
                self.tell(id=message["id"], result={"messageId": "m1"})
                self.update("session_info_update", _meta={"kiro": {"kind": "steering_injected", "messageId": "m1"}})
                self.say("Read: " + params["message"], "[STEERING steer-1: for", " a window]")
                return

    def on_background(self, text):
        self.call("bg", "run", "execute", {"variant": "Bash", "command": "sleep 9"})
        self.done("bg", rawOutput={"type": "BackgroundTaskStarted", "task_id": "t1"} if KIND == "grok" else {})
        self.say("It runs.")

    def after(self, text):
        """What goes on after the turn."""
        if text == "background" and KIND == "grok":
            self.tell(method="_x.ai/task_completed", params={"sessionId": self.session, "update": {"task_snapshot": {"task_id": "t1", "exit_code": 0, "output": "done"}}})
            own = {"promptId": "task-completed-1"}
            self.update("agent_message_chunk", about=own, content={"type": "text", "text": "It ended."})
            self.update("turn_completed", prompt_id="task-completed-1", stop_reason="end_turn", usage={"inputTokens": 4, "outputTokens": 1})
        elif text == "background" and KIND == "agy":
            self.say("By the way.")
            self.update("usage_update", used=99, size=1000)

    def on_forget(self, text):
        with open(self.kept, "w", encoding="utf-8") as file:
            file.write("{}")
        self.say("Gone.")

    def on_limit(self, text):
        return {"code": -32603, "message": "Internal error", "data": {"message": "You reached your limit"}}

    def on_bad(self, text):
        return {"code": -32603}

    def on_refuse(self, text):
        return "refusal"

    def on_full(self, text):
        self.say("So m")
        return "max_tokens"

    def on_steps(self, text):
        return "max_turn_requests"

    def on_compact(self, text):
        self.say("Shorter now.")

    def on_crash(self, text):
        self.say("Oh")
        sys.stderr.write("it broke\n")
        sys.stderr.flush()
        os._exit(3)

    def on_vanish(self, text):
        os._exit(0)

    def on_odd(self, text):
        sys.stdout.write("no json\n\n[]\n3\n")
        sys.stdout.flush()
        self.update("something_new", x=1)
        self.tell(method="session/update", params={"sessionId": "another", "update": {"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "lost"}}})
        self.tell(id=77, method="fs/write_text_file", params={"sessionId": self.session})
        self.say("Still here.")


def main():
    if asked_about_itself():
        return
    agent = Agent()
    note(agent.log, json.dumps({"words": WORDS, "own": sorted(it for it in ("AGY_CLI_DISABLE_AUTO_UPDATE", "MINE_KEY", "A") if it in os.environ)}))
    if is_set("silent"):
        while True:
            agent.hear()
    while True:
        message = agent.waits.pop(0) if agent.waits else agent.hear()
        if "id" in message and "method" in message:
            agent.begins(message)


if __name__ == "__main__":
    main()
