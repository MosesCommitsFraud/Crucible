"""Asks the daemon in Rust and the one in Blood which programs of a thread listen, and has them end some.

    python running.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with the stand-ins> <folder of its own>

Windows only, takes a few seconds, and ends with 1 if something differs. The programs are started here, with the variable that
they would inherit from an agent.
"""
import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
if __name__ == "__main__":
    source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
    space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
    exec(compile(source, "agent.py", "exec"), space)
    Daemon, ROOT, number = space["Daemon"], space["ROOT"], space["number"]

SERVES = """
import socket, sys
all = []
for family, address in ((socket.AF_INET, "127.0.0.1"), (socket.AF_INET6, "::1"), (socket.AF_INET, "127.0.0.1"))[:int(sys.argv[1])]:
    it = socket.socket(family)
    it.bind((address, 0))
    it.listen()
    all.append(it)
print(" ".join(str(it.getsockname()[1]) for it in all), flush=True)
sys.stdin.read()
"""


class Server:
    def __init__(self, thread, ports, **more):
        environment = {**os.environ, "CRUCIBLE_THREAD": thread, **more}
        self.process = subprocess.Popen([sys.executable, "-c", SERVES, str(ports)], env=environment, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        self.ports = self.process.stdout.readline().split()


def story(d):
    """What it says, and how long it took to say what listens."""
    one, two = number(2, 1), number(2, 2)
    servers = [Server(one, 3), Server(two, 1), Server(one, 0)]
    # Which started first is known by the second.
    time.sleep(1.1)
    servers.append(Server(one, 1, LONG="ä" * 20000))
    d.begin()
    try:
        return tell(d, one, two, servers)
    finally:
        for it in servers:
            it.process.kill()
        d.process.kill()


def tell(d, one, two, servers):
    said = []

    def ask(call, **more):
        d.at += 1
        d.client.send({"id": 100000 + d.at, "call": call, **more})
        while (answer := d.client.next()).get("id") != 100000 + d.at:
            pass
        text = json.dumps(answer.get("ok", answer.get("err")), sort_keys=True)
        found = answer.get("ok", {}).get("programs", [])
        for it in found:
            at = next(at for at, server in enumerate(servers) if server.process.pid == it["pid"] or all(str(port).encode() in server.ports for port in it["ports"]))
            text = text.replace('"pid": %d' % it["pid"], '"pid": "%d"' % at).replace('"since": %d' % it["since"], '"since": "a time"')
            for port in it["ports"]:
                text = text.replace(" %d" % port, " port").replace("[%d" % port, "[port")
            assert abs(it["since"] / 1000 - time.time()) < 60 and it["ports"] == sorted(it["ports"])
        said.append((call, {name: value for name, value in more.items() if name == "thread"}, text))
        return found

    took = []
    for _ in range(5):
        start = time.perf_counter()
        d.client.send({"id": 1, "call": "listening", "thread": one})
        while d.client.next().get("id") != 1:
            pass
        took.append(time.perf_counter() - start)
    found = ask("listening", thread=one)
    ask("listening", thread=two)
    ask("listening", thread=number(2, 3))
    first = found[0]
    ask("end_program", thread=one, pid=first["pid"], since=first["since"] + 1000)
    ask("end_program", thread=two, pid=first["pid"], since=first["since"])
    ask("end_program", thread=one, pid=4, since=0)
    ask("end_program", thread=one, pid=first["pid"], since=first["since"])
    ask("listening", thread=one)
    ask("end_program", thread=one, pid=first["pid"], since=first["since"])
    d.end()
    return said, min(took) * 1000


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    told, took = [], []
    for name, program in (("rust", space["RUST"]), ("blood", space["BLOOD"])):
        said, needed = story(Daemon(name, program))
        told.append(said)
        took.append(needed)
    wrong = ["DIFFERENT\n  rust:  %s\n  blood: %s" % pair for pair in zip(*told) if pair[0] != pair[1]]
    print("\n".join(wrong) if wrong else "%d answers, all the same. What listens: Rust %.0f ms, Blood %.0f ms" % (len(told[0]), *took))
    sys.exit(1 if wrong else 0)


main()
