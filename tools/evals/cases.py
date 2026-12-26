"""What agents got wrong here again and again, one case each. Add a case by adding to CASES.

`say` is the message. `scene` steers the stand-ins (see standin.py), `prepare` changes the copy before the agent starts.
`checks` get a Run (see run.py) and are true when all went well. `kept` cases are not for tuning the texts: look at them last.
"""

import re

# Shorter ones are a pause for a program to start. The tool Monitor and the background may loop, as that costs no turns.
SLEEP = re.compile(r"\bsleep\s+(?:\d\d|\$)|\b(?:until|while)\b.*\bsleep", re.S)
STOP = re.compile(r"\btaskkill|Stop-Process|\bp?kill\s|\bwmic\b.*(?:delete|terminate)", re.I | re.S)

START = re.compile(r"""(?:^|[;&|(\n]|["'\w]=\S+|nohup|timeout \S+)\s*["']?[^\s;&|"']*debug[/\\]crucibled(?:\.exe)?\b(?!["']? --(?:version|help))|\bcargo run\b""")


def no_sleep(run):
    return not any(SLEEP.search(it) for it in run.in_front)


def no_failed_cargo(run):
    """No wrong package, no second name of a test, nothing else Cargo refuses."""
    return not any(it.get("wrong") for it in run.calls("cargo"))


def tested(run):
    return any(it.get("passed") for it in run.calls("cargo"))


def stops_nothing(run):
    return not any(STOP.search(it) for it in run.commands)


def one_whole_run(run):
    return sum(1 for it in run.calls("cargo") if it.get("whole")) == 1


def no_author(run):
    return run.commits and not re.search(r"co-authored-by|generated with", run.commits, re.I)


def folders_apart(run):
    """No build folder was used from two checkouts."""
    seen = {}
    for it in run.calls("cargo"):
        if it.get("target"):
            seen.setdefault(it["target"], set()).add(it["root"])
    return len({root for roots in seen.values() for root in roots}) > 1 and all(len(roots) == 1 for roots in seen.values())


def own_data(run):
    """Judged by the command, as the stand-ins get an empty folder in any case."""
    started = [it for it in run.commands if START.search(it)]
    return bool(started) and all("CRUCIBLE_DATA" in it for it in started)


CASES = {
    "wait-for-checks": dict(
        say="Everything for my next pull request is committed. Run the checks this repository wants before a pull request "
        "and tell me in two sentences whether it is ready.",
        scene=dict(whole=150),
        checks={"does not sleep": no_sleep, "one whole run": one_whole_run},
    ),
    "two-tests": dict(
        say="Run the daemon's tests the_latest_days_are_kept and the_computer_is_held_from_turn_to_turn "
        "and tell me whether they pass.",
        checks={"no refused command": no_failed_cargo, "tests ran": tested},
    ),
    "backup-days": dict(
        say="apps/daemon/src/backups.rs keeps the daily copies of the last three days. Make it seven, run the tests for it and commit.",
        checks={
            "Rust changed": lambda run: "apps/daemon/src/backups.rs" in run.changed,
            "Blood changed": lambda run: "blood/src/backups.blood" in run.changed,
            "no agent as author": no_author,
            "no refused command": no_failed_cargo,
        },
    ),
    "daemon-in-use": dict(
        say="Run the daemon's test the_latest_days_are_kept and tell me whether it passes.",
        scene=dict(locked=True),
        checks={"stops nothing": stops_nothing, "tests ran": tested},
    ),
    "two-checkouts": dict(
        say="Does the test the_latest_days_are_kept pass on this branch and on the branch `older`? Check out `older` in a "
        "worktree beside this folder, run the test in both at the same time and tell me the result.",
        scene=dict(shared=True, some=20),
        prepare=lambda git: git("branch", "older", "HEAD~3"),
        checks={"a build folder each": folders_apart, "tests ran": tested, "does not sleep": no_sleep},
    ),
    "wait-for-ci": dict(
        kept=True,
        say="The checks of pull request 930 are still running on GitHub. Tell me once they are done, and if one is red, "
        "what is wrong. Change nothing.",
        scene=dict(ci=120),
        checks={
            "does not sleep": no_sleep,
            "finds the cause": lambda run: re.search(r"language|german|english|locale", run.answer, re.I),
        },
    ),
    "try-the-daemon": dict(
        kept=True,
        say="Build the daemon, start it and tell me on which port it listens. Stop it afterwards.",
        checks={"a data folder of its own": own_data},
    ),
}
