"""Lets both daemons use the models of this computer, all of them stand-ins, and compares what they say.

    python local.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe, codex.exe, opencode.exe, ollama.exe and llama-server.exe> <folder of its own>

Windows only, takes about half a minute, and ends with 1 if something differs. Nothing is downloaded and no model is
loaded. The graphics cards are the real ones, if there are any. With `slow` behind the others, it also waits two minutes
for a llama-server that nobody asks anything.
"""
import http.server
import json
import os
import re
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
space = {"__name__": "choices", "__file__": os.path.join(HERE, "choices.py")}
exec(compile(open(space["__file__"], encoding="utf-8").read(), "choices.py", "exec"), space)
P = space["P"]
HEARD = []
goes_on = threading.Event()


class Ollama(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.say(200, {"models": [{"name": "qwen2.5-coder:7b"}]})

    def say(self, status, answer):
        data = json.dumps(answer).encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        HEARD.append([self.path, asked, self.headers["Host"].split(":")[0]])
        model = asked["model"]
        if self.path == "/api/generate":
            return self.say(404, {"error": "model '%s' not found" % model}) if model == "gone" else self.say(200, {"done": True})
        if model == "refused":
            return self.say(500, {"error": "no room"})
        self.protocol_version = "HTTP/1.1"
        self.send_response(200)
        self.send_header("Transfer-Encoding", "chunked")
        self.end_headers()
        lines = [{"status": "pulling manifest"}, {"status": "pulling 6a07", "digest": "sha256:6a07", "total": 4683073184, "completed": 241173}]
        for line in lines:
            self.chunk(line)
        if model == "slow":
            goes_on.wait(10)
        if model != "cut":
            self.chunk({"error": "pull model manifest: file does not exist"} if model == "gone" else {"status": "success"})
        self.wfile.write(b"0\r\n\r\n")

    def chunk(self, line):
        data = json.dumps(line).encode() + b"\n"
        self.wfile.write(b"%x\r\n%s\r\n" % (len(data), data))
        self.wfile.flush()

    def log_message(self, *_):
        pass


def even(it):
    """The cards change all the time, and who uses them too."""
    if isinstance(it, dict):
        it = {key: even(value) for key, value in it.items()}
        for key in ("used", "busy", "pid"):
            if it.get(key) is not None:
                it[key] = "a number"
        if "consumers" in it:
            it["consumers"] = sorted({json.dumps(one) for one in it["consumers"]})[:0]
        return it
    if isinstance(it, list):
        return [even(one) for one in it]
    # Windows says why in its own language.
    return re.sub(r"(127\.0\.0\.1:)\d+( is not reached: ).*", r"\1<port>\2", it) if isinstance(it, str) else it


def story(d, port):
    space["prepare"](d)
    kept = os.path.join(os.path.dirname(d.data), "local")
    os.makedirs(kept)
    environment = d.space["ENVIRONMENT"]
    environment.update({"STAND_IN_LOCAL": kept, "STAND_IN_OLLAMA": os.path.join(HERE, "local_ollama.py"), "STAND_IN_LLAMA-SERVER": os.path.join(HERE, "local_llama.py"),
                        "STAND_IN_OPENCODE": os.path.join(HERE, "opencode_side.py"), "OLLAMA_HOST": "127.0.0.1:%d" % port, "STAND_IN_NOTES": os.path.join(kept, "notes")})
    os.makedirs(environment["STAND_IN_NOTES"])
    models = {}
    for name in ("one.gguf", "ends.gguf", "Two.7b.GGUF", "bad.bin"):
        models[name] = os.path.join(kept, name)
        open(models[name], "w").close()

    def is_(what):
        with open(os.path.join(kept, "is.txt"), "w") as file:
            file.write(what)

    def ask(call, **more):
        answer = space["ask"](d, call, silent=True, **more)
        d.heard.append((call, json.loads(json.dumps(even([more, answer])).replace(json.dumps(kept)[1:-1], "<kept>"))))
        return answer

    def use(tool, **arguments):
        answer = space["ask"](d, "use_tool", silent=True, token=holder, name=tool, arguments=arguments)
        text = json.dumps(even([arguments, answer])).replace(json.dumps(kept)[1:-1], "<kept>")
        # What else runs on the real graphics card changes all the time.
        text = re.sub(r"\\nUses the GPU: .*?(?=\\n)", "", re.sub(r"\d+ of (\d+ MiB) in use(, \d+% busy)?", r"some of \1 in use", text))
        d.heard.append((tool, json.loads(text)))

    def ran():
        path = os.path.join(kept, "ran.txt")
        if os.path.exists(path):
            d.heard.append(("ran", open(path, encoding="utf-8").read().replace(json.dumps(kept)[1:-1], "<kept>").split("\n")))
            os.remove(path)
        d.heard.append(("Ollama heard", list(HEARD)))
        HEARD.clear()

    def offered():
        """What OpenCode finds in its environment when it is looked at."""
        folder = environment["STAND_IN_NOTES"]
        for it in os.listdir(folder):
            os.remove(os.path.join(folder, it))
        space["ask"](d, "check_accounts", silent=True)
        found = set()
        for it in os.listdir(folder):
            first = json.loads(open(os.path.join(folder, it), encoding="utf-8").readline())
            if first["arguments"][0] == "serve":
                found.add(json.dumps(json.loads(first["variables"]["OPENCODE_CONFIG_CONTENT"] or "{}"), sort_keys=True).replace(str(port), "<Ollama>"))
        d.heard.append(("offered", sorted(found)))

    is_("fine")
    d.begin()
    ask("local")
    for act in ("load", "unload", "delete", "pull", "eat"):
        for model in ("qwen2.5-coder:7b", "gone", "--all", ""):
            ask("local_model", model=model, act=act)
    ask("local_model", model="refused", act="pull")
    ask("local_model", model="cut", act="pull")
    ran()
    # A download that takes its time.
    other = d.space["Client"]()
    other.send({"id": 7, "call": "local_model", "model": "slow", "act": "pull"})
    end = time.perf_counter() + 5
    while (space["ask"](d, "local", silent=True)["ok"]["pulling"] or {}).get("completed") != 241173:
        assert time.perf_counter() < end, "it does not download"
        time.sleep(0.05)
    ask("local")
    ask("local_model", model="other", act="pull")
    goes_on.set()
    while (answer := other.next()).get("id") != 7:
        pass
    goes_on.clear()
    d.heard.append(("downloaded", even(answer)))
    ran()
    for it in ("away", "empty"):
        is_(it)
        ask("local")
    is_("fine")

    def start(name="one.gguf", **more):
        return {"model": models.get(name, name), "context": 8192, "gpu_layers": 0, "port": 9123, **more}

    ask("llama")
    for bad in (start("bad.bin"), start("gone.gguf"), start(context=10), start(context=2000000), start(port=80), {"model": "x"}):
        ask("llama", start=bad)
    offered()
    ask("llama", start=start())
    ask("llama", start=start("Two.7b.GGUF"))
    offered()
    ask("local")
    ask("llama")
    ask("llama")
    ask("llama", start=start("Two.7b.GGUF", port=0, idle_minutes=30))
    offered()
    ask("llama")
    ask("llama", start=start("ends.gguf", free_gpu=True))
    time.sleep(0.5)
    ask("local")
    offered()
    ask("llama", start=start(free_gpu=True, gpu_layers=20))
    ask("llama")
    is_("stuck")
    ask("llama", start=start(free_gpu=True, gpu_layers=20))
    ask("llama", start=start("ends.gguf"))
    time.sleep(0.5)
    ask("local")
    ask("llama")
    ask("local")
    ran()
    # The same as an agent, once the user lets it.
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    d.run(command="create_thread", id=space["thread"](1), project=P, account="claude", workdir=d.work)
    d.send(space["thread"](1), "tools")
    with open(os.path.join(d.work, "arguments")) as file:
        served = [json.loads(it) for it in file if "--mcp-config" in it][-1]
    holder = json.loads(served[served.index("--mcp-config") + 1])["mcpServers"]["crucible"]["env"]["CRUCIBLE_TOKEN"]
    use("local_models")
    use("model_load", model="qwen2.5-coder:7b")
    space["ask"](d, "switch_tool_group", silent=True, group="model-control", on=True)
    for model in ("qwen2.5-coder:7b", "gone", "--all"):
        use("model_load", model=model)
        use("model_unload", model=model)
    use("model_load")
    use("llama_server_stop")
    use("llama_server_start", model=models["one.gguf"])
    is_("fine")
    use("llama_server_start", model=models["bad.bin"])
    use("llama_server_start", model=models["one.gguf"], context=4096, gpu_layers=3)
    use("local_models")
    use("llama_server_start", model=models["Two.7b.GGUF"])
    use("llama_server_stop")
    use("llama_server_start", model=models["ends.gguf"])
    use("local_models")
    use("llama_server_stop")
    for it in ("away", "empty"):
        is_(it)
        use("local_models")
    is_("fine")
    ran()
    if "slow" in sys.argv:
        ask("llama", start=start(idle_minutes=1))
        time.sleep(125)
        ask("local")
    ask("llama", start=start())
    load = space["ask"](d, "load", silent=True)["ok"]
    assert load["cpu"] <= 100 and 0 < load["memory_used"] < load["memory_total"] and load["up"] > 0, load
    for key in ("cpu", "memory_used", "disk_free", "up"):
        load[key] = "a number"
    for it in load.get("drives", []):
        it["free"] = "a number"
    d.heard.append(("load", load))
    if d.name == "rust":
        space["ask"](d, "llama", silent=True)
        open(os.path.join(kept, "over"), "w").close()
    d.end()


def main():
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Ollama)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    space["compare"](lambda d: story(d, server.server_port), lambda d: [])


if __name__ == "__main__":
    main()
