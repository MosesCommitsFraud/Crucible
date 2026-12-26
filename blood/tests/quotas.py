"""Has the daemon in Rust and the one in Blood ask a password manager and servers for quotas, and compares what they say.

    python quotas.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as op.exe and claude.exe> <folder of its own>

Windows only, takes a few seconds, and ends with 1 if something differs. Both are stand-ins: a script and a server here.
"""
import http.server
import json
import os
import sys
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(source, "agent.py", "exec"), space)
ROOT = space["ROOT"]
HEARD = []


class Server(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        HEARD.append((self.path, self.headers.get("Authorization"), self.headers.get("Accept")))
        window = {"id": "w", "label": "Week", "usedPercent": 42.5, "resetsAt": "2026-12-20T18:30:05.120+00:00"}
        good = {"version": 1, "accounts": [{"id": "a", "label": "Mine", "windows": [window, {"id": "x", "label": " Day ", "usedPercent": 120, "resetsAt": 1766255405}]}, {"id": "b", "label": "Other", "windows": []}]}
        said = {"/good": good, "/wrong": {"version": 2, "accounts": []}, "/empty": {"version": 1, "accounts": [{"id": " ", "label": "x", "windows": []}]}, "/moved/": good}.get(self.path)
        if self.path == "/moved":
            self.send_response(302)
            self.send_header("Location", "/moved/")
            self.send_header("Content-Length", "0")
            return self.end_headers()
        body = json.dumps(said).encode() if said else b"no"
        self.send_response(200 if said else 401)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


def story(d, port):
    secrets = os.path.join(ROOT, d.name, "secrets.json")
    with open(secrets, "w", encoding="utf-8") as file:
        json.dump({"my.1password.com": {"op://a/b/token": "hush", "op://a/b/key": "k1\n", "op://a/b/empty": " ", "op://v/i/s/f": "deep"}}, file)
    d.space["ENVIRONMENT"].update(STAND_IN_OP=os.path.join(HERE, "op.py"), STAND_IN_SECRETS=secrets)
    d.heard = []
    d.begin()

    def ask(call, **more):
        d.at += 1
        d.client.send({"id": 100000 + d.at, "call": call, **more})
        while (answer := d.client.next()).get("id") != 100000 + d.at:
            pass
        answer.pop("id")
        text = json.dumps(answer, sort_keys=True, ensure_ascii=False)
        for source in answer.get("ok", {}).get("sources", []):
            if source.get("read"):
                source["read"]["at"] = 0
        if "file" in answer.get("ok", {}):
            path = answer["ok"].pop("file")
            answer["ok"]["file"] = [os.path.dirname(path).replace(d.data, "<data>"), open(path, encoding="utf-8").read(), len(os.path.basename(path))]
        if "accounts" in answer.get("ok", {}):
            return answer
        d.heard.append((json.dumps([call, more]).replace(str(port), "<port>"), json.loads(json.dumps(answer).replace(str(port), "<port>"))))
        return json.loads(text)

    def at(path, store="work"):
        return {"store": store, "path": path}

    def mine(answer):
        return [{key: it.get(key) for key in ("problem", "setup")} for it in answer["ok"]["accounts"] if it["id"] == "claude"]

    url = "http://localhost:%d" % port
    ask("quotas")
    ask("secret_stores")
    for name, account in (("Work", "my.1password.com"), ("Work", "my.1password.com"), (" ", "x"), ("x" * 65, "x"), ("Ü", "x"), ("Two  Words!", "a b"), ("Two  Words!", "-a"), (" Two  Words! ", " other ")):
        ask("secret_stores", change={"Keep": {"id": "", "name": name, "account": account}})
    ask("secret_stores", change={"Keep": {"id": "two-words", "name": "Else", "account": "other"}})
    for path in ("op://a/b/token", "op://a/b/empty", "op://a/b/gone", "a/b", "op://a/b", "op://a//c", "op://v/i/s/f", "op://v/i/s/f?attribute=otp", "op://a/b/ c", "op://a/b/c/d/e"):
        ask("check_secret", secret=at(path))
    ask("check_secret", secret=at("op://a/b/token", "nowhere"))
    ask("keep_key", key="k")
    ask("keep_key", key=" ")
    ask("keep_key", key="k" * 5000)
    ask("keep_key", **{"from": at("op://a/b/key")})
    ask("keep_key", **{"from": at("op://a/b/gone")})

    for bad in ("ftp://x", "http://", "https://a:b@c/d", "http://a b"):
        ask("add_quota", url=bad)
    ask("add_quota", label=" Good ", url=url + "/good", token="t 1")
    ask("add_quota", label=" Good ", url=url + "/good", token=" t1 ")
    ask("add_quota", url=url + "/wrong")
    ask("add_quota", url=url + "/empty")
    ask("add_quota", url=url + "/refused")
    ask("add_quota", url=url + "/moved", token_from=at("op://a/b/key"))
    ask("add_quota", url=url + "/good", token_from=at("op://a/b/gone"))
    ask("add_quota", label="New", url=url + "/good", token_from=at("op://a/b/token"))
    ask("add_quota", url="http://localhost:1/nobody")
    ask("quotas", read=True)
    ask("remove_quota", source="localhost--1")
    ask("remove_quota", source="localhost-%d-2" % port)
    d.end()
    d.begin()
    ask("quotas")
    ask("quotas", read=True)

    # An account whose variables come from there.
    setup = {"variables": [{"name": "ONE", "value": "", "from": at("op://a/b/token")}, {"name": "TWO", "value": "x", "from": at("op://v/i/s/f")}]}
    d.heard.append(("account", mine(ask("set_up_account", account="claude", setup=setup))))
    d.heard.append(("again", mine(ask("check_accounts"))))
    setup["variables"].append({"name": "THREE", "value": "", "from": at("op://a/b/later")})
    d.heard.append(("lacking", mine(ask("set_up_account", account="claude", setup=setup))))
    with open(secrets, encoding="utf-8") as file:
        kept = json.load(file)
    kept["my.1password.com"]["op://a/b/later"] = "now"
    with open(secrets, "w", encoding="utf-8") as file:
        json.dump(kept, file)
    ask("check_secret", secret=at("op://a/b/later"))
    d.heard.append(("there", mine(ask("check_accounts"))))
    d.end()
    d.begin()
    d.heard.append(("after a restart", mine(ask("check_accounts"))))
    ask("secret_stores", change={"Remove": "work"})
    d.heard.append(("forgotten", mine(ask("check_accounts"))))
    ask("quotas")
    d.end()
    for name in ("quotas.json", "secret-stores.json", "providers.json"):
        with open(os.path.join(d.data, name), encoding="utf-8") as file:
            kept = json.loads(file.read().replace(str(port), "<port>"))
        d.heard.append((name, [it["variables"] for it in kept["accounts"].values() if it["variables"]] if "accounts" in kept else kept))


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Server)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    wrong, told = [], []
    for name, program in (("rust", space["RUST"]), ("blood", space["BLOOD"])):
        d = space["Daemon"](name, program)
        HEARD.clear()
        try:
            story(d, server.server_port)
        except Exception as error:
            wrong.append("%s: %s: %s" % (name, type(error).__name__, error))
            d.process.kill()
        it = [json.dumps([what, answer], ensure_ascii=False, sort_keys=True) for what, answer in d.heard] + ["asked " + str(it) for it in sorted(set(map(str, HEARD)))]
        told.append(it)
        with open(os.path.join(ROOT, name + ".txt"), "w", encoding="utf-8") as file:
            file.write("\n".join(it) + "\n")
    differs = [at for at, (one, other) in enumerate(zip(*told)) if one != other]
    print("\n".join(wrong) or "both told the whole story")
    print("%d and %d things were said, %s" % (len(told[0]), len(told[1]), "%d differ, first %d" % (len(differs), differs[0]) if differs else "all the same"))
    sys.exit(1 if wrong or differs or len(told[0]) != len(told[1]) else 0)


main()
