"""Tries with the daemon in Rust and the one in Blood that a window which is there before the agents have answered learns
of their models, and has them at once the next time.

    python starting.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with the stand-ins> <folder of its own>

Windows only, takes about half a minute, and ends with 1 if something is wrong. Neither daemon can find a real agent.
"""
import os
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
exec(compile(source, "agent.py", "exec"), space)
Daemon, ROOT = space["Daemon"], space["ROOT"]
USUAL = ["opus", "sonnet", "haiku"]


def models(client):
    claude = next(it for it in client.ask("accounts")["ok"]["accounts"] if it["id"] == "claude")
    return claude.get("version"), [it["id"] for it in claude["models"]]


def window(d, capabilities):
    """Greets like a window that knows these."""
    client = d.space["Client"](greets=False)
    client.send({**d.space["hello"](1), "capabilities": capabilities})
    client.next()
    client.send({"id": 1, "call": "subscribe"})
    while client.next().get("id") != 1:
        pass
    return client


def story(d):
    d.space["ENVIRONMENT"]["STAND_IN_WAITS"] = "1.5"
    d.process, d.client, _ = d.space["start"]()
    d.leaving = False
    # An older one hangs up when it hears something it does not know, so it must not.
    old, new = window(d, ["terminals"]), window(d, ["terminals", "accounts"])
    assert models(new) == (None, USUAL), "it has answered too early: %s" % (models(new),)
    end = time.perf_counter() + 25
    while True:
        assert time.perf_counter() < end, "the models never came"
        # Waits until the daemon says something by itself.
        while new.next()["message"] != "accounts_changed":
            pass
        version, found = models(new)
        if found != USUAL:
            break
    assert version, "a version comes with them"
    old.send({"id": 2, "call": "accounts"})
    heard = []
    while (message := old.next()).get("id") != 2:
        heard.append(message["message"])
    assert "accounts_changed" not in heard, "the older window was told"
    # It writes them down a moment later.
    while not os.path.exists(os.path.join(d.data, "models.json")):
        assert time.perf_counter() < end, "the models were not kept"
        time.sleep(0.05)
    d.end()
    d.process, d.client, _ = d.space["start"]()
    again = models(d.client)
    d.end()
    assert again == (None, found), "at the next start there are %s" % (again,)
    print("%s: %s" % (d.name, found))


wrong = False
for name, program in (("rust", space["RUST"]), ("blood", space["BLOOD"])):
    d = Daemon(name, program)
    try:
        story(d)
    except Exception as error:
        wrong = True
        print("%s: %s: %s" % (name, type(error).__name__, error))
        d.process.kill()
sys.exit(wrong)
