# Background and command line

Crucible has two parts: the window and the daemon `crucibled`. The daemon starts the agents and terminals and remembers everything. It keeps running when you close the window.

## The `crucible` command

It lies in the same folder as the app and asks the running daemon.

| Command | What it does |
|---|---|
| `crucible status` | shows whether the daemon is running and what it is doing |
| `crucible logs --lines 100` | shows the end of its log |
| `crucible storage` | lists the build folders of all projects and worktrees |
| `crucible storage clean <folder>` | deletes one of them, the next build takes longer |
| `crucible stop` | ends the daemon and interrupts running agents |

`status` and `storage` accept `--json`. If no daemon is running, the command exits with code 3.

## Where the data is

| System | Folder |
|---|---|
| Windows | `%LOCALAPPDATA%\Crucible` |
| macOS | `~/Library/Application Support/Crucible` |
| Linux | `~/.local/share/Crucible` |

It holds the database `state.db`, the log `crucibled.log`, the worktrees and the sign-ins of additional accounts. Set the environment variable `CRUCIBLE_DATA` to make Crucible use another folder.

## Restart and sleep

Under Settings › Threads you can choose that

- interrupted threads continue after a restart or crash,
- the computer stays awake while agents are working.

## Disk space

Worktrees and their build folders grow quickly. Settings › Worktrees shows how much each one takes and deletes them by itself if you want. Crucible keeps worktrees with uncommitted changes unless you choose otherwise there.
