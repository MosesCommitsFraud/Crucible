"""Lets both daemons drive the same stand-in for Chromium, and compares what clients and agents hear and what the browser
is asked.

    python browser.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own> [part]

Windows only, takes about a minute, and ends with 1 if something differs. The parts are `watch`, `tools`, `pages` and
`rest`, and all if none is named. No real browser is started, and nothing is ever loaded from anywhere.
"""
import base64
import ctypes
import json
import msvcrt
import os
import re
import shutil
import struct
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
PART = sys.argv[5] if len(sys.argv) > 5 else ""
base = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(open(base["__file__"], encoding="utf-8").read(), "agent.py", "exec"), base)
P, number = base["P"], base["number"]
KINDS = ["picture", "page", "tabs", "said", "loaded", "asks", "choices", "copied", "downloaded", "piece", "opened", "agent", "wish", "found", "icon", "found_at", "taken"]
PLAIN = {"picture", "piece", "loaded"}
TITLE = "document.title"


class Daemon(base["Daemon"]):
    def __init__(self, name, program):
        super().__init__(name, program)
        beside = os.path.join(base["ROOT"], name, "chromium")
        os.makedirs(beside)
        self.chromium = shutil.copy(os.path.join(base["STAND_IN"], "claude.exe"), os.path.join(beside, "chromium.exe"))
        self.browsers = os.path.join(beside, "asked")
        self.temporary = os.path.join(beside, "temporary")
        os.makedirs(self.temporary)
        self.space["ENVIRONMENT"].update(CRUCIBLE_CHROMIUM=self.chromium, STAND_IN_CHROMIUM=os.path.join(HERE, "chromium.py"), STAND_IN_BROWSERS=self.browsers,
                                         TMP=self.temporary, TEMP=self.temporary,
                                         HTTPS_PROXY="http://127.0.0.1:1", NO_PROXY="")
        self.holders, self.seen, self.answers, self.asked = {}, {}, {}, 0

    def even(self, it, key=""):
        if isinstance(it, float) and it == int(it):
            it = int(it)
        if isinstance(it, str):
            it = it.replace(json.dumps(self.temporary)[1:-1], "<temporary>").replace(self.temporary, "<temporary>")
            it = re.sub(r"(<temporary>[\\/]+)[^\\/\"]+", r"\1<one>", it)
            # How the reader of a message names what is wrong with it is its own.
            it = re.sub(r"(malformed control message).*", r"\1", it)
            it = re.sub(r"after \d+ ms", "after a moment", it)
            it = re.sub(r"\b1\d{12}\b", "<time>", it.replace(os.path.dirname(self.chromium), "<chromium>"))
            it = re.sub(r"crucible\.frame\('[^']*', (\d+)(\.0)?\)", r"crucible.frame(a picture, \1)", it)
            for folder in (self.work, self.data):
                it = it.replace(folder.replace("\\", "/"), "<folder>")
        return super().even(it, key)

    # The client that watches.

    def read(self, seconds=0.0):
        end = time.perf_counter() + seconds
        handle, there = msvcrt.get_osfhandle(self.client.pipe.fileno()), ctypes.c_ulong(0)
        while True:
            if not ctypes.windll.kernel32.PeekNamedPipe(ctypes.c_void_p(handle), None, 0, None, ctypes.byref(there), None):
                raise RuntimeError(self.name + " hung up")
            if there.value >= 8:
                break
            if time.perf_counter() > end:
                return False
            time.sleep(0.001)
        length, channel = struct.unpack("<II", self.client.read(8))
        payload = self.client.read(length)
        if channel == 0:
            message = json.loads(payload)
            if message["message"] == "response":
                self.answers[message["id"]] = {key: message[key] for key in ("ok", "err") if key in message}
            return True
        seen = self.seen.setdefault(channel, [])
        kind = KINDS[payload[0]] if payload else "end"
        if kind == "piece":
            seen.append((kind, [payload[1], payload[2:].decode("latin-1")]))
        elif kind in PLAIN or kind == "end":
            seen.append((kind, payload[1:].decode("latin-1")))
        else:
            seen.append((kind, json.loads(payload[1:])))
        return True

    def waits(self, what, why, seconds=12):
        end = time.perf_counter() + seconds
        while not what():
            if not self.read(0.02) and time.perf_counter() > end:
                raise RuntimeError("%s: waited in vain until %s, and has %s" % (self.name, why, json.dumps({key: it[-6:] for key, it in self.seen.items()})[-1500:]))

    def begins(self, call, **more):
        self.asked += 1
        self.client.send({"id": 700000 + self.asked, "call": call, **more})
        return 700000 + self.asked, call, more

    def comes(self, begun, notes=True):
        id, call, more = begun
        self.waits(lambda: id in self.answers, "%s is answered" % call, 40)
        answer = self.answers.pop(id)
        if notes:
            more = {key: value for key, value in more.items() if key != "token"}
            self.said.append(("%s %s" % (call, json.dumps(more)), answer))
        return answer.get("ok")

    def asks(self, call, **more):
        return self.comes(self.begins(call, **more))

    def browse(self, act, project=P, **more):
        return self.asks("browse", project=project, act={"act": act, **{key: more.pop(key) for key in ("url", "tab", "held") if key in more}}, **more)

    def watch(self, tab, channel, project=P, answers=True, **more):
        self.seen.pop(channel, None)
        return self.asks("watch_browser", project=project, tab=tab, channel=channel, width=800, height=600, scale=1.0, answers=answers, **more)

    def does(self, channel, input, **more):
        self.client.send({"input": input, **more}, channel)

    def press(self, channel, element, button="left"):
        for kind in ("press", "release"):
            self.does(channel, kind, x=10 * element, y=20, button=button, clicks=1)

    def of(self, channel, kind):
        return [it for of, it in self.seen.get(channel, []) if of == kind]

    def sees(self, channel, kind, what=lambda it: True, count=1, seconds=12):
        self.waits(lambda: sum(1 for it in self.of(channel, kind) if what(it)) >= count, "%s is seen on %d" % (kind, channel), seconds)

    def rests(self, *thread, seconds=0.4):
        if thread:
            return super().rests(*thread)
        while self.read(seconds):
            pass

    def notes(self, channel):
        """What came there, each kind by itself: what of them comes first differs from run to run."""
        self.rests()
        for kind in KINDS + ["end"]:
            all = self.of(channel, kind)
            if kind in ("page", "tabs", "asks"):
                all = [it for at, it in enumerate(all) if at == 0 or it != all[at - 1]]
            if kind in ("page", "tabs"):
                # A page tells of itself at each step, and how far it is by then depends on the time.
                all = all[-1:]
            if kind == "piece" and all:
                all = [[what, len(text)] for what, text in all][-3:] + ["".join(text for _, text in all)[:30]]
            if all:
                self.said.append(("%s on %d" % (kind, channel), all))
        self.seen.pop(channel, None)

    # The agents.

    def new(self, at, project=P):
        id = number(2, at)
        self.run(command="create_thread", id=id, project=project, account="claude", workdir=self.folder(at))
        return id

    def token(self, thread):
        if thread not in self.holders:
            with open(os.path.join(self.threads[thread]["workdir"], "arguments")) as file:
                for line in file:
                    arguments = json.loads(line)
                    if "--mcp-config" in arguments:
                        served = json.loads(arguments[arguments.index("--mcp-config") + 1])["mcpServers"]["crucible"]["env"]["CRUCIBLE_TOKEN"]
                        if served not in self.holders.values():
                            self.holders[thread] = served
        return self.holders[thread]

    def using(self, thread, tool, **arguments):
        return self.begins("use_tool", token=self.token(thread), name=tool, arguments=arguments)

    def use(self, thread, tool, **arguments):
        return self.comes(self.using(thread, tool, **arguments))

    def lists(self, thread):
        """Those of other parts are compared in `tools.py`."""
        said = self.comes(self.begins("own_tools", token=self.token(thread)), False)["tools"]
        self.said.append(("the tools", [it for it in said if it["name"].startswith(("browser_", "html_"))]))

    def writes(self):
        """What the browsers were asked. Several things are done at once with one, so only what a hand does has an order."""
        for name in sorted(os.listdir(self.browsers)):
            with open(os.path.join(self.browsers, name), encoding="utf-8") as file:
                lines = [json.loads(line) for line in file]
            sessions = {}
            for it in lines:
                # A dialog is answered by whoever heard of it first.
                by = it.get("session")
                sessions.setdefault(by.split(".")[0] + ", dialogs" if it.get("method") == "Page.handleJavaScriptDialog" else by, []).append(it)
            for session, all in sorted(sessions.items(), key=lambda it: str(it[0])):
                told = [{**it, "session": session} for it in all if "method" not in it or "dialogs" in str(session)]
                hands = [it for it in all if it.get("method", "").startswith(("Input.", "Emulation."))]
                # How many pictures are taken before something ends depends on the time, and so does how often a page is asked about itself.
                rest = {json.dumps(self.even(it), sort_keys=True)[:3000] for it in all if not told and it not in hands and it["method"] not in ("Page.screencastFrameAck", "Target.detachFromTarget")
                    and "crucible.frame('/9h" not in it["params"].get("expression", "")}
                self.said.append(("browser %s, %s" % (name, session), [told, hands, sorted(rest)]))

    def kept(self, folder):
        found = []
        for at, _, files in os.walk(os.path.join(self.data, folder)):
            found += [os.path.join(os.path.relpath(at, self.data), it) for it in files if it != "DevToolsActivePort"]
        self.said.append(("files in " + folder, sorted(self.even(it) for it in found)))


def sent(name, data):
    return {"from": "sent", "name": name, "data": base64.b64encode(data).decode()}


def watch(d):
    d.browse("list", project=None)
    d.browse("open", url="site.test/plain")
    d.watch("TAB2", 5)
    d.sees(5, "icon")
    d.sees(5, "picture", count=3)
    d.watch("TAB2", 5)
    d.watch("TAB2", 0)
    d.watch("TAB99", 6)
    d.asks("unwatch_screen", channel=6)
    d.does(5, "move", x=1.5, y=2.25)
    d.does(5, "wheel", x=1, y=2, dx=0, dy=-120.5)
    d.does(5, "write", text="Grüße \"x\"")
    for key, code, at, held in (("Enter", "Enter", 13, 0), ("Tab", "Tab", 9, 0), ("Tab", "Tab", 9, 8), ("a", "KeyA", 65, 4), ("z", "KeyZ", 90, 12), ("c", "KeyC", 67, 2)):
        d.does(5, "key", key=key, code=code, number=at, modifiers=held)
    d.sees(5, "copied")
    d.client.send(b"no input at all", 5)
    d.does(5, "size", width=391, height=701, scale=1.25, mobile=True)
    d.does(5, "scheme", dark=True)
    d.does(5, "scheme", dark=None)
    d.does(5, "find", words="there")
    d.sees(5, "found_at")
    d.does(5, "find", words="gone", back=True, on=True)
    d.sees(5, "found_at", count=2)
    # A menu of the page is shown by the window.
    d.press(5, 8)
    d.sees(5, "choices", lambda it: it)
    choice = [it for it in d.of(5, "choices") if it][-1]["id"]
    d.does(5, "choose", id=99, at=0)
    d.does(5, "choose", id=choice, at=1)
    d.rests()
    d.notes(5)
    # What a page waits for.
    d.press(5, 3)
    d.sees(5, "asks", lambda it: it)
    d.does(5, "move", x=9, y=9)
    ask = d.of(5, "asks")[-1]["id"]
    d.does(5, "answer", id=99, accept=True)
    d.does(5, "answer", id=ask, accept=True, text="Grace")
    d.sees(5, "asks", lambda it: it is None)
    d.press(5, 6)
    d.sees(5, "asks", lambda it: it and it["asks"] == "confirm")
    d.does(5, "go", url="site.test/second")
    d.sees(5, "page", lambda it: it["title"] == "second")
    d.press(5, 2)
    d.sees(5, "asks", lambda it: it and it["asks"] == "files")
    d.does(5, "answer", id=d.of(5, "asks")[-1]["id"], accept=True, files=[{"from": "here", "path": "C:\\a b.txt"}, sent("../b.txt", b"hello")])
    d.rests()
    d.press(5, 2)
    d.rests()
    d.does(5, "go", url="http://site.test/login")
    d.sees(5, "asks", lambda it: it and it["asks"] == "login")
    d.does(5, "answer", id=[it for it in d.of(5, "asks") if it][-1]["id"], accept=True, text="ada", password="not a real one")
    d.rests()
    d.notes(5)
    d.does(5, "go", url="http://site.test/lost")
    d.sees(5, "page", lambda it: it.get("failed"))
    d.does(5, "back")
    d.sees(5, "page", lambda it: it["forward"])
    for it in ("forward", "back", "reload", "reload_all", "stop"):
        d.does(5, it)
        d.rests(seconds=0.2)
    d.does(5, "forget", cookies=True)
    d.does(5, "forget", cookies=False)
    d.press(5, 7)
    d.notes(5)
    # A file from the page, and one that is not there.
    d.press(5, 5)
    d.sees(5, "downloaded")
    d.does(5, "keep", id="guid-1")
    d.sees(5, "piece", lambda it: it[0] == 1)
    d.notes(5)
    d.does(5, "keep", id="none")
    d.sees(5, "piece")
    # Another tab from the page.
    d.press(5, 4)
    d.sees(5, "opened")
    d.notes(5)
    # Pictures and recordings of the user.
    d.does(5, "film", on=False)
    d.sees(5, "taken")
    d.does(5, "shoot")
    d.sees(5, "taken", count=2)
    d.does(5, "keep", id=d.of(5, "taken")[-1]["file"]["id"])
    d.sees(5, "piece", lambda it: it[0] == 1)
    d.does(5, "film", on=True)
    d.sees(5, "taken", count=3)
    d.does(5, "film", on=True)
    d.sees(5, "taken", count=4)
    d.watch("TAB2", 7, answers=False)
    d.sees(7, "taken")
    d.does(5, "film", on=False)
    d.sees(5, "taken", count=5)
    d.notes(5)
    d.asks("unwatch_screen", channel=5)
    d.sees(5, "end")
    # Without a window that can answer, a dialog is dismissed.
    d.press(7, 6)
    d.does(7, "write", text="after it")
    d.rests()
    d.notes(7)
    d.browse("close", tab="TAB2")
    d.sees(7, "end")
    d.notes(7)
    d.asks("unwatch_screen", channel=7)
    d.asks("unwatch_screen", channel=77)
    for url in ("strict", "inline"):
        d.browse("open", url="http://site.test/" + url)
        tab = "TAB%d" % (max(int(it["id"][3:]) for it in d.browse("list")["tabs"]))
        d.watch(tab, 8)
        d.sees(8, "icon", seconds=8)
        d.notes(8)
        d.asks("unwatch_screen", channel=8)
        d.rests()
    # A recording ends with its tab.
    d.browse("open", url="http://site.test/noisy-films")
    tab = "TAB%d" % (max(int(it["id"][3:]) for it in d.browse("list")["tabs"]))
    d.watch(tab, 9)
    d.does(9, "film", on=True)
    d.sees(9, "taken")
    d.browse("close", tab=tab)
    d.sees(9, "end")
    d.notes(9)
    d.browse("hold", held=True)
    d.browse("hold", held=False)
    d.browse("close", tab="TAB99")
    d.browse("dance")
    d.browse("open")
    d.asks("browse", project="x", act={"act": "list"})
    d.asks("watch_browser", project=P, tab="TAB1", channel=11)


def tools(d):
    one = d.new(1)
    d.send(one, "Hello")
    d.use(one, "browser_tabs")
    d.asks("switch_tool_group", group="browser", on=True)
    d.lists(one)
    d.use(one, "find_tools", query="browser tab")
    d.lists(one)
    use = lambda tool, **more: d.use(one, "browser_" + tool, **more)
    use("tabs")
    use("open")
    use("open", url="  ")
    use("open", url="localhost:3000/first", background=True)
    use("read")
    use("read", tab="TAB1")
    use("tabs")
    use("click", element=1)
    use("click", element=9)
    use("click")
    use("type", text="Ada")
    use("type", text="Ada", element=2, enter=True)
    use("type")
    use("wait")
    use("wait", text="Hello", seconds=2)
    use("wait", text="Goodbye", seconds=1)
    for script in ("Promise.resolve(6 * 7)", "all", "nothing.here", "throw 1", "undefined"):
        use("script", script=script)
    use("script")
    use("screenshot")
    use("console")
    use("console", errors=True)
    use("open", url="http://site.test/noisy")
    use("console")
    use("console", errors=True)
    use("go", url="site.test/long")
    use("read")
    use("go", url="site.test/lost")
    for to in ("back", "forward", "forward", "reload", "up"):
        use("go", to=to)
    use("go")
    use("go", url="x", to="back")
    file = os.path.join(d.folder(1), "note.txt")
    with open(file, "w") as it:
        it.write("hello")
    for do in ({"do": "hover", "element": 2}, {"do": "press", "key": "Return"}, {"do": "press", "key": "a", "modifiers": ["ctrl", "shift", "x"]}, {"do": "press", "key": "z", "modifiers": ["meta"]},
               {"do": "press", "key": "ß"}, {"do": "press", "key": "7"}, {"do": "press", "key": "Entr"}, {"do": "press"}, {"do": "scroll"}, {"do": "scroll", "right": 20.5},
               {"do": "scroll", "down": -5, "element": 1}, {"do": "select", "element": 1, "values": ["Two"]}, {"do": "select", "element": 2, "values": ["Two"]}, {"do": "select"},
               {"do": "drag", "element": 1}, {"do": "drag", "element": 1, "onto": 7}, {"do": "upload", "element": 1, "paths": [file]}, {"do": "upload", "element": 1, "paths": ["C:\\none"]},
               {"do": "upload", "element": 9}, {"do": "dance"}, {}):
        use("act", **do)
    use("go", url="site.test/drags")
    use("act", do="drag", element=1, onto=7)
    use("act", do="drag", element=1, onto=9)
    # Dialogs.
    use("dialog", accept=True)
    use("click", element=3)
    use("read")
    use("tabs")
    use("dialog")
    use("dialog", accept=True, text="Grace")
    use("script", script="alert()")
    use("dialog", accept=False)
    # Recordings.
    use("record_stop")
    use("record_start")
    use("record_start")
    use("click", element=1)
    use("record_stop", tab="TAB1")
    use("record_stop")
    use("record_start")
    tab = next(line.split(":")[0] for line in d.use(one, "browser_tabs")["text"].splitlines() if "drags" in line)
    use("close", tab=tab)
    use("record_stop")
    use("close")
    use("close", tab="TAB99")
    # How a tab looks, with and without a window.
    use("view")
    use("view", width=300)
    use("view", colors="red")
    use("view", width=390, height=100, colors="dark")
    use("view", colors="light")
    tab = d.browse("list")["tabs"][-1]["id"]
    use("tabs")
    used = d.use(one, "browser_view", fill=True)["text"].split()[2].rstrip(":")
    d.watch(used, 5)
    d.sees(5, "wish")
    use("view", width=500, height=500)
    d.sees(5, "wish", count=2)
    use("click", element=1)
    d.sees(5, "agent", count=2)
    use("click", element=3)
    d.sees(5, "asks", lambda it: it)
    use("dialog", accept=True)
    d.sees(5, "asks", lambda it: it is None)
    d.notes(5)
    # While the user has the browser, agents wait.
    d.browse("hold", held=True)
    begun = d.using(one, "browser_tabs")
    d.rests(seconds=0.6)
    d.said.append(("it waited", begun[0] not in d.answers))
    # Over a connection of its own, as the one in Rust answers one after the other.
    other = d.space["Client"]()
    other.send({"id": 5, "call": "browse", "project": P, "act": {"act": "hold", "held": False}})
    other.next()
    other.pipe.close()
    d.comes(begun)
    use("nothing")
    # A thread with a task has a browser of its own, unless it shares the logins.
    d.use(one, "task_start", task="Hello", title="Child")
    d.until(lambda: len(d.threads) == 2, "there is a child")
    child = next(it for it in d.threads if it != one)
    d.until(lambda: d.rests(child), "the child is done")
    d.browse("list", thread=child)
    d.browse("list", thread=child, profile="incognito")
    d.asks("switch_tool_group", group="browser-logins", on=True)
    d.browse("list", thread=child)
    d.asks("switch_tool_group", group="browser", on=False)
    use("tabs")


def pages(d):
    one = d.new(1)
    d.send(one, "Hello")
    folder = d.folder(1)
    for name, text in (("a.html", "<p>from a file"), ("b.txt", "x"), ("c.HTM", "<style>a{height:50.5dvh}</style>")):
        with open(os.path.join(folder, name), "w") as file:
            file.write(text)
    use = lambda tool, **more: d.use(one, "html_" + tool, **more)
    use("preview")
    use("preview", html=" ", path=" ")
    use("preview", html="<p>", path="a.html")
    use("preview", html="<p>Hi")
    use("preview", path="a.html", width=99999, appearance="light")
    for path in ("none.html", "b.txt", "../data/x.html", "c.HTM", "a.html/../a.html", os.path.join(folder, "a.html")):
        use("preview", path=path, width=10)
    use("preview", html="<style>.a { height: 100vh }</style>")
    use("render", html="<p>Hi")
    # Only while the agent works.
    d.run(command="send", thread=one, text="hang")
    d.until(lambda: d.state(one) == "running" and d.words.endswith("Working."), "it works")
    use("render", html="\ufeff<p>Hi <b>ü", title="  A chart  ")
    use("render", html="x" * (5 * 1024 * 1024 + 1), title="Large")
    use("render", html="<p>", title="ä" * 300)
    d.run(command="stop", thread=one)
    d.until(lambda: d.rests(one), "it was stopped")
    d.look(one)
    pages = [os.path.join(d.data, "attachments", it) for it in os.listdir(os.path.join(d.data, "attachments")) if it.endswith(".html")]
    kept = sorted(pages)[0]
    d.asks("draw_page", path=kept, width=100, colors={"card": "#123456", "ring": "a;b", "none": "x"}, dark=True)
    d.asks("draw_page", path=kept, width=700)
    d.asks("draw_page", path=os.path.join(d.data, "attachments", "none.html"), width=700)
    d.asks("draw_page", path=os.path.join(folder, "a.html"), width=700)
    d.asks("draw_page", path=os.path.join(folder, "a.html"), width=700, file=True)
    d.asks("draw_page", path="a.html", width=700, file=True)
    d.asks("draw_page", path=os.path.join(folder, "b.txt"), width=700, file=True)
    d.asks("draw_page", width=700)
    use("preview", html="<p>hang")
    use("preview", html="<p>and again")


def rest(d):
    # Two at once get the same browser.
    other = d.space["Client"]()
    other.send({"id": 5, "call": "browse", "project": P, "act": {"act": "list"}})
    d.browse("list")
    other.next()
    other.pipe.close()
    d.browse("open", url="C:\\some where\\ä.html")
    for url in ("http://site.test/x?a=b", "127.0.0.1:8080", "about:blank", "[::1]:80/x", "app.localhost/#a:b", "data:text/html,x"):
        d.browse("open", url=url)
    d.browse("open", url="site.test/kept", profile="incognito")
    named = number(7, 1)
    d.browse("open", url="site.test/named", profile={"named": named})
    d.browse("list", profile={"named": "x"})
    d.kept("browser")
    d.asks("clear_profile", profile={"named": named})
    d.browse("list", profile={"named": named})
    d.asks("clear_profile", profile="incognito")
    d.browse("list", profile="incognito")
    d.asks("clear_profile", profile="usual")
    d.kept("browser")
    d.browse("list")
    d.watch("TAB1", 5)
    d.sees(5, "picture", count=3)
    d.rests()
    # Its profile goes while somebody watches, and then the program ends by itself.
    d.asks("clear_profile", profile="usual")
    d.sees(5, "end")
    d.asks("unwatch_screen", channel=5)
    d.watch("TAB1", 5)
    d.rests()
    d.does(5, "go", url="site.test/dies")
    d.sees(5, "end")
    d.browse("open", url="site.test/dies")
    d.browse("list")
    d.watch("TAB1", 5)
    d.asks("unwatch_screen", channel=5)
    # A client that leaves takes its window with it, and the next one has one of its own.
    d.watch("TAB1", 5)
    d.rests()
    d.client.pipe.close()
    d.client = d.space["Client"]()
    d.watch("TAB1", 5)
    d.sees(5, "picture", count=3)
    d.notes(5)
    d.browse("list", project=None)
    d.end()
    time.sleep(1)
    # The one in Rust leaves the folder of a browser that runs while it ends.
    d.said.append(("too much is left", len(os.listdir(d.temporary)) > (d.name == "rust")))
    # Without a program.
    d.space["ENVIRONMENT"]["CRUCIBLE_CHROMIUM"] = d.chromium + ".none"
    d.begin()
    d.browse("list")
    # There is no way out of this computer, so that ends early.
    d.browse("install")
    d.asks("draw_page", path="a", width=1)
    d.end()
    bad = os.path.join(os.path.dirname(d.chromium), "bad.exe")
    with open(bad, "w") as file:
        file.write("no program")
    d.space["ENVIRONMENT"]["CRUCIBLE_CHROMIUM"] = bad
    d.begin()
    d.browse("list")


PARTS = {"watch": watch, "tools": tools, "pages": pages, "rest": rest}


def story(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    PARTS[PART](d)
    d.end()
    d.writes()
    d.kept("browser-pictures")
    # What clients are told of a thread is compared elsewhere, apart from the pages in it.
    d.told = [it for it in d.told if it[0] == "conversation"]


base["Daemon"] = Daemon
if __name__ == "__main__":
    if PART:
        base["main"](story)
    # Each part begins with folders of its own.
    wrong = 0
    for part in PARTS:
        print(part, flush=True)
        wrong |= os.spawnv(os.P_WAIT, sys.executable, ["python", '"%s"' % os.path.abspath(__file__), *('"%s"' % it for it in sys.argv[1:4]), '"%s"' % os.path.join(sys.argv[4], part), part])
    sys.exit(wrong)
