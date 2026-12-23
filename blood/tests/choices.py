"""Has the daemon in Rust and the one in Blood keep what the user chose for texts, models and teams, and compares it.

    python choices.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe, codex.exe and op.exe> <folder of its own>

Windows only, takes a few seconds, and ends with 1 if something differs. The agents and the services that write are
stand-ins: scripts and a server here.
"""
import http.server
import json
import os
import re
import sys
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(source, "agent.py", "exec"), space)
ROOT, P, thread = space["ROOT"], space["P"], space["thread"]
HEARD = []


class Server(http.server.BaseHTTPRequestHandler):
    """Two services in one: below `/v1` as OpenAI has it, below `/a` as Anthropic does."""

    def answer(self, body=""):
        HEARD.append((self.command, self.path, self.headers.get("Authorization"), self.headers.get("x-api-key"), self.headers.get("anthropic-version"),
                      self.headers.get("Content-Type"), body and json.dumps(json.loads(body), sort_keys=True)))
        said, status = self.said(body), 200
        if isinstance(said, int):
            said, status = {"error": {"message": " No. "}} if said != 500 else "broken", said
        data = said.encode() if isinstance(said, str) else json.dumps(said).encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def said(self, body):
        if self.path == "/v1/models":
            if self.headers.get("Authorization") == "Bearer bad":
                return 401
            return {"data": [{"id": "small"}, {"id": "large", "name": " The large one "}, {"id": " "}, {"id": "small"}, {"name": "x"}, {"id": "a", "display_name": 1, "name": "A"}]}
        if self.path == "/a/models?limit=1000":
            return {"data": [{"id": "b-mini", "display_name": "B"}], "has_more": True, "last_id": "b-mini"}
        if self.path == "/a/models?limit=1000&after_id=b-mini":
            return {"data": [{"id": "a-1", "display_name": "A"}], "has_more": True, "last_id": "a b"}
        if self.path == "/v1/chat/completions":
            model = json.loads(body)["model"]
            return {"small": {"choices": [{"message": {"content": " OK "}, "finish_reason": "stop"}]}, "large": {"choices": [{"message": {"content": "O"}, "finish_reason": "length"}]},
                    "empty": {"choices": [{"message": {"content": " "}}]}, "none": {}, "busy": 429, "broken": 500}.get(model, 404)
        if self.path == "/a/messages":
            model = json.loads(body)["model"]
            return {"a-1": {"content": [{"type": "thinking"}, {"type": "text", "text": "OK"}]}, "cut": {"content": [], "stop_reason": "max_tokens"}}.get(model, 403)
        return {"/list/models": [1], "/odd/models": "no", "/less/models": {}, "/more/models": {"data": []}}.get(self.path, 404)

    def do_GET(self):
        self.answer()

    def do_POST(self):
        self.answer(self.rfile.read(int(self.headers["Content-Length"])).decode())

    def log_message(self, *_):
        pass


def prepare(d):
    """With both agents signed in, and one thing in the password manager."""
    home = d.space["ENVIRONMENT"]["HOME"]
    os.makedirs(os.path.join(home, ".codex"))
    with open(os.path.join(home, ".codex", "auth.json"), "w", encoding="utf-8") as file:
        json.dump({"type": "chatgpt", "email": "someone@example.com", "planType": "prolite"}, file)
    secrets = os.path.join(ROOT, d.name, "secrets.json")
    with open(secrets, "w", encoding="utf-8") as file:
        json.dump({"my.1password.com": {"op://a/b/key": " k1\n", "op://a/b/bad": "k\nk"}}, file)
    hidden = {"CODEX_HOME", "OLLAMA_HOST"}
    environment = {key: value for key, value in d.space["ENVIRONMENT"].items() if key.upper() not in hidden and not key.upper().startswith("OPENAI_")}
    environment.update(STAND_IN_CLAUDE=os.path.join(HERE, "writing_claude.py"), STAND_IN_CODEX=os.path.join(HERE, "writing_codex.py"),
                       STAND_IN_OP=os.path.join(HERE, "op.py"), STAND_IN_SECRETS=secrets, OLLAMA_HOST="127.0.0.1:1")
    d.space["ENVIRONMENT"] = environment
    d.heard = []


def ask(d, call, silent=False, **more):
    d.at += 1
    d.client.send({"id": 100000 + d.at, "call": call, **more})
    while (answer := d.client.next()).get("id") != 100000 + d.at:
        pass
    answer.pop("id")
    if not silent:
        d.heard.append((json.dumps([call, more], ensure_ascii=False), answer))
    return answer


def guides(d):
    """Those that were written before, and who may not have one written."""
    os.makedirs(os.path.join(d.data, "guides"), exist_ok=True)
    stop = {"title": "One", "attention": {"kind": "taste", "note": "x"}, "excerpts": [{"path": "a", "from": 1, "to": 2}], "files": [{"path": "b"}], "notes": [{"path": "a", "line": 1, "title": "t"}]}
    for name, text in (("7", json.dumps({"head": "a1", "at": 5, "stops": [stop, {}]})), ("8", "{}"), ("_41", json.dumps({"head": "a2", "at": 6, "writer": {"account": "claude", "model": "best"}, "stops": []}))):
        with open(os.path.join(d.data, "guides", "https_3a_2f_2fgit.example_2f%s.json" % name), "w", encoding="utf-8") as file:
            file.write(text)
    for name in ("7", "8", "9", "A", "a"):
        ask(d, "guide", url="https://git.example/" + name)
    ask(d, "write_guide", project=P, number=7)
    ask(d, "write_guide", project="nothing", number=7)
    d.run(command="add_project", id=P, name="Guided", root=d.work)
    ask(d, "write_guide", project=P, number=7)


def story(d, port):
    prepare(d)
    url = "http://127.0.0.1:%d" % port
    d.begin()
    ask(d, "check_accounts", silent=True)
    for at in (1, 2):
        d.run(command="create_thread", id=thread(at), project=None, account="claude", workdir="")

    def status():
        answer = ask(d, "status", silent=True)
        d.heard.append(("status", {key: answer["ok"][key] for key in ("agents_paused", "tasks_at_once", "held")}))

    def all_of_it():
        status()
        for call in ("writing", "model_classes", "account_tasks", "tasks", "team_templates"):
            ask(d, call)

    all_of_it()
    for most in (4, 5, 0, 12):
        ask(d, "tasks_at_once", most=most)
        status()
    for account, more in (("codex", {"most": 2}), ("codex", {"most": 5}), ("claude", {"most": 1}), ("none", {"most": 1}), ("claude", {}), ("codex", {"most": None}), ("codex", {"most": 8})):
        ask(d, "account_tasks_at_once", account=account, **more)
    for paused in (True, True, False, True):
        ask(d, "pause_agents", paused=paused)
        status()
    for at, on in ((2, True), (1, True), (1, True), (3, True), (2, False)):
        ask(d, "advised", thread=thread(at), on=on)

    def template(name, project=None, **more):
        return {"name": name, "project": project, "base": "balanced", "workers": ["cheap", "medium", "strong", "local"], **more}

    ask(d, "save_team_template", template=template(" "))
    ask(d, "save_team_template", template=template(" careful ", advisor_elsewhere=True))
    ask(d, "save_team_template", template=template("careful", P, base="thorough"))
    ask(d, "save_team_template", template=template("careful"))
    ask(d, "save_team_template", template=template("quick", base="frugal"))
    for at, more in ((1, {"team": "frugal"}), (2, {"team": "thorough", "template": "careful"}), (2, {"template": "nothing"}), (1, {"template": "quick"}), (2, {}), (2, {"template": "careful"}), (3, {"team": "balanced"})):
        ask(d, "team", thread=thread(at), **more)
    ask(d, "remove_team_template", name="careful")
    ask(d, "tasks")
    ask(d, "remove_team_template", name="careful", project=P)
    ask(d, "remove_team_template", name="nothing")
    ask(d, "tasks")

    for model, more in (("gpt-luna", {"class": "strong"}), ("best", {"class": "cheap"}), ("gpt-best", {"class": "cheap"}), ("gpt-luna", {})):
        ask(d, "model_class", account="codex" if "gpt" in model else "claude", model=model, **more)
        ask(d, "writing")

    def writing(**more):
        ask(d, "set_writing", writing=more)

    def chosen(account, model, effort=None, **more):
        return {"account": account, "model": model, **({"effort": effort} if effort else {}), **more}

    writing()
    writing(writer=chosen("claude", "best", "high"), titles="Short", style="conventional", naming="kind", later=1)
    writing(writer=chosen("claude", "best", "huge"), forge_writer=chosen("codex", "gpt-luna", "high"), style="haiku", naming="shout", prefix="", templates=False)
    writing(writer=chosen("nobody", "best", "high"), guide_writer=chosen("codex", "gpt-luna", "low", extras={"speed": "fast"}), guides=True, guide_words="x")
    own = {"writer": chosen("codex", "gpt-best", "medium"), "forge_writer": None, "style": "own", "style_words": "y", "naming": "own", "naming_words": "z", "templates": False,
           "guide_writer": chosen("claude", "claude-haiku-5-5", "high"), "prefix": "", "titles": "w", "guide_words": "v"}
    other = {"guide_writer": None, "style": "haiku", "naming": "shout"}
    writing(forge_writer=chosen("claude", "best"), guide_writer=chosen("claude", "best"), projects={P: own, thread(3): other, thread(4): {}})
    ask(d, "writing")
    guides(d)

    def keep(**more):
        return ask(d, "keep_generator", generator=more)

    for bad in ("", "api.openai.com", "https://", "https://a:b@c.org", "http://a?b", "http://a b", "http://a#b", "ftp://a"):
        keep(url=bad)
    keep(url=url + "/v1", key="a\nHost: b")
    keep(url=url + "/v1", key_from={"store": "work", "path": "a/b"})
    keep(url=url + "/v1", key_from={"store": "work", "path": "op://a/b/key"})
    keep(url=url + "/v1", key="bad")
    for path in ("/list", "/odd", "/less", "/gone", "/more"):
        keep(url=url + path, name=" Bare " if path == "/less" else "")
    keep(url="http://127.0.0.1:1/v1")
    keep(url=" %s/v1// " % url, key=" k3y ", name=" Mine ", kind="open_ai")
    keep(url=url + "/a", key="k4y", kind="anthropic")
    keep(id="openai-compatible-2", url=url + "/v1", name="Again")
    keep(id="openai-compatible-2", url=url + "/v1/", name="Again", off=True)
    keep(id="openai-compatible-2", url=url.replace("127.0.0.1", "localhost") + "/v1", name="Elsewhere")
    ask(d, "secret_stores", change={"Keep": {"id": "", "name": "Work", "account": "my.1password.com"}})
    keep(url=url + "/v1", name="Safe", key="k", key_from={"store": "work", "path": "op://a/b/key"})
    keep(url=url + "/v1", name="Unsafe", key_from={"store": "work", "path": "op://a/b/bad"})
    keep(url=url + "/v1", name="Lost", key_from={"store": "work", "path": "op://a/b/gone"})
    for id, model in (("openai-compatible-2", "small"), ("openai-compatible-2", "large"), ("openai-compatible-2", "empty"), ("openai-compatible-2", "none"), ("openai-compatible-2", "busy"), ("openai-compatible-2", "broken"),
                      ("openai-compatible-2", "gone"), ("anthropic", "a-1"), ("anthropic", "cut"), ("anthropic", "gone"), ("nothing", "small"), ("openai-compatible-3", "small")):
        ask(d, "try_generator", generator=id, model=model)
    ask(d, "look_at_generator", generator="anthropic")
    ask(d, "look_at_generator", generator="nothing")
    writing(writer=chosen("openai-compatible-2", "small", "low"), forge_writer=chosen("anthropic", "gone", "low"))
    ask(d, "switch_generator", generator="openai-compatible-2", on=False)
    ask(d, "switch_generator", generator="nothing", on=False)
    ask(d, "model_classes")
    d.end()
    d.begin()
    ask(d, "check_accounts", silent=True)
    all_of_it()
    ask(d, "switch_generator", generator="openai-compatible-2", on=True)
    ask(d, "secret_stores", change={"Remove": "work"})
    ask(d, "writing")
    ask(d, "try_generator", generator="openai-compatible-3", model="small")
    ask(d, "remove_generator", generator="openai-compatible-3")
    ask(d, "remove_generator", generator="openai-compatible")
    ask(d, "remove_generator", generator="nothing")
    setup = {"off": True}
    ask(d, "set_up_account", silent=True, account="codex", setup=setup)
    writing()
    ask(d, "set_up_account", silent=True, account="claude", setup=setup)
    writing(guides=True)
    ask(d, "write_guide", project=P, number=7)
    ask(d, "pause_agents", paused=False)
    d.end()
    for name in ("writing.json", "model-classes.json", "tasks-at-once.json", "tasks-per-account.json", "advised.json", "teams.json", "team-templates.json", "generators.json", "agents-paused.json"):
        with open(os.path.join(d.data, name), encoding="utf-8") as file:
            d.heard.append((name, json.load(file)))


def even(it):
    """What means the same looks the same: a model that says what is usual, and why something could not be read."""
    if isinstance(it, dict):
        return {key: even(value) for key, value in it.items() if value is not False or key not in ("blind", "steady", "custom")}
    if isinstance(it, (list, tuple)):
        return [even(value) for value in it]
    return re.sub(r"(cannot be read|malformed control message): .*", r"\1", it) if isinstance(it, str) else it


def compare(tell, what):
    """Lets both tell their story, writes both down and says what differs."""
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    wrong, told = [], []
    for name, program in (("rust", space["RUST"]), ("blood", space["BLOOD"])):
        d = space["Daemon"](name, program)
        HEARD.clear()
        try:
            tell(d)
        except Exception as error:
            wrong.append("%s: %s: %s" % (name, type(error).__name__, error))
            d.process.kill()
        told.append([json.dumps(even(it), ensure_ascii=False, sort_keys=True) for it in d.heard] + what(d))
        with open(os.path.join(ROOT, name + ".txt"), "w", encoding="utf-8") as file:
            file.write("\n".join(told[-1]) + "\n")
    differs = [at for at, (one, other) in enumerate(zip(*told)) if one != other]
    print("\n".join(wrong) or "both told the whole story")
    print("%d and %d things were said, %s" % (len(told[0]), len(told[1]), "%d differ, first %d" % (len(differs), differs[0]) if differs else "all the same"))
    sys.exit(1 if wrong or differs or len(told[0]) != len(told[1]) else 0)


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    compare(lambda d: story(d, server.server_port), lambda d: ["asked " + re.sub(r"localhost|127\.0\.0\.1", "here", str(it)) for it in HEARD])


if __name__ == "__main__":
    main()
