"""Stands in the place of Chromium: speaks the DevTools protocol over a WebSocket, but has no pages. What it is asked is
written into a file of its own for each start, in the folder `STAND_IN_BROWSERS`.

What a page does goes by its address and by where it is pressed: element n is at (10 n, 20).
"""
import base64
import hashlib
import json
import os
import socket
import struct
import sys
import threading
import time
import zlib

folder = next(it.split("=", 1)[1] for it in sys.argv if it.startswith("--user-data-dir="))
notes = os.environ["STAND_IN_BROWSERS"]
os.makedirs(notes, exist_ok=True)
for number in range(1000):
    try:
        log = open(os.path.join(notes, "%03d" % number), "x", encoding="utf-8")
        break
    except FileExistsError:
        pass


def note(it):
    log.write(json.dumps(it) + "\n")
    log.flush()


def png(width=2, height=2):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress((b"\0" + b"\1\2\3" * width) * height)) + chunk(b"IEND", b"")


# More than three are only there to measure how fast they are passed on.
PICTURES = int(os.environ.get("STAND_IN_PICTURES", 3))
LARGE = base64.b64encode(os.urandom(150_000)).decode()
PICTURE = base64.b64encode(png()).decode()
listener = socket.create_server(("127.0.0.1", 0))
note({"arguments": sys.argv[1:], "profile": os.path.exists(os.path.join(folder, "Cookies"))})
open(os.path.join(folder, "Cookies"), "w").close()
with open(os.path.join(folder, "DevToolsActivePort.new"), "w") as file:
    file.write("%d\n/devtools/browser/one" % listener.getsockname()[1])
os.replace(file.name, os.path.join(folder, "DevToolsActivePort"))
connection = listener.accept()[0]
received = b""


def read(count):
    global received
    while len(received) < count:
        more = connection.recv(65536)
        if not more:
            os._exit(0)
        received += more
    part, received = received[:count], received[count:]
    return part


head = b""
while not head.endswith(b"\r\n\r\n"):
    head += read(1)
key = next(line.split(b":", 1)[1].strip() for line in head.split(b"\r\n") if line.lower().startswith(b"sec-websocket-key"))
accept = base64.b64encode(hashlib.sha1(key + b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11").digest())
connection.sendall(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n")
sending = threading.Lock()


def say(message):
    data = json.dumps(message).encode()
    # Long ones come in two parts, as they may.
    parts = [(0x81, data)] if len(data) < 3000 else [(0x01, data[:1500]), (0x80, data[1500:])]
    with sending:
        for first, part in parts:
            length = struct.pack(">BB", first, len(part)) if len(part) < 126 else struct.pack(">BBH", first, 126, len(part)) if len(part) < 65536 else struct.pack(">BBQ", first, 127, len(part))
            connection.sendall(length + part)


def hear():
    whole = b""
    while True:
        first, second = read(2)
        length = second & 127
        if length == 126:
            length, = struct.unpack(">H", read(2))
        elif length == 127:
            length, = struct.unpack(">Q", read(8))
        mask = read(4) if second & 128 else b"\0\0\0\0"
        part = read(length)
        if first & 15 == 8:
            os._exit(0)
        whole += bytes(it ^ mask[at % 4] for at, it in enumerate(part)) if any(mask) else part
        if first & 128:
            return json.loads(whole)


class Tab:
    def __init__(self, url, opener=None, context=None):
        self.id = "TAB%d" % (len(everything) + 1)
        everything.append(self)
        self.opener, self.context, self.held, self.dialog, self.after = opener, context, [], None, None
        self.history, self.at = [], -1
        self.went(url)

    def went(self, url):
        self.history = self.history[:self.at + 1] + [url]
        self.at += 1

    @property
    def url(self):
        return self.history[self.at]

    @property
    def title(self):
        return "" if self.url == "about:blank" else self.url.split("/")[-1].split("#")[0]

    def info(self):
        info = {"targetId": self.id, "type": "page", "title": self.title, "url": self.url, "attached": True}
        if self.opener:
            info["openerId"] = self.opener
        return info


everything, tabs, sessions, enabled, casting, logins = [], {}, {}, {}, {}, {}
discovers, downloads, contexts, streams = False, "", 0, {}


def tell(method, params, session=None):
    say({"method": method, "params": params, **({"sessionId": session} if session else {})})


def tell_all(tab, method, params, domain="Page.enable"):
    for session, of in list(sessions.items()):
        if of is tab and domain in enabled[session]:
            tell(method, params, session)


def opens(url, opener=None, context=None):
    tab = Tab(url, opener, context)
    tabs[tab.id] = tab
    if discovers:
        tell("Target.targetCreated", {"targetInfo": tab.info()})
    return tab


def closes(tab):
    del tabs[tab.id]
    for session, of in list(sessions.items()):
        if of is tab:
            del sessions[session]
            tell("Target.detachedFromTarget", {"sessionId": session, "targetId": tab.id})
            tell("Inspector.detached", {"reason": "target_closed"}, session)
    if discovers:
        tell("Target.targetDestroyed", {"targetId": tab.id})


def arrives(tab):
    frame = {"id": tab.id, "url": tab.url}
    if "lost" in tab.url:
        frame = {"id": tab.id, "url": "chrome-error://chromewebdata/", "unreachableUrl": tab.url}
    tell_all(tab, "Page.frameStartedLoading", {"frameId": tab.id})
    tell_all(tab, "Page.frameNavigated", {"frame": frame, "type": "Navigation"})
    tell_all(tab, "Page.frameNavigated", {"frame": {"id": "inner", "parentId": tab.id, "url": "about:blank"}, "type": "Navigation"})
    if discovers:
        tell("Target.targetInfoChanged", {"targetInfo": tab.info()})
    tell_all(tab, "Page.loadEventFired", {"timestamp": 1.5})
    tell_all(tab, "Page.frameStoppedLoading", {"frameId": tab.id})


def asks(tab, kind, text, written, after=None):
    tab.dialog, tab.after = kind, after
    tell_all(tab, "Page.javascriptDialogOpening", {"url": tab.url, "message": text, "type": kind, "hasBrowserHandler": False, "defaultPrompt": written})


def shows(session, number):
    """Chromium draws the next picture once it hears that this one was taken."""
    casting[session] = number
    data = LARGE if PICTURES > 3 else base64.b64encode(b"\xff\xd8picture %d" % number + b"." * (4000 if number == 2 else 7)).decode()
    tell("Page.screencastFrame", {"data": data, "metadata": {"deviceWidth": 640, "timestamp": number}, "sessionId": number}, session)


def value(it):
    return {"result": {"type": "object" if isinstance(it, (dict, list)) else "string", "value": it}}


def evaluate(tab, script):
    # What a function that stands there is called with.
    given = script.split("}")[-1].strip()
    if script == "document.title":
        return value(tab.title)
    if script.startswith("JSON.stringify([document.title"):
        return value(json.dumps([tab.title, tab.url]))
    if script.startswith("document.readyState"):
        return value("Goodbye" not in script)
    if script.startswith("document.querySelector('[data-crucible"):
        number = int(script.split('"')[1])
        return {"result": {"type": "object", "objectId": "E%d" % number} if number < 9 else {"type": "object", "value": None}}
    if "data-crucible" in script:
        text = "Hello there" if "long" not in tab.url else "ü" * 4000
        return value(json.dumps({"title": tab.title, "url": tab.url, "text": text, "elements": ['[1] link "One"', '[2] button "Two"']}))
    if ".error-code" in script:
        return value("ERR_CONNECTION_REFUSED")
    if script.startswith("((x, y, optionLimit)"):
        return {"result": {"type": "object", "objectId": "menu"} if given.startswith(")(80, 20,") else {"type": "object", "value": None}}
    if script.startswith("((words, back, on)"):
        return value([3, 2] if '"there"' in given else None)
    if script.startswith("JSON.stringify([...document.querySelectorAll('link"):
        found = {"plain": ["http://site.test/icon.png"], "strict": ["http://site.test/none.png", "http://site.test/refused.png"],
                 "inline": ["ftp://x", "data:image/png;base64,AAAA"]}
        return value(json.dumps(next((it for name, it in found.items() if name in tab.url), [])))
    if script == "location.href":
        return value(tab.url)
    if script.startswith("(async (address, kind, data)"):
        return value(PICTURE if tab.url.startswith("about:blank#") or "refused" not in script else "")
    if "crucible.frame(" in script:
        return value(True)
    if "crucible.stop()" in script:
        return value({"count": 2, "mime": "video/webm;codecs=vp9", "full": "full" in "".join(it.url for it in tabs.values())})
    if "crucible.chunk(" in script:
        return value(base64.b64encode(b"part " + script.split("(")[1].encode()).decode())
    if "globalThis.takeCopy" in script:
        return value("what was copied")
    if script == "innerWidth":
        return value(800)
    if script == "[innerWidth / 2, innerHeight / 2]":
        return value([400, 300.5])
    if script.startswith("[Math.round(scrollY)"):
        return value([600, 1400])
    if "getBoundingClientRect().height" in script:
        return value(1500.0)
    if script == "Promise.resolve(6 * 7)":
        return value(42)
    if script == "all":
        return value({"b": [1, {"d": None, "c": "ü"}], "a": {}, "e": [], "f": 1.5, "g": 1e21})
    if script == "nothing.here":
        return {"result": {"type": "object"}, "exceptionDetails": {"text": "Uncaught", "exception": {"description": "ReferenceError: nothing is not defined\n    at <anonymous>:1:1"}}}
    if script == "throw 1":
        return {"result": {"type": "number", "value": 1}, "exceptionDetails": {"text": "Uncaught 1", "exception": {"type": "number", "value": 1}}}
    return {"result": {"type": "undefined"}}


def called(object, function):
    number = int(object[1:]) if object[0] == "E" else 0
    if "getBoundingClientRect" in function and "return [place.x" in function:
        return value([10 * number, 20])
    if "this.accept" in function:
        return value(".png,image/*")
    if function.startswith("function (wanted)"):
        return value(["Two", "Three"] if number == 1 else None)
    if function.startswith("function (labelLimit, optionLimit)"):
        return value({"x": 70.25, "y": 10, "width": 100.1, "height": 20, "selectedIndex": 1, "options": [{"label": "One", "disabled": False}, {"label": "Two", "disabled": True}]})
    return {"result": {"type": "undefined"}}


def pressed(session, tab, params, answer):
    """What a press does. True if it is answered later, or was already."""
    if params.get("type") == "mouseMoved" and params.get("buttons") and "drags" in tab.url:
        tell("Input.dragIntercepted", {"data": {"items": [{"mimeType": "text/plain", "data": "x"}], "dragOperationsMask": 1}}, session)
    if params.get("type") != "mouseReleased" or params["y"] != 20:
        return False
    at = params["x"]
    if at == 20 and any("choose" in enabled[it] for it, of in sessions.items() if of is tab):
        tell_all(tab, "Page.fileChooserOpened", {"frameId": tab.id, "mode": "selectMultiple", "backendNodeId": 12}, "choose")
    if at == 30:
        asks(tab, "prompt", "Name?", "Ada", answer)
        return True
    if at == 40:
        opens("http://site.test/popup", tab.id)
    if at == 50:
        with open(os.path.join(downloads, "guid-1"), "wb") as file:
            file.write(b"downloaded " * 200000)
        tell("Browser.downloadWillBegin", {"frameId": tab.id, "guid": "guid-1", "url": tab.url, "suggestedFilename": "a file.txt"})
        tell("Browser.downloadProgress", {"guid": "guid-1", "totalBytes": 1, "receivedBytes": 0, "state": "inProgress"})
        tell("Browser.downloadProgress", {"guid": "guid-1", "totalBytes": 1, "receivedBytes": 1, "state": "completed"})
    if at == 60:
        asks(tab, "confirm", "Sure?", "", answer)
        return True
    if at == 70:
        tell_all(tab, "Runtime.bindingCalled", {"name": "crucibleInput", "payload": json.dumps({"key": "K"}), "executionContextId": 7}, "Runtime.enable")
        tell_all(tab, "Runtime.bindingCalled", {"name": "crucibleTitleTold", "payload": "", "executionContextId": 7}, "Runtime.enable")
    return False


def do(session, method, params, answer):
    """The answer, or None if it comes later or never."""
    global discovers, downloads, contexts
    tab = sessions.get(session)
    if method == "Target.setDiscoverTargets":
        discovers = True
        for it in tabs.values():
            tell("Target.targetCreated", {"targetInfo": it.info()})
    elif method == "Browser.setDownloadBehavior":
        downloads = params["downloadPath"]
    elif method == "Browser.close":
        answer({})
        note({"ends": "asked"})
        os._exit(0)
    elif method == "Target.getTargets":
        return {"targetInfos": [{"targetId": "W", "type": "service_worker", "title": "", "url": "x"}] + [it.info() for it in tabs.values() if not it.context]}
    elif method == "Target.getTargetInfo":
        return {"targetInfo": tabs[params["targetId"]].info()}
    elif method == "Target.createTarget":
        return {"targetId": opens(params["url"], None, params.get("browserContextId")).id}
    elif method == "Target.closeTarget":
        closes(tabs[params["targetId"]])
        return {"success": True}
    elif method == "Target.createBrowserContext":
        contexts += 1
        return {"browserContextId": "C%d" % contexts}
    elif method == "Target.disposeBrowserContext":
        for it in list(tabs.values()):
            if it.context == params["browserContextId"]:
                closes(it)
    elif method == "Target.attachToTarget":
        tab = tabs[params["targetId"]]
        tab.held.append(1)
        name = "%s.%d" % (tab.id, len(tab.held))
        sessions[name], enabled[name] = tab, set()
        return {"sessionId": name}
    elif method == "Target.detachFromTarget":
        sessions.pop(params["sessionId"], None)
        casting.pop(params["sessionId"], None)
    elif method == "Page.enable":
        enabled[session].add(method)
        if tab.dialog:
            tell("Page.javascriptDialogOpening", {"url": tab.url, "message": "Name?", "type": tab.dialog, "defaultPrompt": "Ada"}, session)
    elif method == "Runtime.enable":
        enabled[session].add(method)
        answer({})
        if "noisy" in tab.url or tab.url == "about:blank":
            for kind, args in (("log", [{"type": "string", "value": "starting"}, {"type": "number", "value": 3}]), ("warning", [{"type": "string", "value": "slow"}, {"type": "object", "description": "Object"}])):
                tell("Runtime.consoleAPICalled", {"type": kind, "args": args, "executionContextId": 1, "timestamp": 1}, session)
            tell("Runtime.exceptionThrown", {"timestamp": 1, "exceptionDetails": {"text": "Uncaught", "exception": {"description": "Error: broken\n    at x"}}}, session)
        return None
    elif method == "Log.enable":
        answer({})
        if "noisy" in tab.url or tab.url == "about:blank":
            tell("Log.entryAdded", {"entry": {"source": "network", "level": "error", "text": "Failed to load", "url": "http://site.test/x"}}, session)
        return None
    elif method == "Page.setInterceptFileChooserDialog":
        enabled[session].add("choose")
    elif method == "Fetch.enable":
        enabled[session].add(method)
    elif method == "Page.getFrameTree":
        return {"frameTree": {"frame": {"id": tab.id, "url": tab.url}, "childFrames": [{"frame": {"id": "inner", "parentId": tab.id}}]}}
    elif method == "Page.createIsolatedWorld":
        return {"executionContextId": 8 if params["frameId"] == "inner" else 7}
    elif method == "Page.getNavigationHistory":
        return {"currentIndex": tab.at, "entries": [{"id": 100 + at, "url": it} for at, it in enumerate(tab.history)]}
    elif method == "Page.navigateToHistoryEntry":
        tab.at = params["entryId"] - 100
        answer({})
        return arrives(tab)
    elif method == "Page.navigate":
        if "dies" in params["url"]:
            os._exit(3)
        if "login" in params["url"]:
            tell_all(tab, "Fetch.requestPaused", {"requestId": "R1", "request": {"url": params["url"]}}, "Fetch.enable")
            tell_all(tab, "Fetch.authRequired", {"requestId": "R2", "authChallenge": {"source": "Server", "origin": "http://site.test", "scheme": "basic", "realm": "Inside"}}, "Fetch.enable")
            logins[tab.id] = params["url"], answer
            return None
        tab.went(params["url"])
        answer({"frameId": tab.id, **({"errorText": "net::ERR_CONNECTION_REFUSED"} if "lost" in params["url"] else {})})
        return arrives(tab)
    elif method == "Fetch.continueWithAuth" and tab.id in logins:
        url, late = logins.pop(tab.id)
        answer({})
        tab.went(url)
        late({"frameId": tab.id})
        return arrives(tab)
    elif method == "Page.reload":
        answer({})
        return arrives(tab)
    elif method == "Page.startScreencast":
        answer({})
        return shows(session, 1)
    elif method == "Page.screencastFrameAck":
        if params["sessionId"] == casting.get(session) and casting[session] < PICTURES:
            answer({})
            return shows(session, casting[session] + 1)
    elif method == "Page.captureScreenshot":
        return {"data": PICTURE}
    elif method == "Page.handleJavaScriptDialog":
        if not tab.dialog:
            return "No dialog is showing"
        answer({})
        after, tab.dialog, tab.after = tab.after, None, None
        tell_all(tab, "Page.javascriptDialogClosed", {"result": params["accept"], "userInput": params.get("promptText", "")})
        return after({}) if after else None
    elif method == "Page.close":
        closes(tab)
    elif method == "Runtime.evaluate":
        script = params["expression"]
        if "hangs" in tab.url and "getBoundingClientRect().height" in script:
            return None
        if script == "alert()":
            return asks(tab, "alert", "Look", "", lambda _: answer({"result": {"type": "undefined"}}))
        return evaluate(tab, script)
    elif method == "Runtime.callFunctionOn":
        return called(params["objectId"], params["functionDeclaration"])
    elif method == "DOM.resolveNode":
        return {"object": {"objectId": "field"}}
    elif method == "Page.setDocumentContent" and "hang" in params["html"]:
        tab.history = ["hangs"]
        tab.at = 0
    elif method == "Input.dispatchMouseEvent" and pressed(session, tab, params, answer):
        return None
    elif method == "Network.loadNetworkResource":
        if "refused" in params["url"] and not tab.url.startswith("about:blank#"):
            return "Not allowed"
        if "none" in params["url"]:
            return {"resource": {"success": False, "httpStatusCode": 404, "stream": "404"}}
        streams["one"] = 0
        return {"resource": {"success": True, "httpStatusCode": 200, "stream": "one", "headers": {"Content-Type": "image/x-icon; charset=a"}}}
    elif method == "IO.read":
        streams["one"] = streams.get("one", 0) + 1
        return {"base64Encoded": True, "data": "AAEC", "eof": streams["one"] % 2 == 0}
    return {}


opens("about:blank")
while True:
    asked = hear()
    session, method, params, id = asked.get("sessionId", ""), asked["method"], asked.get("params", {}), asked["id"]
    note({"session": session, "method": method, "params": params})

    def answer(result, id=id, session=session):
        of = {"sessionId": session} if session else {}
        say({"id": id, "error": {"code": -32000, "message": result}, **of} if isinstance(result, str) else {"id": id, "result": result, **of})

    if session and session not in sessions:
        say({"id": id, "error": {"code": -32001, "message": "Session with given id not found."}})
        continue
    try:
        result = do(session, method, params, answer)
    except KeyError:
        result = "No target with given id found"
    if result is not None:
        answer(result)
