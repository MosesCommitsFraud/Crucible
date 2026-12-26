"""Asks the daemon in Rust and the one in Blood about accounts and their settings, and compares what they say.

    python accounts.py <crucibled.exe in Rust> <crucibled.exe in Blood> <folder with the stand-ins> <folder of its own>

Windows only, takes a few seconds, and ends with 1 if something differs. Neither daemon can find a real agent.
"""
import json
import os
import re
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
if __name__ == "__main__":
    source = open(os.path.join(HERE, "agent.py"), encoding="utf-8").read()
    space = {"__name__": "agent", "__file__": os.path.join(HERE, "agent.py")}
    exec(compile(source, "agent.py", "exec"), space)
    Daemon, ROOT = space["Daemon"], space["ROOT"]


def even(d, it):
    it = d.even(it)
    text = json.dumps(it, ensure_ascii=False, sort_keys=True)
    for name in sorted(d.made, key=len, reverse=True):
        text = text.replace(name, "<%d>" % d.made.index(name))
    return json.loads(text)


def story(d):
    d.made, d.heard = [], []
    d.begin()

    def ask(call, **more):
        d.at += 1
        d.client.send({"id": 100000 + d.at, "call": call, **more})
        while (answer := d.client.next()).get("id") != 100000 + d.at:
            pass
        answer.pop("id")
        found = answer.get("ok", {})
        # Ids are made by chance, and accounts are listed by them.
        found.get("accounts", []).sort(key=lambda it: (it["name"], it["id"]))
        if call == "add_account":
            # The daemon in Rust does not wait here until the program was asked.
            for it in found.get("accounts", []):
                for key in ("email", "plan", "limits", "limits_at", "signs_out", "signs_in", "unchecked", "version", "same_as", "models", "problem", "signed_out"):
                    it.pop(key, None)
        if found.get("checked"):
            found["checked"] = "a time"
        d.heard.append((json.dumps([call, more]), answer))
        return answer

    def ids(answer):
        return [it["id"] for it in answer.get("ok", {}).get("accounts", [])]

    def add(**more):
        before = set(ids(d.client.ask("accounts")))
        answer = ask("add_account", **more)
        new = [it for it in ids(answer) if it not in before]
        d.made += new
        return new[0] if new else None

    ask("check_accounts")
    ask("check_limits")
    for call in ("upkeep", "prices"):
        ask(call)
    ask("set_upkeep", upkeep={"every": 60, "updates": False, "installs": True})
    ask("set_prices", prices={"own": {"fable": {"input": 1, "output": 2.5}}, "counts_as": {"a": "fable"}})
    ask("set_prices", prices={"own": {}, "counts_as": {"a": "b", "b": "a"}})
    ask("set_prices", prices={"own": {"x": {"input": -1, "output": 2}}, "counts_as": {}})

    # More logins of the same agent.
    second = add(provider="claude")
    third = add(provider="claude", name=" Work ")
    add(provider="claude", name="Work")
    add(provider="nobody", name="x")
    add(provider="grok", name="x")
    add(provider="claude", name="Named", account="my-own_1")
    for id in ("1st", "a b", "acp", "claude", "my-own_1"):
        add(provider="claude", name="Other", account=id)
    add(provider="codex", name="Bad", setup={"window": "5"})
    add(provider="codex", name="Good", setup={"color": "#2563eb", "arguments": "--a 'b c'"})
    for account, name in ((second, "Home"), (second, "Work"), (second, ""), (third, "Work"), ("claude", "Mine"), ("claude", "Home"), ("claude", ""), ("nobody", "x")):
        ask("rename_account", account=account, name=name)

    # What is set for one.
    secret = {"name": " TOKEN ", "value": "hush", "secret": True}
    model = {"id": "claude-own", "name": "My own"}
    good = {"variables": [secret, {"name": "PLAIN", "value": "x"}], "models": [model], "hidden": ["haiku"], "starred": ["opus"], "order": ["opus", "sonnet"], "window": "200000", "idle": "never"}
    ask("set_up_account", account="claude", setup=good)
    ask("set_up_account", account="claude", setup={**good, "variables": [{"name": "TOKEN", "value": "", "secret": True}], "color": "#ABCDEF"})
    for bad in ({"variables": [{"name": "A B"}]}, {"variables": [{"name": "A"}, {"name": "A"}]}, {"variables": [{"name": "A=B"}]}, {"window": "99999"}, {"window": "x"},
                {"color": "blue"}, {"color": "#12345g"}, {"models": [model, model]}, {"models": [{"id": " a", "name": ""}]}, {"arguments": "--a 'b"}):
        ask("set_up_account", account="claude", setup=bad)
    ask("set_up_account", account="nobody", setup={})
    ask("set_up_account", account=second, setup={"program": os.path.join(d.work, "nothing here")})
    ask("set_up_account", account=third, setup={"off": True, "projects": {space["P"]: True}})
    ask("set_up_account", account=third, setup={"off": True})
    # The daemon in Rust asks the program at its start also if nobody uses it.
    for account in (second, third):
        ask("set_up_account", account=account, setup={})
    ask("check_accounts")

    # Claude Code deletes conversations after 30 days, unless the settings of an account say otherwise.
    def settings(account, text=None):
        path = os.path.join(d.data, "accounts", account, "settings.json")
        if text is not None:
            with open(path, "w", encoding="utf-8", newline="") as file:
                file.write(text)
        d.heard.append(("settings", open(path, encoding="utf-8", newline="").read() if os.path.exists(path) else None))

    settings(second)
    for text in ('{\r\n  "model": "opus",\r\n  "a": {"cleanupPeriodDays": 5}\r\n}\r\n', '{"cleanupPeriodDays": 7}', "{}", "", '{"model": ', "[]"):
        settings(second, text)
        d.end()
        d.begin()
        settings(second)
    d.heard.append(("the usual account", [it for _, _, names in os.walk(os.path.join(ROOT, d.name, "home")) for it in names if it == "settings.json"]))
    # One from before.
    os.remove(os.path.join(d.data, "accounts", third, "settings.json"))

    # They are there again after a restart.
    d.end()
    d.begin()
    settings(third)
    ask("check_accounts")
    ask("prices")
    ask("upkeep")
    ask("set_up_account", account="claude", setup={})
    ask("sign_out_account", account="grok")
    ask("sign_out_account", account="nobody")
    ask("sign_out_account", account="claude")

    # An account with threads stays.
    d.run(command="add_project", id=space["P"], name="p", root=d.work)
    thread = space["number"](2, 1)
    d.run(command="create_thread", id=thread, project=space["P"], account=second, workdir=d.work)
    ask("remove_account", account=second)
    d.run(command="set_state", thread=thread, state="archived")
    # A program that was just ended may hold a file for a moment longer.
    held = open(os.path.join(d.data, "accounts", third, "settings.json"), encoding="utf-8")
    for id in (second, third, "claude", "nobody"):
        ask("remove_account", account=id)
    time.sleep(0.5)
    held.close()
    # Nobody waits for the folders, as there may be much in them.
    for _ in range(100):
        if not any(os.path.exists(os.path.join(d.data, "accounts", id)) for id in (second, third)):
            break
        time.sleep(0.1)
    d.end()
    for name in ("accounts.json", "providers.json"):
        with open(os.path.join(d.data, name), encoding="utf-8") as file:
            d.heard.append((name, json.load(file)))
    d.heard.append(("folders", len(os.listdir(os.path.join(d.data, "accounts")))))


def main():
    if os.path.exists(ROOT) and os.listdir(ROOT):
        sys.exit("%s is not empty" % ROOT)
    wrong = []
    told = []
    for name, program in (("rust", space["RUST"]), ("blood", space["BLOOD"])):
        d = Daemon(name, program)
        try:
            story(d)
        except Exception as error:
            wrong.append("%s: %s: %s" % (name, type(error).__name__, error))
            d.process.kill()
        told.append([(even(d, what), even(d, it)) for what, it in d.heard])
        with open(os.path.join(ROOT, name + ".txt"), "w", encoding="utf-8") as file:
            for what, it in told[-1]:
                file.write("%s\n%s\n" % (what, json.dumps(it, ensure_ascii=False, indent=1, sort_keys=True)))
    print("\n".join(wrong) or "both answered everything")
    differ = [one[0] for one, other in zip(*told) if one != other]
    print("%d and %d answers, %s" % (len(told[0]), len(told[1]), "all the same" if told[0] == told[1] else "and these DIFFER:\n" + "\n".join(map(str, differ))))
    sys.exit(bool(wrong) or told[0] != told[1])


if __name__ == "__main__":
    main()
