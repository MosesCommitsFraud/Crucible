# Projects and threads

A **project** is a folder, usually a Git repository. A **thread** is a conversation with an agent in it. You can run as many threads side by side as you like.

![The project bar on the left, next to the threads of one project](../images/threads.webp)

## Project bar

Your projects are on the far left. Click one to see only its threads. Click the Crucible logo to see all of them again.

- A ring turning around a tile means an agent is working there.
- The sign on its corner shows what matters most: a thread needs you, has failed or is done.
- If you hide the thread list, its button says how many threads wait for you or have news.
- Drag tiles to sort them. Right-click one to open the project's menu.

If you do not want the bar, turn it off under Settings › General.

### Areas

With many projects you can sort them into areas, such as work and private. Right-click a project and choose **Area › New area**. The areas then stand above the thread list, and the bar and the list show only the projects of the one you choose. A dot tells you that something in another area waits for you. Right-click an area to rename or remove it, your projects stay.

## New thread

![A new thread asking what should be built](../images/new-thread.webp)

`Ctrl+N` opens a new thread, `Ctrl+Alt+N` one without a project. In the row below the composer you choose where it works on the left, and the model, effort and [permissions](chat.md#permissions) on the right.

| Where | When it fits |
|---|---|
| **Project folder** | You want to see the changes in your folder right away. |
| **New worktree** | Several agents should not get in each other's way. The thread gets its own folder and its own branch. |

You can move a thread between the project folder and a worktree later, from its menu. Uncommitted changes can come along. It can also [continue on another computer](other-computers.md#continue-a-thread-elsewhere) or in a virtual machine.

## Give one task to several models

![The model picker with two models selected](../images/several-models.webp)

If the new thread gets its own worktree, you can select several models in the list. Each gets the same task in its own thread. Then you compare the results and keep the best one.

## Prepare worktrees

A new worktree has no installed packages and no `.env` yet. The project's page sets which commands run first and which files come along. This is stored in `.crucible/worktree.json` in the repository and applies to everyone who works on it. Crucible only runs the commands after you approve them, and asks again after every change.

Commands, actions, terminals and agents find these variables:

| Variable | What it holds |
|---|---|
| `CRUCIBLE_PROJECT` | the folder of the project |
| `CRUCIBLE_WORKTREE` | the folder of the worktree, only inside one |
| `CRUCIBLE_PORT` | the first of ten ports for this folder |

Each folder has its own ports, and they stay the same. So the dev servers of several worktrees can run at the same time: let yours listen on `CRUCIBLE_PORT`, and further services on the nine after it. In a worktree, agents are told to use them. The ports follow from the path of the folder, so in rare cases two folders get the same ones.

Save commands you use often, such as tests or a dev server, as an **action**. `Alt` and a number starts one of the first nine. A repository can suggest actions in `.crucible/actions.json`:

```json
{ "actions": [{ "name": "Test", "command": "cargo test", "sign": "test" }] }
```

## Keep things tidy

| Action | What it does |
|---|---|
| **Pin** | The thread stays at the top. |
| **Snooze** | It disappears and comes back at the time you chose. |
| **Settle** (`Ctrl+Shift+S`) | It moves to the bottom of the list. New activity brings it back. |
| **Archive** | It is only listed under Settings › Archive. |

You can also drag a thread to pin, snooze or settle it. If you like, Crucible settles a thread by itself once its pull request is merged.

**Waiting for your review**, among the signs at the bottom left, opens all work that agents finished and you have not reviewed yet, over all projects: threads with an open pull request or with changes in their worktree, and in the folder of a project the last thread that changed something. A click opens the thread with its changes beside it. **Mark as reviewed** takes it off the page until the agent finishes something new.

Settings › Worktrees can clean up old worktrees automatically. The branch and the history are always kept.

![Settings for worktrees and their cleanup](../images/worktrees.webp)
