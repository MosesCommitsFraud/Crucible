"""Goes back in conversations, branches off from them and sends files, with both daemons as in agent.py.

    python branches.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with stand_in.rs built as claude.exe> <folder of its own>
"""
import json
import os
import shutil
import subprocess
import sys

import agent
from agent import P, number, thread

PNG = bytes.fromhex("89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c4890000000d49444154789c6360000002000001e221bc330000000049454e44ae426082")


def turns(d, at):
    """The ids of the turns that began, in their order."""
    all = []
    for what, it in d.told:
        if what == "event" and it["event"] == "turn" and it["data"]["thread"] == at and it["data"]["id"] not in all:
            all.append(it["data"]["id"])
    return all


def story(d):
    d.space["ENVIRONMENT"]["PATH"] += ";" + os.path.dirname(shutil.which("git"))
    for order in (["init", "-q", "-b", "main"], ["-c", "user.name=A", "-c", "user.email=a@example.com", "commit", "-q", "--allow-empty", "-m", "First"]):
        subprocess.run(["git", "-C", d.work, *order], check=True)
    d.begin()
    d.run(command="add_project", id=P, name="One", root=d.work)
    d.run(command="trust_project", project=P, trusted=True)
    for at in range(1, 7):
        d.run(command="create_thread", id=thread(at), project=P, account="claude", workdir=d.work)
    one = thread(1)
    d.run(command="go_back", thread=one, turn=number(3, 1))
    for text in ("Remember blue", "Which colour?", "And now?"):
        d.send(one, text)
    known = turns(d, one)
    d.run(command="go_back", thread=one, turn=number(3, 1))
    d.run(command="go_back", thread=one, turn=known[1])
    d.run(command="go_back", thread=one, turn=None)
    d.run(command="go_back", thread=one, turn=known[1])
    d.send(one, "Which colour then?")
    d.look(one)
    d.send(one, "Still?")

    first = turns(d, one)
    # A copy in the same folder, one from an earlier point, and a side chat.
    copy, early, side, apart = (thread(at) for at in (11, 12, 13, 14))
    d.run(command="fork", id=copy, thread=one)
    d.look(copy)
    d.run(command="merge_back", thread=copy)
    d.run(command="merge_back", thread=one)
    d.run(command="fork", id=early, thread=one, before=first[-1])
    d.send(early, "From here")
    d.look(early)
    d.run(command="fork", id=side, thread=one, side=True)
    d.send(side, "Beside it")
    d.run(command="merge_back", thread=side)
    d.run(command="fork", id=thread(15), thread=copy)
    d.run(command="fork", id=apart, thread=one, branch="crucible/apart")
    d.send(apart, "In a place of its own")
    d.send(copy, "Only here")
    d.run(command="merge_back", thread=copy)
    d.send(one, "What came back?")
    d.look(one)

    two = thread(2)
    picture, words = os.path.join(d.work, "a.png"), os.path.join(d.work, "b.txt")
    open(picture, "wb").write(PNG)
    open(words, "w").write("words")
    image, file = {"name": "a.png", "path": picture, "image": True}, {"name": "b.txt", "path": words}
    d.send(two, " ", attachments=[image])
    d.send(two, "Look", attachments=[file, image, file])
    d.begins(two, "hang", "running")
    d.run(command="send", thread=two, text="", attachments=[file])
    d.until(lambda: len(d.threads[two].get("queue", [])) == 1, "it waits")
    d.run(command="change_queued", thread=two, turn=d.threads[two]["queue"][0]["turn"], text="", attachments=[image])
    d.run(command="send", thread=two, text="Steer", delivery="steer", attachments=[file])
    d.run(command="go_back", thread=two, turn=turns(d, two)[0])
    d.run(command="fork", id=thread(16), thread=two)
    d.run(command="stop", thread=two)
    d.until(lambda: d.state(two) == "stopped", "it stopped")
    d.look(two)

    # Two work in the same folder at once.
    three, four = thread(3), thread(4)
    d.begins(three, "hang", "running")
    d.begins(four, "steer", "running")
    d.run(command="send", thread=four, text="and this", delivery="steer")
    d.until(lambda: d.rests(four), "it was steered")
    d.run(command="stop", thread=three)
    d.until(lambda: d.state(three) == "stopped", "it stopped")
    d.look(three)

    # The daemon in Rust begins a new session after these.
    six = thread(6)
    d.send(six, "Look", attachments=[{**image, "path": picture + "x"}])
    d.send(six, "Look", attachments=[{**image, "path": words}])

    five = thread(5)
    d.send(five, "See [Remember blue](thread:%s) and [a \\[b\\]](lines:3-4:src/a.rs), [said](answer:%s:why%%3F)" % (one, number(4, 1)))
    d.end()
    with open(os.path.join(d.work, "arguments")) as file:
        for line in file:
            d.told.append(("arguments", agent.plain(json.loads(line))))


if __name__ == "__main__":
    agent.main(story)
