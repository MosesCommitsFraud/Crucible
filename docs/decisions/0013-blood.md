# 0013: Two backends, Rust and Blood

**Decision of 23 December 2026:** The backend in Blood comes to `main` and stands there next to the one in Rust. It is used in our own daily work, because only that shows whether it is any good. What it can do and how to build it is in [blood.md](../blood.md).

- **The backend in Rust stays.** Packages, macOS, Linux, updates and CI keep using only this one. It is the way back and the yardstick by which the comparisons measure the other.
- **Each has its own data.** Threads of one do not appear in the other.
- **Both say the same.** If something changes in the protocol or in what the daemon does, then in both. Otherwise the version in Blood is no longer right.
- **Known and accepted:** Blood is before 1.0, Windows counts as experimental there, the check for memory safety has gaps. It therefore only goes into shipped packages after a decision of its own.

The decision depends on whether one to two weeks of daily use pass without data loss and hangs, also with Codex, approvals and long runs.

## The decision before it

What follows applied from 22 to 23 December 2026 and gives the reasons from back then.

As of 22 December 2026. Belongs to [Plan, section 5](../plan.md#5-blood) and [issue 11](https://github.com/MosesCommitsFraud/Crucible/issues/11).

**Decision:** The backend is written entirely in Rust. Blood is put off but not dropped: Later, trials in dev builds are planned. What is shipped and runs in daily use must be safe and therefore contains no Blood.

**For the work this means:** Nothing waits for Blood. What was planned for it can be built in Rust right away.

## Why

The basis is the documentation and repository of Blood 0.0.19, the first public version of 22 December 2026. Nothing was built or measured with Blood.

| Question | Status |
|---|---|
| License | MIT |
| Linux x64 | finished package, needs Clang from version 16 |
| Windows x64 | experimental, no finished package. The first compiler must be made on another system |
| Files, JSON, pipes, threads, SQLite | available according to the documentation, SQLite as its own reimplementation |
| Memory safety | According to the project, the check has known gaps and lets some unsafe programs through |
| Cryptography and TLS | unaudited, according to the project not for production use |
| Stability | no backward compatibility before 1.0 |
| Reproducible builds | The version can be pinned, the builds of the compiler are not identical byte for byte |

In addition: The usage scan that was meant as the first trial already runs in Rust. The [measurements](../measurements.md) show no place that another language would make faster. What is slow there is mostly started processes.

For the same reason, no other second language is added either, such as Zig.

## When to look again

**A trial in a dev build,** if both are true:

1. There is an official package for Windows x64.
2. There is a self-contained piece of computation on which Blood can be compared with the Rust version.

**In a shipped version** only after a decision of its own, and only if in addition:

1. The known gaps in memory safety are closed.
2. There are stable versions that no longer break existing code.
3. The trial shows a measurable advantage over Rust.
