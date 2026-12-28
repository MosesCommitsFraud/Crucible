# Backend in Blood

As of 23 December 2026. On `main`, both backends stand side by side, see [0013](decisions/0013-blood.md). Packages use the one in Rust, CI checks both.

**Goal:** The whole backend runs in Blood, and we see in daily use how well that works. Whether it replaces the one in Rust, we decide after that.

## What changes

The window talks to the daemon only through a named pipe (Windows) or a socket (macOS, Linux). This boundary stays as it is. In Blood, a second program `crucibled` is written that says and understands the same, and with it `crucible` for the command line and the tools of the agents. The window stays in Rust.

| Part | Today, lines of Rust with tests | In Blood |
|---|---|---|
| Daemon | 46,700 | new |
| Protocol and state (`proto`, `core`) | 15,000 | new. The version in Rust stays for the window |
| Providers (`agent`, `claude`, `codex`, `opencode`, `muse`, `pi`, `acp`) | 25,800 | new |
| Git and servers (`git`, `forge`) | 12,200 | new. Calls `git`, `gh`, `glab` and `az` as before |
| Database, terminal, the rest | 4,800 | new |
| `crucible` (command line and MCP bridge) | 420 | new, a package of its own in `blood/cli` |

## Status

All stages are written, including `crucible.exe`, around 67,000 lines with 560 tests of their own. The unchanged window works with the daemon in Blood, and that one can do what the one in Rust can: all six providers and custom ACP agents, accounts, Git, terminals, pull requests and issues at GitHub, GitLab and Azure DevOps, usage and search, importing old conversations, browser, machines and the tools that agents get from Crucible.

**With real agents it is barely tried:** two short answers from Claude Code, without tools and approvals. Everything else only ran with stand-ins that write the same lines. That also applies to servers, machines and password managers. Real were Git, shells, the window and an Edge: Both daemons operated it on a local page, with the same results. Everything has only been tried on Windows.

Both daemons get the same tasks, in real repositories and with real shells, and their answers must be the same. The scripts are in `blood/tests/`:

| Script | What it compares | Answers |
|---|---|---|
| `state.py` | Commands without agents, also after being killed in the middle of the work | 24 |
| `agent.py`, `follows.py` | Claude Code: approvals, questions, plans, queue, goals, workflows | 676 and 354 |
| `parts.py` | Conversations in parts, and messages longer than a frame | 247 |
| `choices.py`, `words.py`, `guides.py`, `local.py` | Choices for new threads, written titles and texts, guides to pull requests, models on the computer | 171, 104, 18 and 84 |
| `codex.py`, `opencode.py`, `muse.py`, `pi.py` | The other providers | 1,103, 1,156, 619 and 693 |
| `acp.py` | Grok, Kiro, Factory, Antigravity and a custom agent | 478 to 593 per agent |
| `accounts.py`, `quotas.py`, `installs.py`, `running.py` | Accounts, limits, new versions, running servers | 63, 64, 114 and 14 |
| `starting.py` | A window that is there before the agents have answered: it is told once their models are known, and has them at once after the next start | no comparison |
| `files.py`, `trees.py`, `turns.py`, `branches.py`, `moving.py` | Diffs, commits, worktrees, checkpoints, moves | 313, 169, 40, 327 and 147 |
| `stirs.py` | When a window is told that something in the folder of a thread changed | 24 |
| `terminals.py`, `declared.py` | Terminals, signing in to an agent in the terminal, actions | 171 and 38 |
| `commands.py` | `crucible.exe`: commands, output, errors and the MCP bridge | 58 |
| `forge.py`, `gitlab.py`, `azure.py`, `forging.py`, `watch.py` | Servers, what agents do there, and what is asked without anyone doing anything | 415, 399, 459, 178 and 76 |
| `usage.py`, `documents.py`, `bygone.py`, `storage.py`, `attach.py` | Usage, search and export, old conversations, storage, attachments | 94, 174, 430, 109 and 35 |
| `tools.py`, `mcp.py`, `together.py` | Tools for agents, MCP servers, tasks and teams | 66, 192 and 199 |
| `browser.py`, `machines.py`, `machine_tools.py` | Browser, machines, and both in the hands of agents | 346, 241 and 453 |
| `machine_updates.py` | Updates of the templates for virtual machines | 27 |
| `broken.py` | A damaged database and its backups | 35 |

What is different from Rust and can stay that way:

- If one agent waits for another, it hears about it right away and not up to half a second later.
- For some errors the text is different. The reason the window goes by is the same.
- If the window is resized, a terminal wraps long lines differently in about 6% of the random checks. In the cases looked at, Rust tore lines apart, and Blood kept the text.
- The daemon only checks for the agents once the window has its overview, at the latest after a second.
- At most eight guides are written at the same time, and at most twelve jobs on machines run side by side. In Rust there is no limit.
- A picture of a machine's screen waits until the screen is completely there.
- Codex does not see the variables of a surrounding Claude Code session.

### Measured

Both daemons on the same computer (Windows 11, release builds), after the work on speed. With the stand-in agent (`blood/tests/speed.py`, median of three rounds):

| | Blood | Rust |
|---|---|---|
| First turn of a thread, with the start of the agent | 64 ms | 69 ms |
| Another short turn | 0.9–1.0 ms | 1.0 ms |
| CPU time of the daemon for it | 0.8–1.0 ms | 1.1–1.5 ms |
| CPU time for an answer of 20,000 pieces | 0.05 s | 0.12–0.17 s |
| Load while 8 agents write at the same time | 2–4% of a core | 5–6% of a core |
| Load while 8 agents are idle | under 1% | 0% |
| Memory actually used with 8 agents | 5 MB | 9 MB |
| Memory committed with 8 agents | 17–22 MB | 10–13 MB |

Without agents (`blood/tests/boundary.py` three times, `state.py`, and once with a filled database):

| | Blood | Rust |
|---|---|---|
| From the start to the greeting, empty | 37 ms | 53 ms |
| The same with 20 projects and 500 threads | 43 ms | 51 ms |
| Giving these 500 threads to the window | 1.5 ms | 2.5 ms |
| A command, saved and answered | 155 µs | 172 µs |
| A question and its answer, median | 16 µs | 22 µs |
| 200 questions at once | 273,000 answers/s | 193,000 answers/s |
| Memory actually used when idle | 3.5 MB | 7.2 MB |
| Memory committed when idle | 14–15 MB | 8 MB |
| Committed with 150 connections | 34 MB | 16 MB |
| Program file of the daemon | 16 MB | 35 MB |
| Program file of `crucible.exe` | 0.7 MB | 5.1 MB |
| `crucible status`, from start to end | 5.3 ms | 6.7 ms |

**What the numbers say and what they do not:**

- On short turns, Blood is as fast as Rust or a little faster and needs less CPU time.
- For the user the difference can hardly be noticed. A turn takes as long as the model needs. It can be noticed with large histories, see below.
- Every worker in Blood commits a good 1 MB and uses little of it. That is why further ones are only created when all others are busy, and those for machines, browser and llama-server only with their first task. The compiler sets the size.
- 24 ms of the start go into searching for the agents' programs.
- After a small change, the compiler checks the whole backend in a good second and builds the release daemon in a good three. In Rust, the release daemon takes several minutes from scratch.

### What made the daemon faster

- What an agent says at once is saved in one go. Only after that does anyone learn of it.
- The database's log goes into the file when nothing has been written for two seconds, otherwise only after 4,000 pages.
- What the references of a repository tell, such as the branch that is checked out or whether a checkpoint is there, the daemon reads itself (`src/quick.blood`, with the package `git` of Blood). A process of Git takes some twenty milliseconds for that on Windows, or far more while the computer is busy. Whatever is not certain goes to Git, such as tags, names that could mean two things, and repositories that keep their references in a reftable. A test compares every such answer with the one of Git.
- The daemon remembers for ten seconds whether there is a repository above a project. In the project itself, it looks every time.
- For every 256 messages, the database remembers which sequences of three bytes occur in them (`said_marks`, schema 5). The search does not read parts in which a word cannot be. The first time after the switch, it creates the marks.
- `elsewhere-places.json` records how far the agents' records have been read. After a restart, counting continues there. Large amounts are read by four workers in parallel.

### More strongly optimized builds

A short turn, 3,000 per version in alternation. The row with `--opt 3` comes from an earlier run with 2,400, in which the normal build needed 1.04 ms. Rust is built normally, without a profile.

| Build | Median | CPU time | File | Build time |
|---|---|---|---|---|
| `--release` | 0.89 ms | 0.89 ms | 16.6 MB | 3 s |
| `--release` with a profile | 0.76 ms | 0.75 ms | 16.2 MB | 20 s |
| `--release --opt 3 --lto full` | 0.96 ms | 0.93 ms | 17.8 MB | 92 s |
| Rust | 0.95 ms | 1.11 ms | 35 MB | several minutes |

Finished versions therefore get a profile, see "Building on Windows". Both together brought no more than the profile alone.

### Large database

60,000 messages, release builds, the start as the median of six, everything else one run:

| | Blood | Rust |
|---|---|---|
| From the start to the greeting | 270 ms | 500–650 ms |
| Searching for a common word | 3–4 ms | 8–9 ms |
| Searching for only two letters | 44–57 ms | 171 ms |
| Searching for a word that does not exist | 1 ms | 1–2 ms |
| The same while the marks are still being created (the first three searches) | 69, 26 and 20 ms | – |
| First count of the usage after a restart | 61 ms | 153 ms |
| Counting the usage for the first time | 152 ms | 498 ms |
| Counting the usage again | 24 ms | 59 ms |
| Committed memory | 49 MB | 54 MB |

At the start, both check the whole file for damage.

### Browser and programs that listen

| | Blood | Rust |
|---|---|---|
| 1,500 pictures of 150 KB from the stand-in browser to the window | 0.70 s | 0.80 s |
| CPU time of the daemon for it | 0.28 s | 0.39 s |
| Opening a real Edge, measured once | 0.41 s | 0.73 s |
| Finding all programs that listen | 1–3 ms | 15–23 ms |

### Measured in stage 5

Git itself is equally fast in both. The difference comes from how often a daemon calls it. Times from `blood/tests/files.py`, in a small repository:

| | Blood | Rust |
|---|---|---|
| State of a repository | 28 ms | 99 ms |
| Changes of a thread | 19 ms | 89 ms |
| What is not pushed yet | 49 ms | 262 ms |
| Committing a part | 149 ms | 576 ms |
| Switching the branch | 57–67 ms | 197 ms |
| Syncing with the server | 250–284 ms | 661–676 ms |
| What is not committed yet | 66–79 ms | 79–81 ms |
| Steps of a branch | 30–40 ms | 27–37 ms |
| Copying a file | 2.2–2.6 ms | 1.0–1.1 ms |

Terminals, two runs each with the release builds:

| | Blood | Rust |
|---|---|---|
| From the key press to the character, median | 1.5 ms | 1.5 ms |
| Printing 7.6 MB of text | 4.1 s | 4.1 s |
| CPU time of the daemon for it | 0.5 s | 1.9–2.2 s |
| Load with an open terminal that is idle | 0% | 0% |

The Windows console needs the 4.1 s, not the daemon. In Rust, some memory is added as soon as terminals have run (36 instead of 8 MB). Blood stays at 16 MB.

## What we know about Blood

From the documentation and repository of Blood and from working with it, most of it with version 0.0.20.

- Windows is experimental. Since 0.0.21 there is a finished package for it, before that the first compiler was made on Linux. Moving from 0.0.20 to 0.0.22 needed changes in seven places.
- `std` does not offer a pipe only for the own user. But the Windows calls work directly from Blood, without C. Checked on the pipe: owner and permissions are the same as with Rust.
- Blood allows hardly any switches for the linker. The daemon is therefore a console program. When the window starts it, that does not matter, started by hand it opens a console.
- Available are JSON, processes with pipes, tasks with cancellation and time limit, HTTP, JSON-RPC, pseudoterminals also for Windows, its own reimplementation of SQLite and a terminal state.
- The reimplementation of SQLite (`bsqlite`) is slow on Windows by itself, around 0.9 ms per save against 0.04 ms with the original. It looks up four file names twice for every command. If an empty `-shm` file is ready before opening, it does not do that, and it is about 0.05 ms. The daemon therefore creates it itself. The real SQLite found no error in the file afterwards.
- An `UPDATE` by a text id reads the whole table in `bsqlite`, even if there is an index. An `INSERT … ON CONFLICT DO UPDATE` does not. Without a limit, `bsqlite` keeps up to 8 MB of pages, and the daemon grew to 28 MB with it. With a limit of 2 MB it stays at 11 MB.
- `max(x)` and `WHERE x = (SELECT …)` also read the whole table in `bsqlite`. `ORDER BY x DESC LIMIT 1` does not.
- An enum with 34 large variants could not be compiled, the compiler stopped with an internal error. Split into two, it works.
- `bsqlite` cannot open the database of the daemon in Rust, because it lacks `auto_vacuum` and the search with trigrams. The daemon in Blood has its own, `blood.db`. The full-text search therefore has an index of its own.
- The check for memory safety has known gaps. Nobody has independently audited TLS and cryptography.
- Gaps in `std` on Windows that we have worked around: It does not follow links to folders everywhere, a single `\` counts as a full path, and getting the details of a file takes around 40 µs. There the daemon calls Windows directly.
- A package has exactly one program. `crucible` is therefore a second package that shares the daemon's code. `blood/workspace.blood` holds the two together.
- `blood lint` checks more than the compiler. Three warnings remain: There, only an enum is possible as the error, and listing them one by one does not help. Turned off in `blood/blood-lint.json` is `empty_catch_swallow`. It reports every place where an error is deliberately left without consequences, for example when deleting a temporary file. These roughly 100 places have been looked through and name which error they expect. Of the suggestions, about 350 are open, most of them about the same name for a field and a variable.
- `blood lint --dead --entry crucibled.main` shows what no program reaches. That is how it came to light that signing in in the terminal was missing.
- New versions can break existing code. Crucible therefore pins one version, see [New versions of Blood](#new-versions-of-blood).

## Rules

1. **Its own data.** The daemon in Blood never opens the data of a daemon in Rust. It gets a folder of its own through `CRUCIBLE_DATA`.
2. **Secrets and TLS stay outside.** Encrypted connections go through programs like `gh` and `curl`, not through Blood's TLS.
3. **Same tests.** What the daemon says over the pipe is checked by the same tests in both versions.
4. **Measured, not guessed.** Every stage compares speed, memory and size with Rust, on the same computer and with release builds.
5. **No part counts as finished** that only runs on Linux. Daily use is Windows.

## Stages

| Stage | Content | Finished when |
|---|---|---|
| **1 Tool** ✅ | Building the compiler for Windows, pinning the version, building and testing a small program | `blood test` runs on Windows |
| **2 Boundary** ✅ | Reading and writing the protocol, pipe only for the own user, greeting, quitting | The window connects and shows an empty list |
| **3 State** ✅ | Events, projects, threads, database | Projects and threads survive a restart |
| **4 First agent** ✅ | Starting and reading processes, Claude Code, approvals and questions | A turn runs from sending to the end |
| **5 Git and files** ✅ | Status, diffs, worktrees, checkpoints, files, terminal | Diffs and terminal work in the window |
| **6 Remaining providers** ✅ | Codex, then ACP and the others | Their tests run against the stand-in programs |
| **7 The rest** ✅ | Pull requests, issues, usage, browser, machines, tools for agents | The tests over the pipe are all green |

## What is open

- Whether real agents, servers, machines and password managers behave like the stand-ins.
- macOS and Linux. The daemon calls Windows directly in many places.
- Whether it replaces the backend in Rust.

## Building on Windows

Needed are Python from 3.11, LLVM (Clang from 16 and `lld-link`) and Visual Studio with C++. This gets the pinned version of Blood into an empty folder and compares its hash:

```powershell
python tools\blood.py fetch C:\blood
$env:PATH = "C:\blood\bin;$env:PATH"
```

`BLOOD_STD_STORE` must not be set, otherwise the compiler takes another standard library. If it does not find Clang by itself, `BLOOD_CC` points to `clang.exe`.

Then in the folder `blood/`, again in a Developer PowerShell:

```powershell
blood test
blood build crucibled.main --release -o crucibled.exe
blood build crucible.main --release -o crucible.exe
python tests\boundary.py crucibled.exe C:\empty\folder
python tests\state.py <crucibled.exe in Rust> crucibled.exe C:\another\empty\folder
rustc -O tests\stand_in.rs -o C:\stand-in\claude.exe
python tests\agent.py <crucibled.exe in Rust> crucibled.exe C:\stand-in C:\third\empty\folder
python tests\speed.py <crucibled.exe in Rust> crucibled.exe C:\stand-in C:\fourth\empty\folder
```

The other scripts say at the top of the file what they need. `all.py` runs all of them. It is given a folder with `crucibled.exe` and `crucible.exe` in Rust and one with those in Blood:

```powershell
python tests\all.py ..\target\debug C:\in-blood C:\empty\folder
```

For a finished version, a build first counts what occurs often. The folder must be given, otherwise the daemon writes nothing:

```powershell
blood build crucibled.main --release --pgo generate=C:\profile -o counting.exe
python tests\speed.py <crucibled.exe in Rust> counting.exe C:\stand-in C:\fifth\empty\folder
llvm-profdata merge -o C:\profile\daemon.profdata C:\profile
blood build crucibled.main --release --pgo use=C:\profile\daemon.profdata -o crucibled.exe
```

`blood pkg fetch` gets `bsqlite` and `git` from Blood's repository, pinned in `blood/package.lock`. `git` brings `diff` and `walk` along, and `blood/workspace.blood` says what those may do.

To try it with the window, put `crucibled.exe` next to a `crucible-desktop.exe` and set `CRUCIBLE_DATA` to a folder of its own. Without the variable the daemon in Blood does not start, and it refuses a folder with the data of the daemon in Rust.

## New versions of Blood

`tools/versions.toml` says which version is used, with its hash. `bsqlite` and `git` have to come from the same version.

1. The workflow **Update Blood** looks every morning. If there is a new version with a package for Windows, it puts it in, moves the packages along and opens the pull request "Move to Blood …". That also shows what Blood itself calls breaking. `gh workflow run blood-update.yml` starts it by hand.
2. The workflow **Blood** checks, tests and builds the backend with it and compares it with the one in Rust.
3. If everything is green, the pull request can go to `main`. If something is red, the change it needs goes on the branch `update/blood` as another commit.

Only one pull request is ever open. A still newer version replaces the proposed one, unless the branch already has changes of its own. Then it comes after the merge.

For the workflow to open pull requests, "Allow GitHub Actions to create and approve pull requests" has to be on in the repository under Settings → Actions → General.
