"""Goals, workflows, forms of MCP servers, long calls and the question after a rest, with both daemons as in agent.py.

    python follows.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>
"""
import json
import os

import agent
from agent import P, thread


def story(d):
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    for at in range(1, 5):
        d.run(command="create_thread", id=thread(at), project=P, account="claude", workdir=d.work)
    one = thread(1)
    for text in ("/goal", "/goal all tests pass", "/goal", "go on", "/goal capped", "/goal clear", "/goal clear"):
        d.send(one, text)
    d.run(command="send", thread=one, text="/goal pause")
    d.send(one, "/goal last")
    d.look(one)

    two = thread(2)
    for how in ("flow done", "flow stopped"):
        d.send(two, how)
        d.until(lambda: not d.threads[two].get("background") and d.turns[two].get("on_its_own") and d.rests(two), "its own turn is over")
    d.send(two, "brings")
    d.send(two, "picture")
    d.look(two)

    three = thread(3)

    def answers(text, *all):
        for answer in all:
            d.begins(three, text, "waiting")
            d.run(command="answer", thread=three, request=d.request(three), answer=answer)
            d.until(lambda: d.rests(three), "it goes on after %r" % answer)

    answers("form", {"answer": "choices", "choices": [["One"], ["Yes"]]}, {"answer": "deny"})
    answers("leave", {"answer": "allow"}, {"answer": "deny", "reason": "No"})
    d.send(three, "page")
    answers("return", *({"answer": "choices", "choices": [[it]]} for it in ("Compact and continue", "Keep full history", "Don't ask again")))
    d.begins(three, "return", "waiting")
    d.run(command="stop", thread=three)
    d.until(lambda: d.state(three) == "stopped", "it stopped")
    d.look(three)

    four = thread(4)
    d.run(command="send", thread=four, text="aside")
    # The first tool is over then and the second one runs, or the message would come between them in one of the two.
    steps = lambda: {it["data"]["call"]: it["data"]["state"] for _, it in d.told if isinstance(it, dict) and it.get("event") == "item" and it["data"].get("kind") == "tool" and it["data"]["thread"] == four}
    d.until(lambda: "l2" in steps() and steps().get("l1") not in (None, "running"), "the second tool runs")
    d.run(command="send", thread=four, text="and this", delivery="steer")
    d.until(lambda: d.rests(four), "it made room", 12)
    d.look(four)
    d.end()
    with open(os.path.join(d.work, "arguments")) as file:
        for line in file:
            d.told.append(("arguments", agent.plain(json.loads(line))))


if __name__ == "__main__":
    agent.main(story)
