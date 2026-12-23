"""Measures the daemon in Rust and the one in Blood while the stand-in for Claude Code works.

    python speed.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>

Windows only, takes about a minute. The folder must be empty or not there. The two take turns, so that both have the
same computer. How long a turn takes contains the stand-in, which is the same for both.
"""
import ctypes
import statistics
import time
from ctypes import wintypes

import agent

ROUNDS = 3


def used(process):
    """The seconds that a process has kept the processor busy."""
    times = [wintypes.FILETIME() for _ in range(4)]
    ctypes.windll.kernel32.GetProcessTimes(wintypes.HANDLE(int(process._handle)), *map(ctypes.byref, times))
    return sum((it.dwHighDateTime << 32) + it.dwLowDateTime for it in times[2:]) / 1e7


class Measured(agent.Daemon):
    def __init__(self, name, program):
        super().__init__(name, program)
        self.found = {}

    def note(self, what, value):
        self.found.setdefault(what, []).append(value)

    def ended(self, thread, text):
        """Sends, waits until the turn is over, and says how long that took."""
        before, begun = self.turns.get(thread, {}).get("id"), time.perf_counter()
        self.run(command="send", thread=thread, text=text)
        self.over(thread, before)
        return time.perf_counter() - begun

    def over(self, thread, before):
        self.until(lambda: self.turns.get(thread, {}).get("id") != before and self.state(thread) == "finished", "a turn is over", 60)

    def round(self, at):
        memory = lambda: self.space["private_megabytes"](self.process)
        self.begin()
        if at == 0:
            self.run(command="add_project", id=agent.P, name="One", root=self.work)
            self.run(command="trust_project", project=agent.P, trusted=True)
        threads = [agent.thread(at * 10 + it) for it in range(1, 9)]
        for it in threads:
            self.run(command="create_thread", id=it, project=agent.P, account="claude", workdir=self.work)
        one = threads[0]
        self.note("first turn, ms", self.ended(one, "Hello") * 1e3)
        busy, times = used(self.process), [self.ended(one, "Hello") for _ in range(100)]
        self.note("another turn, ms", statistics.median(times) * 1e3)
        self.note("work for a turn, ms", (used(self.process) - busy) * 10)
        self.words, busy = "", used(self.process)
        self.note("20000 pieces at once, s", self.ended(one, "long20000"))
        self.note("work for them, s", used(self.process) - busy)
        assert self.words.endswith("word 19999 ") and len(self.words.split()) == 40000, "words are missing"
        for it in threads:
            self.ended(it, "Hello")
        time.sleep(0.5)
        self.note("memory with 8 agents, MB", memory())
        busy, before = used(self.process), {it: self.turns[it]["id"] for it in threads}
        begun = time.perf_counter()
        for it in threads:
            self.run(command="send", thread=it, text="long400 slowly")
        for it in threads:
            self.over(it, before[it])
        self.note("work while 8 agents speak, % of a core", (used(self.process) - busy) / (time.perf_counter() - begun) * 100)
        busy = used(self.process)
        time.sleep(2)
        self.note("work while 8 agents rest, % of a core", (used(self.process) - busy) / 2 * 100)
        self.client.ask("shutdown")
        self.process.wait(20)


def main():
    both = [Measured("rust", agent.RUST), Measured("blood", agent.BLOOD)]
    for at in range(ROUNDS):
        for it in both:
            it.round(at)
    print("%-42s %9s %9s" % ("", "Rust", "Blood"))
    for what in both[0].found:
        print("%-42s %9.2f %9.2f" % (what, *(statistics.median(it.found[what]) for it in both)))


main()
