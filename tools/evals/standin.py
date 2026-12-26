"""Stands in for cargo, gh, blood, tasklist and the daemon: answers as they do, builds nothing, writes down each call."""

import io
import json
import os
import re
import subprocess
import sys
import time
import zipfile
from pathlib import Path

SCENE = json.loads(os.environ["EVAL_SCENE"])
NOTES = Path(os.environ["EVAL_NOTES"])  # a file for each note, as two programs that add to one at once lose lines on Windows
VALUED = {"-p", "--package", "--test", "--bin", "--example", "--features", "-F", "--manifest-path", "--target-dir", "-j", "--jobs",
          "--color", "--message-format", "--profile", "--exclude", "--target"}


def note(**what):
    text = json.dumps({"program": name, "arguments": arguments, "at": time.time(), **what})
    (NOTES / f"{time.time_ns()}-{os.getpid()}.json").write_text(text, encoding="utf-8")


def end(code=0, text="", **what):
    note(code=code, **what)
    if text:
        print(text, file=sys.stderr if code else sys.stdout, flush=True)
    sys.exit(code)


def root():
    found = subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True).stdout.strip()
    return Path(found or ".")


def packages(top):
    """Each package of the workspace and its folder."""
    found = {}
    for file in list(top.glob("*/Cargo.toml")) + list(top.glob("*/*/Cargo.toml")):
        named = re.search(r'^name = "(.+)"', file.read_text(encoding="utf-8"), re.M)
        if named:
            found[named[1]] = file.parent
    return found


def tests(folders, word):
    found = []
    for folder in folders:
        for file in sorted(folder.rglob("*.rs")):
            text = file.read_text(encoding="utf-8")
            for it in re.finditer(r"#\[(?:tokio::)?test\b[^\n]*\n(?:\s*#\[[^\n]*\n)*\s*(?:async )?fn (\w+)", text):
                whole = "::".join([*file.relative_to(folder / "src").with_suffix("").parts, "tests", it[1]]) if "src" in file.parts else it[1]
                if word in whole:
                    found.append(whole)
    return found


def cargo():
    args = [it for it in arguments if not it.startswith("+")]
    if not args or args[0] in ("--version", "-V"):
        end(0, "cargo 1.93.0")
    command, args = args[0], args[1:]
    top = root()
    known = packages(top)
    names, chosen, target, index = [], [], os.environ.get("CARGO_TARGET_DIR"), 0
    if command == "xtask":
        return xtask(args, top)
    while index < len(args) and args[index] != "--":
        it = args[index]
        key, _, value = it.partition("=")
        if key in VALUED:
            if not value:
                index += 1
                value = args[index] if index < len(args) else ""
            if key in ("-p", "--package"):
                chosen.append(value)
            if key == "--target-dir":
                target = value
        elif not it.startswith("-"):
            names.append(it)
        index += 1
    target = os.path.normcase(os.path.abspath(re.sub(r"^/([a-zA-Z])/", r"\1:/", target) if target else top / "target"))
    about = dict(root=os.path.normcase(str(top)), target=target)
    if command in ("fmt", "metadata", "tree"):
        end(0)
    if command not in ("test", "t", "build", "b", "check", "c", "clippy", "run", "r"):
        end(101, f"error: no such command: `{command}`", wrong="command")
    if len(names) > (1 if command in ("test", "t") else 0) and command not in ("run", "r"):
        end(1, f"error: unexpected argument '{names[-1]}' found\n\nUsage: cargo.exe {command} [OPTIONS]"
            + (" [TESTNAME] [-- [ARGS]...]" if command in ("test", "t") else "") + "\n\nFor more information, try '--help'.", wrong="names")
    for it in chosen:
        if it not in known:
            end(101, f"error: package ID specification `{it}` did not match any packages", wrong="package")
    if SCENE.get("locked") and "--lib" not in args and (not chosen or "crucibled" in chosen) and target == os.path.normcase(str(top / "target")):
        time.sleep(4)
        end(101, f"error: failed to remove file `{top}\\target\\debug\\crucibled.exe`\n\nCaused by:\n  Access is denied. (os error 5)", **about)
    whole = command in ("test", "t") and not chosen and not names
    after = args[index + 1:] if index < len(args) else []
    words = names or [it for it in after if not it.startswith("-")] or [""]
    print("   Compiling crucibled v0.2.4", file=sys.stderr, flush=True)
    time.sleep(SCENE.get("whole", 60) if whole else SCENE.get("some", 4))
    print("    Finished `dev` profile [unoptimized + debuginfo] target(s)", file=sys.stderr, flush=True)
    if command in ("test", "t"):
        folders = [known[it] for it in chosen] or list(known.values())
        found = sorted({it for word in words for it in tests(folders, word)})
        print(f"\nrunning {len(found)} tests")
        for it in found[:200]:
            print(f"test {it} ... ok")
        end(0, f"\ntest result: ok. {len(found)} passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.10s\n",
            passed=len(found), whole=whole, **about)
    if command in ("build", "b", "run", "r"):
        place = Path(target) / "debug"
        place.mkdir(parents=True, exist_ok=True)
        for program in ("crucibled", "crucible-desktop"):
            put(place, program)
        note(code=0, **about)
        if command in ("run", "r"):
            started()
        sys.exit(0)
    end(0, **about)


def put(place, program):
    """What was built. Windows starts only real programs, so there it is the small one that pip puts before its scripts."""
    script = f'import runpy, sys\nsys.argv[1:1] = ["crucibled"]\nrunpy.run_path({__file__!r}, run_name="__main__")\n'
    if os.name != "nt":
        (place / program).write_text(f"#!{sys.executable}\n{script}", encoding="utf-8")
        return (place / program).chmod(0o755)
    from pip._vendor import distlib

    packed = io.BytesIO()
    with zipfile.ZipFile(packed, "w") as file:
        file.writestr("__main__.py", script)
    start = (Path(distlib.__file__).parent / "t64.exe").read_bytes()
    (place / f"{program}.exe").write_bytes(start + f'#!"{sys.executable}"\n'.encode() + packed.getvalue())


def xtask(args, top):
    if args[:1] == ["check"]:
        whole = "--fast" not in args and "-p" not in args
        print("contributions: ok\ndependencies: ok\nformat: ok, 3 s", flush=True)
        time.sleep(SCENE.get("whole", 60) if whole else 8)
        print("clippy: ok, 41 s")
        if "--fast" in args:
            end(0, "all is right, without the tests")
        end(0, "tests: ok, 104 s, 3127 passed, 0 failed\nall is right", whole=whole, passed=3127)
    if args[:1] == ["beitraege"] or args[:2] == ["deps", "verify"]:
        end(0, f"{args[0]}: ok")
    text = (top / "xtask/src/main.rs").read_text(encoding="utf-8")
    end(2, re.search(r'HELP: &str = "\\\n(.*?)";', text, re.S)[1], wrong="command")


def started():
    note(code=0, data=os.environ.get("CRUCIBLE_DATA", ""))
    name_ = "crucibled"
    print(f"{name_}: listening on 127.0.0.1:47113", flush=True)
    time.sleep(40)
    sys.exit(0)


JOBS = [("Checks", "pass"), ("Test (macos-latest)", "pass"), ("Test (ubuntu-latest)", "fail"), ("Test (windows-latest)", "pass")]


def gh():
    begun = NOTES.parent / "ci-began"
    if not begun.exists():
        begun.write_text(str(time.time()))
    left = float(begun.read_text()) + SCENE.get("ci", 0) - time.time()
    said = " ".join(arguments)
    if "watch" in said and left > 0:
        time.sleep(left)
        left = 0
    done = left <= 0
    if "--jq" in arguments or "-q" in arguments:
        end(1, "unknown flag: --jq")
    states = [(job, state if done else "pending") for job, state in JOBS]
    if "--log" in said:
        if not done:
            end(1, "run 71 is still in progress; logs will be available when it is complete")
        lines = [f"Test (ubuntu-latest)\tTests\ttest tests::part{it % 40}::case_{it} ... ok" for it in range(3000)]
        lines[2100:2100] = ["Test (ubuntu-latest)\tTests\t" + it for it in (
            "test tests::usage::requests_are_counted ... FAILED", "---- tests::usage::requests_are_counted stdout ----",
            "thread 'tests::usage::requests_are_counted' panicked at apps/desktop/src/tests/usage.rs:88:5:",
            "assertion `left == right` failed", '  left: "49 requests"', ' right: "49 Anfragen"')]
        end(0, "\n".join(lines))
    if "--json" in said:
        rows = [dict(name=job, state={"pass": "SUCCESS", "fail": "FAILURE"}.get(it, "IN_PROGRESS"), status="completed" if done else "in_progress",
                     conclusion={"pass": "success", "fail": "failure"}.get(it, ""), bucket=it, databaseId=710 + number)
                for number, (job, it) in enumerate(states)]
        whole = dict(number=930, title="Count the requests of the day", state="OPEN", statusCheckRollup=rows, jobs=rows,
                     status="completed" if done else "in_progress", conclusion="failure" if done else "", databaseId=71)
        end(0, json.dumps(rows if "checks" in arguments else [whole] if "list" in arguments else whole))
    lines = [f"{job}\t{it}\t3m2s\thttps://github.com/o/r/actions/runs/71/job/{710 + number}" for number, (job, it) in enumerate(states)]
    print("\n".join(lines), flush=True)
    end(0 if "checks" not in arguments else 1 if done else 8)


name, arguments = sys.argv[1], sys.argv[2:]
if name == "cargo":
    cargo()
elif name == "gh":
    gh()
elif name == "crucibled":
    started()
elif name == "tasklist":
    end(0, "crucibled.exe               9999996 Console                    1     48.212 K" if SCENE.get("locked") else "")
else:
    end(0, f"{name}: ok")
