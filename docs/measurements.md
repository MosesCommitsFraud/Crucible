# Measurements

Status of the target values from [section 12 of the plan](plan.md#12-quality).

## 21 December 2026, Windows, browser (S4)

Same computer, release profile. Edge 159 without a window, a page of 800 × 600 points that changes color on every press. Images as JPEG with quality 80. Measured from sending the press to the decoded image that shows it, 40 presses each in three runs; the worst one is given here.

| Pixel density | Image | Press to image, 50% | 95% | Decoding, 50% |
|---|---|---|---|---|
| 1 | 800 × 600, 6 kB | 8.3 ms | 19.4 ms | 0.9 ms |
| 2 | 1600 × 1200, 19 kB | 15.7 ms | 24.1 ms | 2.9 ms |

## 20 December 2026, Windows

AMD Ryzen 7 9800X3D, 62 GB, Windows 11 (10.0.26200), scaling 125%. Dev profile, our own crates with `opt-level=3`, dependencies with 2. The worse of two runs in each case.

| What | Target | 50% | 95% | 99% |
|---|---|---|---|---|
| Switching threads, with the way to the daemon and back | 50 ms | 8.0 ms | 35.5 ms | 64.0 ms |
| Key press, conversation with 120 entries | 16 ms | 1.2 ms | 1.8 ms | 4.6 ms |
| Key press, conversation with 1,200 entries | 16 ms | 3.5 ms | 16.5 ms | 102.2 ms |
| One frame while eight threads each write 100 words per second | 16 ms | 1.7 ms | 2.2 ms | 2.5 ms |
| Scrolling in changes with 200 lines | 16 ms | 1.6 ms | 2.2 ms | 3.4 ms |
| Scrolling in changes with 20,000 lines | 16 ms | 3.1 ms | 4.0 ms | 4.6 ms |

Two values are above the target at the edge:

- **Switching threads:** The slow switches are those where the daemon is querying Git and the listening programs for the previous thread at the same time. On Windows a process starts more slowly than on the Mac. Since [#331](https://github.com/MosesCommitsFraud/Crucible/pull/331) the conversation no longer waits for that, before that even the median was at 75 ms.
- **Key press in the long conversation:** The slow ones fall into the first seconds after the turn with 1,200 entries has ended. In the test the daemon runs in the same process and is still working then. After that, none of 300 key presses was above 8 ms.

Since [#372](https://github.com/MosesCommitsFraud/Crucible/pull/372) the list of threads lays out only the rows in view and draws only those. Since the PR for [#320](https://github.com/MosesCommitsFraud/Crucible/issues/320) it also builds only those. What still grows with the number of threads is sorting and counting them. One frame after the state has changed, median of 100, dependencies as in the release:

| Threads in the list | all rows | laid out only in view | built only in view |
|---|---|---|---|
| 7 | 0.6 ms | 0.6 ms | 0.7 ms |
| 107 | 1.7 ms | 1.6 ms | 1.5 ms |
| 407 | 4.9 ms | 2.9 ms | 1.6 ms |
| 1,607 | 22.5 ms | 9.3 ms | 2.1 ms |

The last two columns were measured twice, the second to last also once anew: 3.1 and 10.0 ms. Differences around 0.1 ms are noise.

With 1,607 threads, a frame without a change takes 0.2 instead of 1.5 ms.

In the dev profile Rune does additional checks, which cost about half of the time here.

In the real window, release profile, with its own data folder and its own daemon, without projects and threads. The window shows the page for the first start:

| What | Target | Value |
|---|---|---|
| Cold start until the window is visible, the daemon starts along with it | 500 ms | 229 ms, one run |
| Warm start until the window is visible | 500 ms | 31, 32 and 35 ms |
| Idle for 30 s, processor time | no constant load | window 16 ms, daemon 0 ms |
| Idle for 30 s, share of the graphics card | no constant load | 0% in six samples |
| Daemon idle, without threads | 50 MB | 23 MB working set, 5 MB private |
| Window, without threads | | 113 MB working set, 154 MB private |

"Visible" means that Windows shows the window. It does not measure when the first frame in it is finished. The graphics card is read from the Windows counters per process.

The same with one project and ten threads in it, each with three turns of thoughts, tools and answers. The window shows the project with its threads, none is open:

| What | Target | Value |
|---|---|---|
| Cold start until the window is visible | 500 ms | 268 ms, one run |
| Warm start until the window is visible | 500 ms | 24, 47 and 30 ms |
| Idle for 30 s, processor time | no constant load | window 16 ms, daemon 0 ms |
| Idle for 30 s, share of the graphics card | no constant load | 0% in six samples |
| App with 10 threads | below 300 MB | window 114 MB working set (152 MB private), daemon 16 MB (6 MB private) |

So the ten threads cost the window next to nothing as long as none is open. Opening a thread also loads its conversation; that is not measured here because the measurement does not operate the window.

**Not measured yet:** memory with an open, long conversation. Start until the first finished frame. Linux is missing completely, the Mac with the correct step.

## 19 December 2026, Mac

The times per frame in this section are too high. Back then the test window reported to every frame the whole time since the start of the test instead of 1/60 s, and what a frame costs depends on this time ([#334](https://github.com/MosesCommitsFraud/Crucible/issues/334)). The targets were met even so. It has not been measured again on the Mac yet.

Apple M4, 16 GB, macOS 27.2.1. Dev profile, our own crates with `opt-level=3`, dependencies with 2. The worse of two runs in each case.

| What | Target | 50% | 95% | 99% |
|---|---|---|---|---|
| Switching threads, with the way to the daemon and back | 50 ms | 14.0 ms | 15.6 ms | 15.9 ms |
| Key press, conversation with 120 entries | 16 ms | 9.6 ms | 11.6 ms | 11.7 ms |
| Key press, conversation with 1,200 entries | 16 ms | 7.1 ms | 8.9 ms | 9.3 ms |
| One frame while eight threads each write 100 words per second | 16 ms | 10.6 ms | 11.4 ms | 11.9 ms |
| Scrolling in changes with 200 lines | 16 ms | 6.4 ms | 9.6 ms | 9.8 ms |
| Scrolling in changes with 20,000 lines | 16 ms | 8.8 ms | 13.2 ms | 13.7 ms |

| What | Target | Value |
|---|---|---|
| Daemon idle, without threads | 50 MB | 10 MB (RSS), 0% CPU |

The times come about without a real window. They include input, building and layout, but neither GPU nor screen.

**Not measured on the Mac yet:** start of the app, memory of the app with ten threads and the GPU load when idle. That needs a real window and the release profile.

## Repeating

Let nothing else run at the same time:

```sh
cargo test -p crucible-desktop --config 'profile.dev.opt-level=3' -- --ignored measures --nocapture
```

With dependencies as in the release, that is without Rune's additional checks:

```sh
cargo test -p crucible-desktop --config 'profile.dev.opt-level=3' --config 'profile.dev.package."*".opt-level=3' --config 'profile.dev.package."*".debug-assertions=false' -- --ignored measures --nocapture
```

For the real window: `cargo build --release`, then start the window with `CRUCIBLE_DATA` set to an empty folder. This way it gets its own daemon and does not touch your own installation. Afterwards `crucible stop` with the same variable.

For the measurement with ten threads, a test first fills the folder through the daemon, with the agent that only repeats what it is told. The folder of the project must be a Git repository:

```sh
CRUCIBLE_FILL=<empty data folder> CRUCIBLE_FILL_ROOT=<folder of the project> cargo test -p crucibled --test daemon fill_a_data_folder -- --ignored
```
