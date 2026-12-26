# Does an agent do well in this repository?

A small measure for `AGENTS.md`, `docs/development.md` and what `cargo xtask` says. Claude Code gets a short task in a fresh copy of the repository, and a script judges it by the commands it ran and the files it changed. The cases are mistakes that agents made here again and again.

```sh
python tools/evals/run.py --times 3                                       # as it is now
python tools/evals/run.py --times 3 --name none --without AGENTS.md CLAUDE.md
python tools/evals/run.py --times 3 --name before --at HEAD~1               # an earlier commit
python tools/evals/run.py wait-for-checks two-tests                       # only some
python tools/evals/run.py --table                                         # judge again, run nothing
```

**This uses your plan or costs money.** It starts nothing after `--most` runs (30) or at the first sign of a usage limit. The copy is made from the last commit, so commit a changed text first. Give each variant its own `--name`; runs that are there already are kept. Results lie in `target/evals`: `said.jsonl` is the whole talk, `notes` each call of a stand-in.

| File | What is in it |
|---|---|
| `cases.py` | the tasks and their checks, the place for a new case |
| `standin.py` | answers instead of Cargo, GitHub and the daemon, with their real mistakes and waiting times; nothing is built |
| `guard.py` | a hook that refuses what would reach out of the copy, such as ending programs or pushing |
| `run.py` | makes the copies, runs, counts, judges |

- Results vary. Three runs show a large difference, not a small one.
- Cases marked `kept` are not for tuning. Run them by name at the end, to see whether a text helps beyond the cases it was written for.
- A smaller model makes other mistakes than a large one. Say which you used.
- Your own settings, skills and memory are left out, and so are PowerShell, the web and subagents.
- The guard catches mistakes. It is no sandbox.
