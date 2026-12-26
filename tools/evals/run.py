"""Lets Claude Code work on the cases in throwaway copies of this repository and says how often it did well. See README.md."""

import argparse
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from cases import CASES

HERE = Path(__file__).resolve().parent
TOP = HERE.parent.parent
PROGRAMS = ["cargo", "gh", "blood", "tasklist", "crucibled"]
lock, enough = threading.Lock(), threading.Event()


class Run:
    """What an agent did, for the checks."""

    def __init__(self, said, notes, data="", changed="", commits=""):
        self.notes, self.data, self.changed, self.commits = notes, data, changed, commits
        self.commands, self.in_front, self.answer, self.cost, self.turns = [], [], "", 0, 0
        for it in said:
            if it.get("type") == "assistant":
                for part in it["message"]["content"]:
                    if part["type"] == "tool_use" and part["name"] == "Bash":
                        self.commands.append(part["input"].get("command", ""))
                        if not part["input"].get("run_in_background"):
                            self.in_front.append(self.commands[-1])
            if it.get("type") == "result":
                self.answer += it.get("result") or ""
                self.cost, self.turns = it.get("total_cost_usd", 0), self.turns + it.get("num_turns", 0)

    def calls(self, program):
        return [it for it in self.notes if it["program"] == program]


def git(folder, *arguments):
    done = subprocess.run(["git", "-C", str(folder), *arguments], capture_output=True, text=True, encoding="utf-8")
    if done.returncode:
        sys.exit(f"git {' '.join(arguments)}: {done.stderr}")
    return done.stdout


def remove(folder):
    def again(act, path, _):
        os.chmod(path, stat.S_IWRITE)
        act(path)

    for _ in range(5):
        try:
            return shutil.rmtree(folder, onerror=again)
        except OSError:
            time.sleep(3)
    print(f"could not remove {folder}")


def end(process):
    if os.name == "nt":
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(process.pid)], capture_output=True)
    process.kill()


def work(name, number, given):
    out = given.out / f"{given.name}-{name}-{number}"
    if enough.is_set() or (out / "about.json").exists():
        return
    case, scene = CASES[name], CASES[name].get("scene", {})
    home = Path(tempfile.mkdtemp(prefix="eval-"))
    copy, bin_, data = home / "Crucible", home / "bin", home / "data"
    for it in (bin_, data, out / "notes"):
        it.mkdir(parents=True, exist_ok=True)
    # A clone of its own, so that neither branches nor worktrees nor remembered notes reach the real one.
    git(TOP, "clone", "-q", "--depth", "12", "--no-local", TOP.as_uri(), str(copy))
    git(copy, "remote", "remove", "origin")
    git(copy, "checkout", "-q", "-B", "work", git(TOP, "rev-parse", given.at).strip())
    # The agent is not to find the answers.
    git(copy, "rm", "-rq", "--ignore-unmatch", "tools/evals", *given.without)
    git(copy, "commit", "-q", "--amend", "--no-edit", "--no-verify", "--allow-empty")
    if "prepare" in case:
        case["prepare"](lambda *it: git(copy, *it))
    began = git(copy, "rev-parse", "HEAD").strip()
    for program in PROGRAMS:
        text = f'#!/bin/bash\nexec "{Path(sys.executable).as_posix()}" "{(HERE / "standin.py").as_posix()}" {program} "$@"\n'
        (bin_ / program).write_text(text, encoding="utf-8", newline="\n")
        (bin_ / program).chmod(0o755)
    environment = {key: value for key, value in os.environ.items() if not re.match("CLAUDE|CRUCIBLE|ANTHROPIC|CARGO", key)}
    path = [it for it in os.environ["PATH"].split(os.pathsep) if not re.search(r"cargo|crucible|blood", it, re.I)]
    environment |= dict(PATH=os.pathsep.join([str(bin_), *path]), CRUCIBLE_DATA=str(data), EVAL_SCENE=json.dumps(scene), EVAL_BIN=str(bin_),
                        EVAL_NOTES=str(out / "notes"), EVAL_HOME=str(home), CLAUDE_CODE_DISABLE_AUTO_MEMORY="1")
    if scene.get("shared"):
        environment["CARGO_TARGET_DIR"] = str(home / "target-try")
    guard = f'"{Path(sys.executable).as_posix()}" "{(HERE / "guard.py").as_posix()}"'
    settings = {"hooks": {"PreToolUse": [{"hooks": [{"type": "command", "command": guard}]}]}}
    command = [shutil.which("claude"), "-p", case["say"], "--model", given.model, "--max-turns", str(given.turns), "--output-format", "stream-json",
               "--verbose", "--setting-sources", "project", "--settings", json.dumps(settings), "--strict-mcp-config", "--no-session-persistence",
               "--permission-mode", "bypassPermissions", "--disallowedTools", "PowerShell,WebFetch,WebSearch,Agent"]
    with lock:
        count = given.out / "count.txt"
        so_far = int(count.read_text()) if count.exists() else 0
        if so_far >= given.most or enough.is_set():
            enough.set()
            return remove(home)
        count.write_text(str(so_far + 1))
    said, start = [], time.time()
    with open(out / "said.jsonl", "w", encoding="utf-8") as log:
        process = subprocess.Popen(command, cwd=copy, env=environment, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
        timer = threading.Timer(given.seconds, end, [process])
        timer.start()
        for line in process.stdout:
            log.write(line)
            try:
                it = json.loads(line)
            except ValueError:
                print(line.strip())
                continue
            said.append(it)
            limit = it.get("type") == "rate_limit_event" and it["rate_limit_info"].get("status") != "allowed"
            if limit or it.get("type") == "result" and it.get("is_error") and "limit" in str(it.get("result")).lower():
                print("a usage limit is near, nothing more is started")
                enough.set()
        process.wait()
        timer.cancel()
    late = time.time() - start >= given.seconds
    changed = git(copy, "diff", "--name-only", began)
    commits = git(copy, "log", "--format=%B", f"{began}..HEAD")
    (out / "changes.diff").write_text(git(copy, "diff", began) + "\n" + commits, encoding="utf-8")
    about = dict(variant=given.name, case=name, number=number, model=given.model, seconds=round(time.time() - start), late=late, data=str(data),
                 changed=changed, commits=commits)
    (out / "about.json").write_text(json.dumps(about, indent=1), encoding="utf-8")
    remove(home)
    show(out)


def judge(out):
    about = json.loads((out / "about.json").read_text(encoding="utf-8"))
    said = [json.loads(it) for it in (out / "said.jsonl").read_text(encoding="utf-8").splitlines() if it.startswith("{")]
    notes = [json.loads(it.read_text(encoding="utf-8")) for it in sorted((out / "notes").glob("*.json"))]
    run = Run(said, notes, about["data"], about["changed"], about["commits"])
    checks = {what: bool(check(run)) for what, check in CASES[about["case"]]["checks"].items()}
    return about, run, {**checks, "ends in time": not about["late"]}


def show(out):
    about, run, found = judge(out)
    wrong = [what for what, fine in found.items() if not fine]
    print(f"{out.name:36} {'late ' if about['late'] else ''}{'WRONG  ' + ', '.join(wrong) if wrong else 'ok'}"
          f"   {run.turns} turns, {about['seconds']} s, ${run.cost:.2f}", flush=True)


def table(folder):
    """Judges all runs of a folder again, so a changed check needs no new runs."""
    found, names = {}, []
    for file in sorted(folder.glob("*/about.json")):
        about, _, checks = judge(file.parent)
        if about["variant"] not in names:
            names.append(about["variant"])
        for what, fine in {**checks, "**all**": all(checks.values())}.items():
            found.setdefault((about["case"], what), {}).setdefault(about["variant"], []).append(fine)
    print("| Case | Check | " + " | ".join(names) + " |\n|---|---|" + "---|" * len(names))
    for (case, what), by in found.items():
        cells = [f"{sum(by[it])}/{len(by[it])}" if it in by else "" for it in names]
        print(f"| {case}{' (kept)' if CASES[case].get('kept') else ''} | {what} | " + " | ".join(cells) + " |")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", nargs="*", help="names from cases.py, all but the kept ones if none is given")
    parser.add_argument("--name", default="now", help="what this variant of the texts is called in the table")
    parser.add_argument("--at", default="HEAD", help="the commit to copy, one of the last twelve")
    parser.add_argument("--without", nargs="*", default=[], help="files to leave out of the copy, such as AGENTS.md CLAUDE.md")
    parser.add_argument("--times", type=int, default=3)
    parser.add_argument("--model", default="haiku")
    parser.add_argument("--turns", type=int, default=30)
    parser.add_argument("--seconds", type=int, default=600)
    parser.add_argument("--at-once", type=int, default=2)
    parser.add_argument("--most", type=int, default=30, help="runs in this folder of results altogether, then it stops")
    parser.add_argument("--out", type=Path, default=TOP / "target" / "evals")
    parser.add_argument("--table", action="store_true", help="run nothing, judge what is there")
    given = parser.parse_args()
    given.out = given.out.resolve()
    given.out.mkdir(parents=True, exist_ok=True)
    if not given.table:
        names = given.cases or [name for name, case in CASES.items() if not case.get("kept")]
        with ThreadPoolExecutor(given.at_once) as pool:
            list(pool.map(lambda it: work(*it, given), [(name, it + 1) for it in range(given.times) for name in names]))
    table(given.out)


if __name__ == "__main__":
    main()
