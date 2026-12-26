"""Lets both daemons look after MCP servers, the sign-ins to them, skills and plugins, and compares what they say and do.

    python mcp.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe and codex.exe> <folder of its own>

Windows only, takes about half a minute, and ends with 1 if something differs. The server that signs people in is part of
this script and listens on this computer only. Nobody else is asked anything.
"""
import base64
import hashlib
import http.server
import json
import os
import re
import threading
import time
import urllib.parse

HERE = os.path.dirname(os.path.abspath(__file__))
base = {"__name__": "tools", "__file__": os.path.join(HERE, "tools.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "tools.py", "exec"), base)
P, number = base["P"], base["number"]


class Desk:
    """An MCP server that signs people in by itself, and some that do not."""

    def __init__(self):
        self.seen, self.tokens, self.closed, self.basic, self.whole = [], [], False, False, False
        desk = self

        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def any(self):
                body = self.rfile.read(int(self.headers.get("content-length") or 0)).decode()
                status, answer, more = desk.answer(self.path, body)
                more = dict(more)
                desk.seen.append((self.command + " " + self.path, body, self.headers.get("authorization"), self.headers.get("content-type")))
                data = answer if isinstance(answer, bytes) else json.dumps(answer).encode()
                self.send_response(status)
                for name, value in more.items():
                    self.send_header(name, value)
                self.send_header("content-length", str(len(data)))
                self.end_headers()
                if self.command != "HEAD":
                    self.wfile.write(data)

            do_GET = do_POST = do_HEAD = any

            def log_message(self, *_):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.daemon_threads = True
        self.place = "http://127.0.0.1:%d" % self.server.server_port
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def about(self, name, **more):
        said = {"issuer": "%s/%s" % (self.place, name), "authorization_endpoint": self.place + "/yes", "token_endpoint": self.place + "/token",
                "token_endpoint_auth_methods_supported": ["none", "client_secret_basic" if self.basic else "client_secret_post"]}
        if not self.closed:
            said["registration_endpoint"] = self.place + "/register"
        return {**said, **more}

    def answer(self, path, body):
        place = self.place
        found = {
            "/.well-known/oauth-protected-resource/mcp": lambda: {"resource": place + "/mcp", "authorization_servers": [place + "/auth"], "scopes_supported": ["read", "write"]},
            "/.well-known/oauth-authorization-server/auth": lambda: self.about("auth"),
            # Says so only to those who ask it itself.
            "/meta/challenged": lambda: {"resource": place + "/challenged/", "authorization_servers": [place + "/open"]},
            "/.well-known/openid-configuration/open": lambda: self.about("open", scopes_supported=["x"], token_endpoint_auth_methods_supported=None),
            # Speaks of another one, or lets somebody else sign people in for it.
            "/.well-known/oauth-protected-resource/other": lambda: {"resource": "https://example.com/mcp", "authorization_servers": [place + "/auth"]},
            "/.well-known/oauth-protected-resource/fake": lambda: {"authorization_servers": [place + "/fake"]},
            "/.well-known/oauth-authorization-server/fake": lambda: self.about("auth"),
            "/.well-known/oauth-protected-resource/unsafe": lambda: {"authorization_servers": ["http://example.com/auth"]},
            "/.well-known/oauth-protected-resource/later": lambda: {"authorization_servers": [place + "/later"]},
            "/later/.well-known/openid-configuration": lambda: self.about("later", authorization_endpoint=place + "/yes?a=b"),
            "/.well-known/oauth-protected-resource/large": lambda: {"x": "y" * 300000, "authorization_servers": [place + "/auth"]},
        }.get(path)
        if self.whole and path == "/.well-known/oauth-protected-resource":
            return 200, {"resource": place, "authorization_servers": [place + "/auth"]}, {}
        if found:
            return 200, found(), {}
        if path == "/challenged":
            return 401, {}, {"www-authenticate": 'Bearer realm="a", resource_metadata="%s/meta/challenged"' % place}
        if path == "/register":
            return 201, {"client_id": "crucible-1", "client_secret": ""}, {}
        if path == "/token":
            status, said = self.tokens.pop(0) if self.tokens else (400, {"error": "invalid_grant"})
            return status, said, {}
        return 404, {}, {}


def token(name, lasts):
    return 200, {"access_token": name, "refresh_token": name + "-again", "expires_in": lasts}


class Daemon(base["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.desk = Desk()
        environment = {key: value for key, value in self.space["ENVIRONMENT"].items() if key.upper() not in ("CODEX_HOME", "FX_HOME", "NOWHERE")}
        environment.update(STAND_IN_CODEX=os.path.join(HERE, "codex_server.py"), GIVEN="from outside", STAND_IN_BEGINS="1")
        self.space["ENVIRONMENT"] = environment
        self.home = environment["HOME"]

    def write(self, *path, said):
        path = os.path.join(*path)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as file:
            file.write(said)

    def set(self, name, **more):
        return self.asked("set_up_mcp", server={"name": name, **more})

    def seen(self, why):
        """What the server was asked. Several are asked at the same time."""
        said = [json.dumps(self.bare(it)) for it in self.desk.seen]
        self.desk.seen.clear()
        self.note("the server was asked " + why, sorted(set(said)))

    def bare(self, it):
        if isinstance(it, (list, tuple)):
            return [self.bare(one) for one in it]
        if not isinstance(it, str):
            return it
        # Whatever is made by chance.
        it = re.sub(r"(state|code_challenge|code_verifier)=[^&\"]+", r"\1=chance", it)
        return re.sub(r"http(%3A%2F%2F|://)127\.0\.0\.1(%3A|:)\d+(%2F|/)callback", "<back>", it)

    def even(self, it, key=""):
        it = super().even(it, key)
        if isinstance(it, str):
            for port in (str(self.desk.server.server_port),):
                it = self.bare(it).replace("127.0.0.1:" + port, "<server>").replace("127.0.0.1%3A" + port, "<server>")
            for home in (self.home, json.dumps(self.home)[1:-1], self.home.replace("\\", "/")):
                it = it.replace(home, "<home>")
        return it

    def page(self, name, **more):
        said = self.asked("mcp_sign_in", name=name, project=None, **more)
        return said.get("ok", {}).get("url", "")

    def servers(self, at, skip=0):
        """What the last session of a thread was started with."""
        with open(os.path.join(self.folder(at), "arguments")) as file:
            arguments = json.loads(file.read().strip().split("\n")[-1])
        self.heard.append(("arguments", base["base"]["plain"](arguments)))


def back(page, code):
    asked = dict(urllib.parse.parse_qsl(page.split("?", 1)[1]))
    return "%s?%s&state=%s" % (asked["redirect_uri"], code, urllib.parse.quote(asked["state"])), asked


def files(d):
    docs = {"command": "npx", "args": ["-y", "docs"], "env": {"KEY": "s3cret", "HOST": "${HOST}"}}
    shop = d.home.replace("\\", "/") + "/shop"
    d.write(d.home, ".claude.json", said=json.dumps({"mcpServers": {"docs": docs, "web": {"type": "http", "url": "https://a.example", "headers": {"X": "Bearer ${env:A}", "Y": "${A:-b}"}}, "odd": 5, "none": {}},
                                                     "projects": {shop: {"mcpServers": {"old": {"type": "sse", "url": "https://a.example"}}}, "D:\\x": {}}}))
    d.write(d.home, ".kiro", "settings", "mcp.json", said=json.dumps({"mcpServers": {"docs": {**docs, "disabled": True, "timeout": 5}}}))
    d.write(d.home, ".gemini", "antigravity", "mcp_config.json", said=json.dumps({"mcpServers": {"b": {"serverUrl": "https://b.example", "enabled": False, "z": 1, "a": 2}}}))
    d.write(d.home, ".fx", "mcp.json", said="{ broken")
    d.write(d.home, ".codex", "config.toml", said="""
model = "gpt" # the usual one
[mcp_servers.web]
url = "https://mcp.example.com"
bearer_token_env_var = "WEB_TOKEN"
http_headers = { "X-Team" = "blue", 'X-Self' = "${SELF}" }
env_http_headers = { "X-Who" = "WHO" }
[mcp_servers.local]
command = 'C:\\local-mcp'
args = [
  "a", # one
  "b\\u00e9",
]
env_vars = ["PATH_TO", "SET"]
env.SET = "x"
enabled = false
startup_timeout_sec = 20
[mcp_servers."with.dot"]
command = "dotted"
[[other]]
a = 1
""")
    for path, said in ((".claude/skills/notes", "---\nname: notes\ndescription: Writes notes\n---\nx"), (".claude/skills/plain", "nothing"), (".codex/skills/spec", "---\nname: spec\ndescription: Writes a spec\n---\n"),
                       (".agents/skills/shared", "---\nname: shared\ndescription: For all\n---\n"), (".codex/skills/.system/inner", "---\nname: inner\ndescription: x\n---\n")):
        d.write(d.home, *path.split("/"), "SKILL.md", said=said)
    for path in (".claude/skills/here", ".agents/skills/there"):
        d.write(d.work, *path.split("/"), "SKILL.md", said="---\nname: %s\ndescription: Only here\n---\n" % path.split("/")[-1])


def setups(d):
    d.asked("mcp_setups")
    d.asked("mcp_found")
    d.set("docs", command="docs-mcp", args=["--fast", "a b"], env=[["KEY", "k1"], ["GIVEN", "${GIVEN}/${env:given}/${NOWHERE:-x}"]], secrets=["KEY"])
    d.set("docs", command="docs-mcp", args=[], env=[["KEY", ""], ["GIVEN", "${GIVEN}"]], secrets=["KEY"])
    d.set("mine", project=P, command="mine-mcp")
    d.set("mine", command="for-all")
    d.set("lacks", command="x", env=[["A", "${NOWHERE}"]])
    d.set("quiet", command="x", off=True)
    d.set("sent", url="https://127.0.0.1:1/mcp", token="t0", headers=[["X", "${GIVEN}"]])
    for more in ({"name": "my docs", "command": "x"}, {"name": "crucible", "command": "x"}, {"name": "", "command": "x"}, {"name": "a", "command": " "}, {"name": "a"}, {"name": "a", "url": "ftp://a"},
                 {"name": "a", "url": "https://a", "command": "x"}, {"name": "a", "command": "x", "env": [["A=B", "c"]]}, {"name": "a", "url": "https://a", "headers": [["A:", "c"]]},
                 {"name": "a", "url": "https://a", "headers": [["", "c"]]}, {"name": "a", "url": "https://a", "client": {"id": " "}}):
        d.set(**more)
    d.asked("mcp_setups")
    d.asked("remove_mcp", name="none", project=None)


def signs(d):
    desk, place = d.desk, d.desk.place
    for name in ("mcp", "challenged", "other", "fake", "unsafe", "later", "large", "plain"):
        d.set(name, url="%s/%s" % (place, name))
    d.set("gone", url="http://127.0.0.1:1/mcp")
    d.asked("mcp_states", fresh=False)
    d.seen("at first")
    d.asked("mcp_states", fresh=False)
    d.seen("again")
    d.asked("mcp_states", fresh=True)
    desk.seen.clear()
    for name in ("none", "docs", "plain", "fake", "sent"):
        d.page(name)
    d.asked("mcp_signed_in", name="mcp", project=None, address="http://127.0.0.1/x")
    d.asked("mcp_signed_in", name="docs", project=None, address="x")
    d.asked("mcp_sign_out", name="none", project=None)
    d.page("later")
    page = d.page("mcp")
    d.seen("for a page")
    address, asked = back(page, "code=c0de")
    for wrong in (address.replace("state=", "state=x"), address.replace("/callback", "/x"), "nothing", back(page, "error=access_denied")[0], back(page, "error=other")[0], back(page, "none=1")[0]):
        d.asked("mcp_signed_in", name="mcp", project=None, address=wrong)
        d.heard[-1] = ("another address", d.heard[-1][1])
    desk.tokens = [token("t1", 60), token("t2", 3600)]
    d.asked("mcp_signed_in", name="mcp", project=None, address="  " + address.replace("http://", "") + " ")
    d.heard[-1] = ("the address", d.heard[-1][1])
    sent = dict(urllib.parse.parse_qsl(next(it[1] for it in desk.seen if "authorization_code" in it[1])))
    fits = base64.urlsafe_b64encode(hashlib.sha256(sent["code_verifier"].encode()).digest()).decode().rstrip("=") == asked["code_challenge"]
    d.note("the verifier fits", [fits, len(asked["state"]) >= 40, 20000 <= int(re.search(r":(\d+)/", asked["redirect_uri"])[1]) < 60000])
    d.seen("for a token")
    d.asked("mcp_signed_in", name="mcp", project=None, address=address)
    d.heard[-1] = ("the address again", d.heard[-1][1])
    d.asked("mcp_states", fresh=False)
    with open(os.path.join(d.data, "mcp-servers.json"), encoding="utf-8") as file:
        d.note("what is kept", json.load(file))


def clients(d):
    """A client of the user's own."""
    desk, place = d.desk, d.desk.place
    desk.closed = True
    d.asked("mcp_states", fresh=True)
    desk.seen.clear()
    d.page("challenged")
    own = {"id": "mine", "secret": "s3cret"}
    d.set("challenged", url=place + "/challenged", client=own)
    d.set("challenged", url=place + "/challenged", client={"id": "mine", "kept": True})
    for more in ({"issuer": "https://login.example.com"}, {"tokens": place + "/elsewhere"}, {"tokens": place + "/token", "issuer": place + "/open/"}):
        d.set("challenged", url=place + "/challenged", client={"id": "mine", "kept": True, **more})
        page = d.page("challenged")
    desk.tokens = [(401, {"error": "invalid_client"}), (500, {}), (200, {"access_token": "a b"}), (200, {"access_token": "t3"})]
    for _ in range(4):
        address = back(page, "code=a%2Bb%20c")[0]
        d.asked("mcp_signed_in", name="challenged", project=None, address=address)
        d.heard[-1] = ("the address of the own client", d.heard[-1][1])
        page = d.page("challenged")
    d.seen("with a client of one's own")
    # Another client was set while the browser was open.
    d.set("challenged", url=place + "/challenged", client={"id": "other"})
    d.asked("mcp_signed_in", name="challenged", project=None, address=back(page, "code=c")[0])
    d.heard[-1] = ("the address of another client", d.heard[-1][1])
    d.asked("mcp_states", fresh=False)
    # What stands at the root speaks for all that the server has.
    desk.whole, desk.closed = True, False
    desk.seen.clear()
    d.set("whole", url=place + "/whole/mcp")
    assert d.page("whole"), "nobody can sign in"
    d.seen("where it speaks for all it has")
    desk.whole, desk.closed = False, True


def sessions(d):
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    one, two = d.new(1), d.new(2, None)
    d.asked("skills", account="claude", project=P)
    for of in ({"account": "claude", "project": None}, {"account": "codex", "project": P}, {"account": "none", "project": None}, {"account": "claude", "project": number(1, 9)}):
        d.asked("skills", **of)
    d.send(one, "Use $here and **$notes**, not $deploy")
    d.servers(1)
    d.send(two, "$notes, please")
    d.servers(2)
    d.asked("mcp_troubles")
    d.send(one, "brings")
    d.asked("skills", account="claude", project=P)
    d.asked("mcp_troubles")
    for call, more in (("switch_server", {"name": "docs", "on": False}), ("switch_server", {"name": "extra", "on": False}), ("switch_plugin", {"plugin": "notes@market", "on": False}), ("switch_skill", {"name": "deploy", "on": False})):
        d.asked(call, account="claude", **more)
    d.asked("skills", account="claude", project=P)
    d.send(one, "Then $deploy, $review and $here")
    d.servers(1)
    d.asked("switch_server", account="claude", name="docs", on=True)
    d.send(two, "servers web:failed,wiki:needs-auth,claude.ai Mail:needs-auth,docs:needs-auth,mine:pending")
    d.send(two, "servers wiki:needs-auth,docs:connected")
    d.send(two, "servers wiki:connected")
    d.send(two, "servers wiki:needs-auth")
    d.asked("mcp_troubles")
    for name, barred in (("wiki", True), ("web", True), ("docs", True), ("local", True)):
        d.asked("bar_server", name=name, barred=barred)
    d.send(two, "Hello")
    d.servers(2)
    d.asked("switch_server", account="claude", name="wiki", on=True)
    d.asked("mcp_troubles")
    d.asked("bar_server", name="web", barred=False)
    d.send(two, "Hello again")
    d.servers(2)
    # Its last word was about another server of that name.
    d.set("docs", command="new-docs")
    d.asked("skills", account="claude", project=P)
    three = number(2, 3)
    d.run(command="create_thread", id=three, project=P, account="codex", workdir=d.folder(3))
    d.send(three, "Say $spec, please")
    d.asked("skills", account="codex", project=P)
    d.asked("mcp_troubles")
    with open(os.path.join(d.folder(3), "heard")) as file:
        d.heard += [("what Codex was told", json.loads(line)) for line in file if "thread/start" in line]
    # Whether it sums up before what it said is forgotten.
    for setup in ({"idle": "never"}, {"idle": "returning"}):
        d.ask("set_up_account", account="claude", setup=setup)
        d.send(one, "Hello")
    with open(os.path.join(d.folder(1), "begins")) as file:
        d.heard += [("begins", json.loads(line)) for line in file]


def tool(d):
    d.asked("switch_tool_group", group="mcp-control", on=True)
    one, two = number(2, 1), number(2, 5)
    d.run(command="create_thread", id=two, project=P, account="claude", workdir=d.folder(5), mode="full")
    for it in (one, two):
        d.holders.pop(it, None)
        os.remove(os.path.join(d.folder(1), "arguments"))
        d.run(command="restart", thread=it)
        d.send(it, "Hello")
        d.token(it)
    d.lists(two, "with those for servers")
    for more in ({}, {"act": "list"}, {"act": "set", "name": "x"}, {"act": "set", "name": "a b", "command": "x"}, {"act": "set", "name": "Crucible", "command": "x"}, {"act": "set", "name": "x", "url": "file:///x"},
                 {"act": "remove", "name": "docs"}, {"act": "remove"}):
        d.use(two, "mcp_servers", **more)
    d.use(one, "mcp_servers", act="set", name="x", command="y")

    def agrees(answer, **arguments):
        client = d.space["Client"]()
        said = []
        asks = threading.Thread(target=lambda: said.append(d.use(two, "mcp_servers", client, **arguments)))
        asks.start()
        d.until(lambda: any(it["thread"] == two for it in d.requests.values()), "it asks")
        d.heard.append(("it asks", next(it for it in d.requests.values() if it["thread"] == two)))
        d.run(command="answer", thread=two, request=d.request(two), answer={"answer": answer})
        asks.join(8)
        d.until(lambda: not any(it["thread"] == two for it in d.requests.values()), "it is closed")

    # Only a turn that runs can ask the user.
    d.begins(two, "hang", "running")
    agrees("allow", act="set", name="added", command="run", args=["it", "now"], env={"B": "${GIVEN}", "A": "s"})
    agrees("deny", act="set", name="web", url="https://a.example", headers={"X": "y"})
    d.use(two, "mcp_servers", act="list")
    agrees("allow", act="remove", name="added")
    d.run(command="stop", thread=two)
    d.until(lambda: d.state(two) == "stopped", "it stopped")
    d.asked("mcp_setups")


def story(d):
    try:
        whole(d)
    finally:
        notices = [it for it in d.told if re.search("needs a sign-in|You said", json.dumps(it))]
        d.told, d.said = [], d.heard + notices + d.said


def whole(d):
    files(d)
    d.begin()
    setups(d)
    signs(d)
    clients(d)
    sessions(d)
    tool(d)
    d.asked("mcp_sign_out", name="mcp", project=None)
    d.end()
    d.begin()
    d.asked("mcp_setups")
    d.asked("mcp_states", fresh=False)
    d.asked("mcp_troubles")
    d.set("challenged", url=d.desk.place + "/plain")
    d.asked("mcp_states", fresh=False)
    d.end()


base["base"]["Daemon"] = Daemon
if __name__ == "__main__":
    base["base"]["main"](story)
