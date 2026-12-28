# Crucible: Plan

> **The [port of T3 Code and DevBench](porting.md) comes first.** On looks, scope and order it takes precedence over this plan, above all over sections 1, 8 and 11.

As of 23 December 2026. There are two backends: one in Rust for everything that ships, and one in Blood for use in our own daily work ([decision](decisions/0013-blood.md)).
Straight to the [milestones](#milestones), the [updates of installed components](#711-updates) and the [care of dependencies](#dependencies).
What applies to Blood is collected in [section 5](#5-blood). The rest of the plan does not depend on it.

**Contents**

1. [Goal and scope](#1-goal-and-scope)
2. [Principles](#2-principles)
3. [Architecture](#3-architecture)
4. [Data and protocol](#4-data-and-protocol)
5. [Blood](#5-blood)
6. [Agents](#6-agents)
7. [Feature areas](#7-feature-areas)
8. [Interface](#8-interface)
9. [Extensibility](#9-extensibility)
10. [Security](#10-security)
11. [Phases](#11-phases)
12. [Quality](#12-quality)
13. [Risks](#13-risks)
14. [Open decisions](#14-open-decisions)

Which existing code is adopted is listed separately in [adoption.md](adoption.md).

---

## 1. Goal and scope

Crucible is a native desktop app in which several coding agents work at the same time. The whole path of a change is in one window: issue, agent, diff, pull request, checks, merge. The computers the work happens on are part of it too.

**Interface:** Rune. **Backend:** Rust, with a second version in Blood beside it ([section 5](#5-blood)).

### Must have in 1.0

| Area | Scope | Phase |
|---|---|---|
| Agents | Claude Code, Codex and OpenCode through their CLIs, many at once | 2, 3 |
| Organization | threads grouped by project, pin, snooze, settle, archive, search | 3 |
| Worktrees | optional per thread, Git checkpoints per turn, safe revert as in 7.2 | 2, 4 |
| Disk space | settings page with the size of all projects, worktrees, build folders and app data, delete there, automatic cleanup after settling | 2, 3 |
| Terminal | real terminal in the app, keeps running without a window | 4 |
| Diffs | per turn, uncommitted, whole branch, single commits; comment on lines and pass them to the agent | 4 |
| Review | other models read the changes, pick findings and fix them | 5 |
| Subagents | native ones of the CLIs and ones started by Crucible, also with another provider | 5 |
| Team | orchestrator, advisor and cheap workers with one switch | 5 |
| Agent to agent | messages, questions, handing over tasks | 5 |
| MCP | own tools for all agents, manage outside MCP servers in one place | 5 |
| Issues | read, create, edit, comment, start a thread from one | 6 |
| Pull requests | details, review, checks with logs, edit, merge | 6 |
| Usage | tokens, cost, limits per provider and account | 7 |
| Updates | local app and daemon, provider CLIs, remote daemons and browser | 1C, 7, 8, 11 |
| Linux server | use as an environment, wake, shut down, status, operate | 8 |
| VMs | start, stop, screen, commands; also for agents | 9 |
| Local models | start, stop and load on the server and offer to agents | 10 |
| Browser | built in, usable by you and by agents | 11 |
| Themes | five included and an editor for your own | 12 |

### Later

More providers (through ACP), more Git hosts, workflows, voice dictation, plugins, access from the phone, macOS, tasks on a schedule, attaching the active window to a thread with a keyboard shortcut.

### Not planned

- Telemetry
- A cloud service or an account with Crucible
- Multi-user operation

---

## 2. Principles

1. **You are the only author of your contributions.** Crucible creates no agent authors or co-authors in commits, PRs, issues or release notes. Check your own commits before the push, also in other people's repos. CI checks newly added contributions of your own. Existing contributions by others and license notices stay unchanged.
2. **Nothing personal in the repo.** No addresses, host names, paths or secrets. Everything specific to a computer comes from the settings.
3. **Work runs in the daemon.** Closing, a crash or a pure UI update interrupt no agent. For replacing the daemon, 7.11 applies.
4. **Local and remote are the same case.** Every feature goes through the protocol. The interface never reads files of the project directly.
5. **Capabilities instead of names.** The interface asks “can this provider steer?” and never “is this Claude?”.
6. **What you can do, agents can do too.** Every action is first a function in the daemon. Button, keyboard shortcut, CLI and MCP tool call the same function, each with its own permissions.
7. **States are explicit.** Process, turn, update and machine are state machines with named transitions and not a collection of booleans.
8. **Stay simple.** New mechanics only once there are two real users for them.

---

## 3. Architecture

```text
                     Your PC
┌──────────────────────────────────────────────┐
│  crucible-desktop (Rune)   crucible (CLI)    │
│        │                        │            │
│        └──────── Protocol ──────┘            │
│                    │ Named pipe              │
│  ┌─────────────────▼──────────────────────┐  │        SSH        ┌──────────────────────┐
│  │ crucibled (daemon)                     │◄─┼──────────────────►│ crucibled            │
│  │  Threads · Turns · Messages            │  │   same            │ on the Linux server  │
│  │  Git · Terminals · MCP · Usage         │  │   protocol        │                      │
│  └──┬─────────┬──────────┬────────────────┘  │                   │  VMs (libvirt)       │
│     │         │          │                   │                   │  Models              │
│  claude     codex     opencode               │                   │  Agents              │
│   CLI        CLI        CLI                  │                   └──────────────────────┘
└──────────────────────────────────────────────┘
```

### Processes

| Process | Job | When it crashes |
|---|---|---|
| `crucible-desktop` (app) | display and input | reconnect, restore local drafts |
| `crucibled` | owns state, agents, terminals, Git, machines | recovery as in section 4, make interrupted work visible |
| Provider CLI | runs one or more sessions | reconcile every affected session on its own, other processes keep working |
| Browser engine | Chromium | the tab is reloaded |
| `crucible-mcp` | small stdio bridge from the agent to the daemon | the agent loses Crucible's tools, the turn keeps running |

Windows job objects and Linux process groups each belong to one process with its children. Only end our own, clearly assigned tree. Stopping a thread follows the provider protocol first (6.3). Processes are never looked up and ended by name.

### Terminals during daemon updates

In 1.0, replacing the daemon disconnects the terminals and CLI processes it holds.

- **1.0** waits until idle. The user decides before open terminals are closed or anything is aborted. Without an answer the update stays pending. Saved conversations can be resumed afterwards through the session ID.
- **Later, if it bothers:** a tiny `crucible-pty` holder that is rarely updated and owns the terminals.

### Workspace

```text
crucible/
├── apps/
├── Cargo.toml, Cargo.lock, rust-toolchain.toml
├── tools/                  versions and checksums of external tools
├── apps/
│   ├── desktop/             crucible-desktop (Rune)
│   ├── cli/                 crucible (command line)
│   ├── mcp-bridge/          crucible-mcp
│   └── setup/               installer and small launcher for updates
├── crates/
│   ├── proto/               protocol types, version, frames
│   ├── client/              connection, reconnecting, local state
│   ├── core/                threads, turns, messages as pure state machines
│   ├── store/               SQLite, migrations, event log
│   ├── agent/               interface for providers and event model
│   ├── agent-claude/
│   ├── agent-codex/
│   ├── agent-acp/           OpenCode and later ACP agents
│   ├── git/                 worktrees, checkpoints, diffs, commits
│   ├── disk/                measure sizes, delete build folders
│   ├── pty/                 processes and terminals
│   ├── term/                screen of a terminal from its output
│   ├── forge/               interface plus GitHub
│   ├── machines/            SSH, Wake-on-LAN, status, libvirt
│   ├── models/              llama-server, Ollama, GPU assignment
│   ├── rdp/                 screens of machines over RDP
│   ├── browser/             Chromium through CDP
│   ├── usage/               read history, prices, limits
│   ├── updates/             app, daemon, providers
│   └── secrets/             key store of the system
├── ui/
│   ├── theme/               colors, type, spacing, icons
│   ├── kit/                 our own building blocks on rune-kit
│   └── features/            one crate per area (chat, diff, terminal, pulls, …)
├── docs/
└── design/
```

Rules:

- `core` does no input or output. Input goes in, a list of effects comes out. That makes the critical part testable without a real CLI.
- `ui/features/*` do not know each other. They talk through app commands.
- Only `apps/desktop`, `apps/setup` and `ui/` depend on Rune. Daemon, CLI and all `crates/*` build without Rune, so also on the server.

### Technical decisions

| Topic | Decision | Reason |
|---|---|---|
| Concurrency in the daemon | Tokio | many pipes, terminals, sockets and timers at once |
| Storage | SQLite in WAL mode, one writer per environment | atomic changes and consistent backups through the backup API |
| Access to Git | Git CLI | same rules, hooks and login as in the terminal |
| Access to GitHub | API with a token from `gh` or the key store | lists and logs are faster that way than through single `gh` calls |
| SSH | the installed OpenSSH | your `~/.ssh/config`, agent, jump hosts and `known_hosts` apply automatically |
| Terminal | alacritty_terminal | draws TUIs like Claude Code cleanly, builds without Zig ([decision](decisions/0003-terminal.md)) |
| Rune | pinned to one commit | Rune is pre-release |

---

## 4. Data and protocol

### Terms

| Term | Meaning |
|---|---|
| **Environment** | a computer on which `crucibled` runs |
| **Machine** | a computer or a VM that is operated over SSH. The Linux server can be both |
| **Project** | logical group of working copies. The remote URL suggests assignments, the user can separate or join them |
| **Working copy** | a concrete folder of an environment with its own ID. A Git worktree can be assigned to several threads |
| **Thread** | conversation with one active environment, optionally without a project |
| **Turn** | a message and everything the agent does in response |
| **Item** | text, thought, tool call, question or message in a turn |
| **Checkpoint** | locally saved state of the files with the matching position in the conversation, see 7.2 |
| **Provider account** | a CLI with a certain login. Two Claude accounts are two entries |

### Tables (rough)

```text
environments     id, name, connection_ref, last_seen
projects         id, name, remote_key, icon, settings
checkouts        id, environment_id, project_id?, root, repo_id?, trust
worktrees        id, checkout_id, path, branch, managed, state
threads          id, project_id?, environment_id, parent_id, title, account_id, model, effort, mode,
                 worktree_id?, workdir, state, pinned, sort, snooze_until, native_ref, generation
turns            id, thread_id, state, started, ended, tokens, cost
checkpoints      id, turn_id?, worktree_id, position, files_ref, index_ref, conversation_ref, state
terminals        id, thread_id?, environment_id, cwd, state
items            id, turn_id, seq, kind, payload, blob_ref
requests         id, thread_id, turn_id, session_id, tool_call_id?, kind, state, answer_ref?
messages         id, chain_id, from_thread, to_thread, reply_to, kind, body, state, hops
teams            id, root_thread, preset, budget, spent
tasks            id, team_id, parent_thread, child_thread, brief, class, attempt, checks, state, result
advice           id, thread_id, trigger, model, question, answer, tokens
build_dirs       id, environment_id, path, file_id, kind, size, measured, last_used
build_owners     build_dir_id, checkout_id, worktree_id?, exclusive
links            thread_id ↔ Issue | PR
machines, vms, models, accounts, usage_*, settings
events           seq, stream, type, payload      (limited window)
receipts         command_id, caller, payload_hash, result_ref, committed_at
outbox           id, command_id, effect, target, generation, retry_policy, state, attempts, result_ref
transfers        id, thread_id, source, destination, generation, state
blobs            id, digest, size, retention, state
```

The path of every command: the command arrives → `core` decides → events, tables and outbox are saved in **one** transaction → clients are informed → the outbox carries out the effects and reports results as new commands. So an “OK” means: saved, but not necessarily carried out yet.

The environment in charge gives its objects stable IDs. Thread and command IDs stay unique across a change of computer. Only the daemon in charge writes the thread. The local cache saves the state and the last event number together and shows its age when offline. Grouping by remote transfers neither permissions nor trust nor account data.

### Recovery

- The client assigns a command ID before sending. The same caller gets the saved receipt for the same ID and the same content. Reject differing content. Keep receipts at least for the retry window, and clearly reject outdated requests after that.
- One permanent ID per effect. Check state and permission again before carrying it out. Safe retries use the same key. If the outcome is unclear, reconcile the target first, for example the PR comment or the state of the branch. If success cannot be determined, the action stays as “execution unclear” for a decision. That also applies to agent starts that cost money.
- After losing a process, invalidate old input, approvals and stop commands of the ended session. Mark running turns as interrupted. Reconcile session and work state, limit resuming, and halt on another error. Stopped, waiting, snoozed or completed threads never restart automatically.
- The tables contain the complete current state. During migrations also check saved events, receipts and open effects. Write new file contents completely first and then reference them in the transaction. Remove orphaned files after a grace period. Report missing contents visibly.

Independently of updates, the database and referenced contents can be backed up with the procedure from 7.11 and restored into an empty profile. If the database is damaged, keep the original, block new work and offer to restore from a verified backup. In doing so, reconcile external actions with the current state before releasing them.

Large contents such as tool output and images are stored next to the database. The view loads them only when expanded. Attachments, drafts and terminal histories have their own retention rules (7.12).

### Protocol

- **Transport:** named pipe on Windows, Unix socket on Linux. Remotely the same stream over `ssh <host> crucibled connect`. No network port is opened.
- **Frames:** length, channel, content. Control is JSON because that is easy to check. Terminal, screen and browser images are binary.
- **Kinds:** request/response, subscription, data stream with backpressure.
- **Subscriptions** deliver a snapshot with the sequence number that atomically belongs to it, and then all newer events. Discard duplicates, fetch what is missing in case of gaps, reload if the window has expired. A reconnect restores subscriptions. Write commands follow only the rules for recovery.
- **Version:** `Hello` names the protocol version and capabilities. App and daemon must work with the respective previous version, otherwise updates of remote computers fail. `Hello` also says when the program is from. An older build of the local daemon is replaced as soon as no agent is working and no terminal is open.
- **Limits** per channel are agreed when connecting and checked before memory is reserved. Commands have a timeout and a cancel ID. Input, stop and approvals have priority. Slow receivers get the newest state for images; for lossless streams backpressure or a new synchronization applies.
- **Changes** are additive. New optional fields have default values. Show unknown displays as “not supported”. Reject unknown permissions, required commands and incompatible versions. For a larger version gap a separate update path over SSH stays available (7.11).

---

## 5. Blood

Since 23 December 2026 the whole backend also exists in Blood, in `blood/`. Why, and under which conditions, is in [0013](decisions/0013-blood.md); what it can do and how to build it is in [blood.md](blood.md).

- Released versions contain no Blood. Build, tests and CI of the Rust part need no Blood compiler.
- The window is the same for both and talks to the `crucibled` that lies next to it.
- The daemon in Blood runs only on Windows and only with its own data folder.
- If the protocol changes, both change. The scripts in `blood/tests/` give both the same tasks, and their answers must be the same.

---

## 6. Agents

### 6.1 Providers

| Provider | Connection | Remark |
|---|---|---|
| **Claude Code** | `claude -p` with `stream-json` in both directions | one process per thread, check `--resume` and approvals in the control protocol with S6 |
| **Codex** | `codex app-server`, JSON-RPC over stdio | one process per environment, account and compatible permission context. Share between threads only after isolation is proven |
| **OpenCode** | from version 2 `opencode serve`, HTTP and events as SSE. Version 1 `opencode acp`, JSON-RPC over stdio | one process per session |
| **fx, Grok Build, Kiro, Antigravity** | `fx acp`, `grok agent stdio`, `kiro-cli acp` and `agy acp`, JSON-RPC over stdio | one process per session, peculiarities in `crates/acp` |
| **Pi** | `pi --mode rpc`, JSON lines over stdio, plus an extension by Crucible for questions and MCP servers | one process per session |
| **Muse Code** | `muse serve`, JSON-RPC over stdio | one process per session |
| **Later ones** | ACP | a new agent mostly without a new adapter |

**OpenCode.** [ACP](https://opencode.ai/docs/cli/acp/) starts a private server itself. MCP servers passed to it apply within one process to further sessions of the same directory. That is why S3 tests two threads in the same folder with different permissions, also after resuming. Native children may only reach tools that are allowed for both. Otherwise switch off the affected feature.

One prompt runs per session. Queue further messages as long as no real steering is available. When loading with history, match messages that are already known by their IDs. Pass text from issues, logs and outside messages as context, so that a leading slash does not trigger a command. For missing capabilities, reduce the feature set first. Consider an additional server adapter only if the need is proven.

### 6.2 Interface

```rust
trait Provider {
    fn probe(&self) -> Status;                    // installed, version, signed in; without side effects
    fn capabilities(&self) -> Capabilities;
    fn models(&self) -> Vec<Model>;
    fn open(&self, spec: SessionSpec) -> Session; // new, resume or fork
}

trait Session {
    fn send(&mut self, prompt: Prompt, how: Delivery); // next turn or steer the running turn
    fn answer(&mut self, request: RequestId, answer: Answer);
    fn interrupt(&mut self);
    fn events(&mut self) -> EventStream;
}
```

**Capabilities:** steer, fork, revert history, plan mode, native subagents, images, thinking effort, compaction, which approval levels, advisor, model for native subagents, usage data, limits.

Capabilities apply to the concrete combination of version, account, model and session. The adapter reports only proven features. Missing approval levels are not imitated. If a saved mode becomes invalid, starting stays blocked until a valid level is chosen.

Passive detection reads the version and existing status information without starting a project, hooks, MCP or a login. Expensive model queries only during setup or on an explicit refresh. Determine capabilities anew when the version changes. Support is checked with recorded protocols per version (section 12).

**Events:** `turn.started`, `text.delta`, `thinking.delta`, `tool.started`, `tool.output`, `tool.finished`, `files.changed`, `todo.updated`, `request.opened`, `request.closed`, `subagent.started`, `subagent.finished`, `advisor.started`, `advisor.finished`, `compaction`, `usage`, `limits`, `turn.finished`, `error`.

### 6.3 Turn

```text
Ready ─send─► Starting ─► Running ─► Done ─► Checkpoint ─► Ready
                            │  ▲
                   Question ▼  │ Answer
                          Waiting
Active ─stop─► Canceling ─► Canceled
Active ─process gone─► Interrupted ─► Reconcile ─► Resumable or Failed
```

“Active” covers starting, working and waiting. After a stop, close open questions and stop children. A running turn first gets the native cancel with session and turn ID. If the confirmation is missing after ten seconds, only an exclusively assigned process may be ended. With a shared process the thread stays blocked until the provider confirms the end or the state is cleared up. Show a restart that affects other threads beforehand and have it confirmed.

The end of the model's work ends the time measurement. Crucible also saves existing changes after a cancel or an error. The next turn and a revert wait until the save is done or there is a visible decision about its error. Messages during the work can be queued, edited and deleted or, where the capability exists, delivered to the running turn. Never accidentally restart a turn that has already ended in the process.

### 6.4 Approvals

| Level | Behavior |
|---|---|
| Read only | may change nothing, for advisors and searches |
| Supervised | asks before commands and changes |
| Auto-accept edits | files without asking, commands with asking |
| Auto | the provider decides itself what is risky |
| Full access | no questions |

Open approvals of all threads are collected in one place, including those of subagents. Every answer applies once, to the session shown, the concrete call, the target and its parameters. A change, expiry, cancel or change of session requires a new decision.

### 6.5 Subagents

| | Native | Crucible subagent |
|---|---|---|
| Started by | the CLI itself | tool `task_start` |
| Provider and model | same provider, model through its settings | freely selectable |
| Working folder | like the parent thread | same folder or own worktree |
| Place | same environment | any connected environment |
| Can be talked to | read only | yes, own thread |

- A subagent never has more permissions than its parent thread.
- Stopping the parent thread also stops the children.
- The result wakes the parent thread. It does not have to poll.
- The default limits are two levels and six children at once per thread. In addition, at most six active children apply across the whole task tree, and three workers in the team template. Account and computer have their own configurable upper limits. Reserve a slot before starting. Count native children too, where they can be observed. With binding limits, offer only ways that can be controlled.

Status: With `task_start` an agent gives a task to a new thread in the same folder, on request in its own worktree on its own branch and with another account, also of another provider (`list_accounts`). With `task_status` it checks on the task, with `task_cancel` it halts it. The child reports its result with `task_report`, and that wakes the parent thread. Two levels and six children per thread apply. In the settings under “Threads” you set how many subagents work there at once, and on the page of an account how many with that account. A stop on the parent thread stops all descendants. The side column of a thread shows who gave it its task and which ones it gave out. Another environment for the child is still missing (#24, after #27).

### 6.6 Agents talk to each other

Every thread has a mailbox. Agents use it through MCP, so it also works between Claude, Codex and OpenCode.

| Tool | Effect |
|---|---|
| `agents_list` | threads with title, project, provider, state and short description |
| `agent_read` | latest messages of a thread |
| `agent_send` | send a message, optionally asking for a reply |
| `agent_reply` | reply to a message |
| `task_start`, `task_status`, `task_cancel` | give a task to a new subagent |
| `task_report` | return the result in a structured form |
| `advisor_ask` | ask the advisor for advice, see 6.8 |

**Delivery**

- *Receiver is free:* The message starts a turn.
- *Receiver is working:* It is queued. Marked as urgent, it steers the running turn if the provider can do that.
- *Receiver is waiting for you:* It stays where it is. An agent can never answer an approval that is meant for you.

**So that it does not get out of hand**

- Messages are marked as “from agent X” and never count as an instruction from you.
- Every chain keeps its origin ID across replies, delegations and automatic follow-up turns. After eight hops it pauses and asks you. In addition we limit the message rate and the automatic turns per originating thread. Repetitions halt the chain. Late replies after a stop stay readable without starting a turn.
- Sending never waits. Replies arrive as a new message, so two agents cannot block each other.
- Reading and sending within a project only to the extent allowed, between projects after your approval. Messages may not trigger higher permissions or a change of the allowed set of providers.
- One switch pauses all messages between agents.

**Visible to you:** Messages appear in both threads with a link to the other side. A project view shows who is working with whom.

**Working together on one repo:** The default is one worktree per agent. If two work in the same folder, Crucible shows a warning, and shows both agents which files the other has just changed.

Status: Through Crucible's own MCP server the agents of a project write to each other with `agent_send` and read with `agent_read`. Every message is marked as “from agent X”. A chain pauses after eight hops, and a message from you resets it. With `urgent` a message goes into the running turn where the provider can do that. A switch on the “This computer” page halts all messages between agents and shows how many are waiting. The project view and messages between projects are still missing (#24).

### 6.7 MCP

**Crucible as a server.** Every session gets `crucible-mcp` with a token that is valid only for this thread. Tool groups:

| Group | Examples |
|---|---|
| Agents | see 6.6 |
| Threads and projects | rename, link, settle a thread |
| Issues and PRs | read, create, comment, read checks and logs |
| Machines | status, wake, command, read and write a file |
| VMs | list, start, stop, screenshot, mouse and keyboard |
| Models | list, start, stop, assignment |
| Disk space | view sizes, delete own build folder |
| Browser | open, read, click, type, screenshot |
| Secrets | ask you for a value in a card without it ending up in the history |

The agent sees only enabled groups. Rare tools can be loaded later through search. The daemon checks every call as in section 10, regardless of what is shown.

**Outside MCP servers** are set up once, globally or per project. The settings page shows connection, tools, approval, login and errors. They are passed on per session through the supported adapter path. Existing CLI configurations stay unchanged. If the provider cannot represent login or isolation, the server stays disabled there and the interface explains the reason.

Status: The “Providers” page shows, for each account, the MCP servers that the agent has set up itself, with state and tools. Each can be switched off there. Claude Code then starts with `--disallowedTools mcp__NAME`, Codex gets `mcp_servers.NAME.enabled = false` when the thread starts. The agent's configuration stays unchanged. Claude Code, Codex and OpenCode also get Crucible's own server “crucible” through `crucible mcp`, with a token that is valid only for their thread. Its tools come in groups that can be switched off one by one on the “This computer” page: threads and projects, agents (mailbox, subagents, advisor; 6.5, 6.6, 6.8), this computer, local models (7.10), storage, VMs, issues with pull requests including the logs of the checks, and the browser (#30). “Storage” measures and deletes only build folders in which only the agent's own thread works. Four groups change something that goes beyond the agent's own thread and are off until you switch them on: “Control local models” (load and unload models, start and stop llama-server), “Control VMs” (start, shut down, take snapshots and go back to one, not delete), “Change issues and pull requests” (create and close issues, comment, in your name) and “Browser”. A server that needs a login has a “Sign in” button. It opens the agent's program in a terminal: Codex with `codex mcp login`, Claude Code with the hint to use `/mcp`. Single skills and plugins of Claude Code can be switched off in the same way; they are then listed in `--disallowedTools` or in `enabledPlugins`. On the “MCP servers” page you set up servers in Crucible itself, for all projects or one, with a command or an address. Every agent gets them when the thread starts, without its own configuration changing: Claude Code through `--mcp-config`, Codex through `mcp_servers.NAME`, OpenCode through ACP. A server over HTTP gets a token there that is sent along as `Authorization: Bearer`. Rare groups (storage, VMs and their control, controlling local models, changing issues, browser) are not in the list from the start: the agent finds them with `find_tools`, and after that they are there for its thread. Servers over HTTP sign in with OAuth. Agents use the screens of machines and VMs, run commands on other computers and ask for secrets in a card, each once it is allowed. Before an agent shuts down a VM, restarts it or sets it back, Crucible asks. The page of a server that the user should open is still declined, and values of MCP servers cannot come from 1Password.

### 6.8 Team: orchestrator, advisor, workers

A switch in the composer turns a thread into a team. Nothing has to be set up beforehand.

```text
                    You
                    │  Task, answers, approvals
            ┌───────▼────────┐   asks at turning points  ┌───────────┐
            │  Orchestrator  │◄─────────────────────────►│  Advisor  │
            │ plans, assigns │     brief advice          │ reads only│
            │ checks, merges │                           └───────────┘
            │ the results    │
            └─┬─────┬─────┬──┘
        Brief │     │     │ ▲ Report
            ┌─▼─┐ ┌─▼─┐ ┌─▼─┴┐
            │ A │ │ B │ │ C  │   Workers: cheap models, own worktrees
            └───┘ └───┘ └────┘
```

| Role | Job | May not | Model |
|---|---|---|---|
| **Orchestrator** | the normal thread you talk to. Splits up, assigns, checks and merges. It does small things itself | give approvals in your place | medium or strong |
| **Advisor** | sees task, history and diff and gives brief advice: a plan, a correction or “stop, not like this” | change files, run commands, start workers | strong, preferably another provider |
| **Worker** | exactly one bounded task with an end that can be checked | start workers of its own, extend the scope | cheap, one class higher if needed |

The basic idea: The expensive model thinks only in the places where it makes the difference. The bulk of the text comes from the cheap ones.

#### Use

The popup for model and effort starts with a choice:

| Choice | What runs | What for |
|---|---|---|
| **Alone** | one agent | small tasks, default |
| **With an advisor** | one agent that can ask the strong model | one connected, tricky task |
| **Team** | all three roles | tasks with several independent parts |

For “Team” there are three templates:

| Template | Orchestrator | Advisor | Workers |
|---|---|---|---|
| **Frugal** | medium | strong | cheap or local |
| **Balanced** (preliminary team default) | medium | strong | cheap, hard parts medium |
| **Thorough** | strong | strong, another provider | medium |

- Switching also works in the middle of a thread. While work is running, the change applies from the next turn. Children that are already active stay visible and can be stopped.
- Templates of your own are made by adjusting and saving, globally or per project.
- If a provider is missing, the allowed order from the model class applies. Without a permitted alternative the task waits.
- Crucible never switches to “Team” by itself. The agent may suggest it.

#### Model classes instead of model names

Templates name only classes. You set in one place which model is behind each. When a new model comes out, you change one entry and all templates follow.

| Class | Examples, as of December 2026 |
|---|---|
| strong | Claude Opus 5.5, Claude Fable 5.2, GPT-6.3 Astra |
| medium | Claude Sonnet 5.5, GPT-6.2 Sol |
| cheap | Claude Haiku 5.5, GPT-6 Luna |
| local | model on the Linux server (7.10) |

Each class is an order. The versioned catalog from 7.11 provides suggestions. Your own assignments are kept across updates. The project sets the allowed providers, accounts and environments. “Local only” rules out any switch to the cloud, also for advisor and workers. An automatic switch is possible only within the selection allowed beforehand, with matching permissions and budget. With a new recipient, ask before passing anything on for the first time. The history shows the provider and model actually used.

#### Advisor: two ways

| | Native (Claude Code) | By Crucible |
|---|---|---|
| When | supported Claude combination with full context allowed and without a fixed call limit | with limited context, fixed call limits or other providers |
| Connection | `--advisor` at the start, `/advisor` in the running thread | tool `advisor_ask` |
| What it sees | the whole history, automatically | a file from the daemon: task, plan, shortened history, diff, check results, question |
| Limits | counts as experimental. The advisor must be at least as strong as the main model. The number of requests cannot be limited | number and length can be limited |

The adapter reports native advisor, controllable number of calls and available usage data separately. A way is an option only if the chosen limits can be kept with it. The interface shows the active way. Without support, “Alone” stays available.

**Our own way in detail**

- The advisor is a session in “Read only” mode (6.4). If a provider cannot really enforce that, it is not offered as an advisor.
- It stays the same session per team. Follow-up questions get only what is new, which saves tokens.
- Reply in a fixed form: assessment, next step, biggest risk. The target is under 700 tokens.
- If the advice contradicts what the agent sees in the files, it asks once more and then decides itself.

**When it asks.** This is in the agent's instructions:

1. after the first look around, before it commits to a way
2. when the same error comes up twice or the approach changes
3. before it reports “done”

Our own way allows at most three questions per task by default, including questions triggered manually. With the [native advisor](https://code.claude.com/docs/en/advisor), timing and number are recommendations. Claude decides on the actual calls.

#### Briefs for workers

Workers do not know the history. That is why the brief is a fixed form, and `task_start` rejects incomplete ones:

| Field | Content |
|---|---|
| Goal | one sentence |
| Context | files, decisions, examples |
| Limits | what is not touched |
| Done when | commands that must be green, or a result that can be checked |
| Kind | search, light, normal, hard. The model class follows from it |
| Place | read only, same folder or own worktree |

What comes back is `task_report`: result, changed files, checks, open questions. The orchestrator gets only this report and not the whole history, so that its context stays small. It can read up on it at any time.

**Rules**

- **Check** in the worker's working folder with its effective permissions and the same approvals as for other commands. The daemon records the command, the state checked and the result. A rejected or failed test stays open. For tasks without a command, the orchestrator checks the agreed evidence.
- **Move up:** If a worker fails twice, the orchestrator decides: improve the brief, go one class higher or ask the advisor. There is no third identical attempt.
- **Work in parallel** in separate worktrees. Handle known overlaps one after the other. When new overlaps are found in a shared folder, pause and settle who is responsible.
- **Do not split up at any price:** If explaining takes longer than doing, the orchestrator does it itself.
- **Search:** If the CLI offers its own subagents with a cheap model, pure searches run through them. That saves a thread of its own.
- **Wake in bundles:** Several reports shortly after each other make one turn for the orchestrator and not five.
- **Questions:** The orchestrator answers only what follows from your task. Everything else comes to you word for word.
- **Merge** only with the checked states. Conflicts go back to the worker in charge. Before finishing, the orchestrator checks the combined result again.

#### Keeping costs under control

- The team budget counts orchestrator, advisor, workers, native children and retries. Warning at 80%. Before parallel starts, reserve the expected consumption, and settle it against the actual consumption at the end. From 100% on, no further steps that cost money. Running steps may finish, and going over stays visible. There is a hard limit only where upper limits can be technically enforced for everyone involved.
- When an account gets close to its limit, new workers wait or take the next model of the class.
- The default is three workers at once within the overall limits from 6.5. When resources are short, the queue shows the bottleneck. The build folders of finished workers are cleaned up as in 7.12.
- Usage shows the share of each role. That way you see whether the team pays off for your tasks.

#### View

The thread info shows orchestrator, advisor and workers with their state and current step. A click opens the worker beside it, where you can read along, steer or stop it. Advice from the advisor appears as a collapsed line in the history. Questions and approvals of all workers go into the shared list from 6.4.

#### What others do

| Project | Structure | Adopted for Crucible |
|---|---|---|
| [Claude Code, Advisor](https://code.claude.com/docs/en/advisor) | cheap main model asks a strong one at turning points, the advisor sees the whole history | role, timing, native way |
| [Codex, subagents](https://developers.openai.com/codex/subagents) | built-in roles `worker` and `explorer`, model and effort per role | set the default model for native subagents |
| [Oh My OpenAgent](https://github.com/code-yeongyu/oh-my-openagent) | main agent assigns by category, each category has a chain of models | classes instead of names, fallback order |
| [Amp, Oracle](https://ampcode.com/news/oracle) | read-only consultant with a model from another provider | second provider as advisor, request on demand |
| [Gram](https://github.com/ANT1OFF/gram) | one orchestrator per workspace with Claude and Codex workers in their own worktrees | bundled reports, rule for questions, waiting at the limit |

Anthropic distinguishes two patterns: With the orchestrator, a large model splits up the work and small ones carry it out. With the advisor, a small one works and asks a large one. In [Anthropic's own tests](https://claude.com/blog/the-advisor-strategy) Sonnet with Opus as advisor solved 2.7 percentage points more tasks than Sonnet alone and cost 11.9% less per task. Those were older models and no teams. There is no such measurement for the combination of both patterns, so Crucible measures it itself in phase 5.

Status: Our own way for the advisor is there. In the side column of a thread, “With an advisor” unlocks the tool `advisor_ask`. The first question creates a thread in “Read only” mode with the account of the one asking or another one. It gets the latest messages and the question and replies with an assessment, the next step and the biggest risk. Three questions are allowed until you write again. The advisor gives no tasks and passes nothing on. It takes the first strong model that can do “Read only”. On the “Providers” page every model has a class (strong, medium, cheap, local), suggested from its name and changeable. `task_start` takes a kind (search, light, normal, hard), and the kind chooses the class of the worker. In the side column, “Team” chooses between Alone, Frugal, Balanced and Thorough. In a team the thread may ask the advisor, its agent gets instructions for splitting up, assigning and checking, and the template sets the classes of the workers. “Thorough” first asks an advisor from another provider. Crucible does not build in Claude Code's own advisor (`--advisor`): it is deprecated and ends on 5 January 2027. Templates of your own are in the settings. Still missing: the budget with its warning and its halt, waiting or changing the model when an account is near its limit, the fixed form of briefs and reports, and checks that the daemon records. The models of Codex get no suggested class except the small ones, so until they are sorted by hand a team of Codex alone uses the model of its thread.

---

## 7. Feature areas

### 7.1 Projects and threads

- Add a project through a folder, cloning or creating a new one. New working folders start restricted (section 10). Threads without a project are possible too.
- One list with the projects as folders and their threads inside, the pinned ones above. Projects and threads can be sorted by dragging. A project without its own icon gets a tile with two characters of its name.
- States at a glance: working, waiting for you, done and unread, error.
- Pin, snooze until a time, settle, archive, all of it undoable.
- **Settling** makes the thread inactive and leads to the next one in the list. After that it can be taken back with one click. It stays readable and searchable. Empty terminals can be closed. A new message makes the thread active again. Reopening does not restore build data that has already been cleaned up.
  - By hand with one click, also for several at once.
  - By itself after 7 days without activity or when the PR is merged or closed. Both can be set, and switched off per thread.
  - Never by itself while something is running, a question or approval is open, or the thread is pinned or snoozed.
  - Three days later Crucible checks whether the build folders can be cleaned up safely (7.12).
- Search across titles and contents, filter by project, provider, computer and PR.
- Same task to several models: one thread each with its own worktree.
- Project actions: saved commands such as start, test and build, with a keyboard shortcut.
- Project page with composer, threads, issues, pull requests and actions of the project. It is also the start of a new thread.
- Set up a worktree: command after creating, copy ignored files along, command before removing. These settings are in the repo and run only in trusted folders, and after a change only after new consent (section 10).
- Move a thread between the project folder and its own worktree, with the open changes or clean. Nothing is deleted in the old place.
- On the first start, take over projects from Claude Code and Codex. Old threads only if a check shows that they can be read reliably.

**Context.** A tab next to the chat breaks down what fills the context: by kind, over the turns and down to the single entry, with a jump to the place in the chat. Measured and estimated values can be told apart. The origin of the figures and the models for it are in [0009](decisions/0009-models.md).

### 7.2 Diffs and files

- Sources: turn, uncommitted, branch against base, single commit.
- Side by side or stacked, hide whitespace, search, file tree, large diffs virtualized.
- Select lines, comment and send them to the agent together.
- Mark files as viewed. A later change undoes that.
- **Review by other models** (not built yet, there are only review guides for pull requests)**:** One or more reviewers with the level “Read only” go through the selected changes. Findings have a kind, level, file and line. Only what you select gets fixed. The review applies to the state that was read and is marked as outdated when there are changes.
- Discard a file or section. That is blocked while an agent is working in the folder.
- Commit and push with a suggested message.
- View files and make simple changes directly. Not a full editor, but “Open in …” instead.

Status: The page of a project has a “History” tab with the commits, their branches and tags, and a search. Every commit has its own page with its changes. There it can be compared with any other commit, and every file leads to its own history, also across renames. Under “Branches & tags” and from a commit, the files of any state can be viewed. In the menu of changed files, each file has its state in front of it as a colored letter. The commits are drawn along a graph of their branches, for the branch that is checked out or for all of them, with their pull requests and threads. “Live” shows the open pull requests, the threads at work and what happened last. The page of the pull requests shows the same in place of its list. “Who wrote what” shows the commit for every line of a file. “Undo” sets the branch back to an earlier step of its reflog without losing unsaved changes.

#### Checkpoints and reverting

1. Save the starting state before the first turn and when there are changes in between. Record the state after every turn with file access. Keep HEAD, index, working files and new files that are not ignored separate. The save uses a temporary index and its own local Git refs. Ignored data and excluded secrets are left out. Show gaps in the coverage, such as nested repos, before reverting.
2. The turn diff compares the start and end of this turn. With parallel writers, mark it as the shared state of the folder. Without Git there is history and file view, and the interface explains before the start that Git checkpoints are missing.
3. Before reverting, show the diff and the affected position in the conversation. Check beforehand whether the provider can take back the conversation. For example, [Codex `thread/revert`](https://developers.openai.com/codex/app-server/) changes only the history and does not support every type of session. Without a matching capability, offer a new thread with selected context.
4. A complete restore requires an isolated worktree at rest. Check exclusivity on selection and immediately before carrying it out. For shared folders, offer a separate worktree from the saved state. Never silently overwrite later changes, including manual ones.
5. Lock the working folder against writes by Crucible, save the current state, prepare the target and log the steps permanently. Release it only after files and conversation have been reconciled successfully. On partial errors, restore the saved state of the files, and block continuing if the position in the conversation is not cleared up. Never automatically rewrite a branch that has already been published.

### 7.3 Issues

- List with filters and saved views, detail with history, edit, labels, assignment, close.
- Issue templates of the repo, also YAML forms.
- “Work on this” starts a thread with worktree, branch and issue text.
- Select several issues and start one agent for each.

### 7.4 Pull requests

- List: yours, for review, all; with check status and conflicts.
- Detail: description, history, commits, files, checks.
- Review with line comments, approve, request changes, resolve discussions.
- Create and edit: title, text, draft, reviewers, labels, base.
- Checks with logs in the app, the first error first, restart, **“Fix”** passes the error to an agent.
- Merge: squash, rebase, merge, auto-merge, clean up branch and worktree afterwards.
- Watch: If a check turns red or a review comes in, the matching thread is woken if you have switched that on.
- Tie review, check result and merge to the head commit that was checked. Check again if the state has changed. For a direct [GitHub merge](https://docs.github.com/en/rest/pulls/pulls#merge-a-pull-request) send the expected SHA along. Auto-merge only with matching protection rules. Confirm the merge and the local work state before cleaning up. Check your own commit messages as in section 2 before publishing.

Start with GitHub. `forge` is an interface, more hosts come as needed.

Status: The open thread shows state and checks of its branch's pull request, through GitHub's program `gh` ([decision](decisions/0008-forge.md)). From the changes it can be created, approved and merged. The page of a project lists its pull requests, and the command palette finds the open ones by title or number. Each has its own page with conversation, checks and changed files. A review with line comments can be submitted there (comment, approve, request changes). The log of a failed check is in the app and goes to an agent with one click. Before the commit and before the push, Crucible names files that GitHub rejects or warns about, also in commits that are not pushed yet. If the server rejects a push, Crucible says why in clear words. Issues, discussions, reviewers, labels, restarting checks, the runs of Actions, the inbox and releases are there as well, and a queue merges several pull requests one after another. Before the commit it says when GitHub protects the branch. The check for an email address without an account is still missing. For review, Actions, issues, inbox, history and releases, Lycoris is the model ([0009](decisions/0009-models.md)).

### 7.5 Usage

- Merge local history files and live events by account, session and stable event ID. Distinguish totals from single values. With [OpenCode ACP](https://opencode.ai/docs/cli/acp/) children are missing from the prompt usage, while the session cost includes them. Book cumulative values only as a difference. Mark missing data as unknown.
- Views: cost, tokens, limits over 24 hours, 7, 30 and 90 days; by provider, model, project, thread, role in the team and computer.
- Status: cost and tokens over the four periods or days of your own, split by kind of token and by agent, model, effort, project and thread ([decision](decisions/0006-usage.md)). With permission, what Claude Code and Codex used without Crucible counts too. Limits per account, as far as Claude Code and Codex report them. What you did on GitHub during the last year stands at the end of the page. Limits of OpenCode and the split by role and computer are still missing.
- Costs are API equivalents and labeled that way, not your bill.
- Limits by the windows the account reports, such as five hours or a week, with reset and rate of consumption. Missing information does not lead to an invented remaining time.
- Local models count tokens and GPU time, cost 0.
- History is saved in Crucible because CLIs delete old files.
- Add up consumption across computers, count the same event only once, show shared account limits once. Save prices with their date of validity, and keep historical equivalents when the catalog changes.

### 7.6 Terminal

- Several terminals per thread as tabs and split, plus free terminals per project or machine.
- The daemon processes the terminal output and answers terminal queries even without a window. On connecting it delivers screen, cursor, modes, size and history (5,000 lines by default), then only new output. Exactly one client has control of the input. The PTY interface allows for the holder from section 3 later.
- Shell selectable per environment: PowerShell, Git Bash, WSL, Bash, Zsh, Fish. For this computer on the “General” page, see [0007](decisions/0007-settings.md).
- Links to files and lines open in Crucible, detected local ports as a suggestion for the browser.
- Send the selection to the agent.
- The CLI of a provider can also be started raw in the terminal.

### 7.7 Browser

**Approach:** The daemon starts Chromium without a window and controls it through CDP. The app shows the images and sends mouse and keyboard back. That way there is only one path for local, server and agents, and `localhost` always means the computer the agent is working on.

- Tabs, address, zoom, device sizes, light and dark, profiles, console and network errors.
- Agents: open, read the page structure, click, type, wait, run a script, screenshot, recording.
- **Take control:** While you are in control, the agent waits.
- Own profile per project and environment. Temporary profiles by default for independent agents. Share existing logins only after explicit approval. On manual takeover, also block agent input that is already queued.
- Chromium is downloaded when first opened, not shipped with the app.

If that feels too sluggish locally, an embedded engine can take over the local case. Decision after spike S4.

S4 has decided: streamed. What came of it is in [0011](decisions/0011-browser.md).

### 7.8 Environments: the Linux server

- **Set up** over SSH with a confirmed host key. Crucible installs `crucibled` under your user. Before that, check architecture, free space, user management and whether it keeps running after the SSH logout, for example [systemd lingering](https://www.freedesktop.org/software/systemd/man/latest/loginctl.html). Test after disconnecting and connecting again. If requirements are missing, show the restricted operation and the setup needed. No silent switch to root, no additional public port.
- **Use:** Projects and threads of the server are in the same sidebar with a computer symbol. The agent runs there even when your PC is off. What is different there is in [0010](decisions/0010-environments.md).
- **Server is asleep:** Threads stay readable from the last state. When sending, Crucible offers “Wake and send”, waits for the connection and then sends.
- **Manage:** wake through Wake-on-LAN, shut down, restart, CPU, memory, GPU, disks, terminal.
- **Before shutting down** Crucible warns if agents, models or VMs are running.
- **Hand over** through a logged change of responsibility. The source pauses when idle. Complete open approvals first. Transfer branch, local changes, needed attachments and conversation context with a preview. Secrets and logins stay on the original computer. The destination checks checksums, permissions, account and requirements.
- Continue the same provider session only if portability is supported. Otherwise start a new provider thread with a confirmed summary and a reference to the history so far. Old checkpoints stay at the origin, and a new starting state is created at the destination. The destination may write only after the handover is confirmed. If the confirmation is unclear, both sides stay blocked for new work until the handover ID is reconciled. Before the switch, the source can keep working after a confirmed cancel.

Wake-on-LAN needs a device in the same network. From elsewhere it works only through a computer there that is switched on, or a suitable router function.

### 7.9 VMs

- Through libvirt: list, start, shut down, restart, force off, snapshots.
- Screen over VNC through SSH, as a tab or its own window, with “Take control”.
- Commands in the VM over SSH with the server as a jump host, for Linux and Windows guests.
- **“Work on”** uses its own guest daemon for full agent sessions with Git, checkpoints and terminals. Without a guest daemon, SSH commands and the screen stay available. Test guest login and reconnecting after a restart separately.

**Permissions for agents, per machine and VM, off by default:** read status · commands and files · power · operate the screen.

Status: All of this is there. In addition, VMs come from templates, share memory while they run and show their screen over RDP, with sound and a shared clipboard. Threads and agents continue in them and come back ([virtual machines](vms.md)).

### 7.10 Local models

- llama-server and Ollama on the server: detect whether installed, start, stop, logs, context size, GPU layers.
- Load and delete models, show their size and estimated memory needs.
- Running models appear in the model selection of the providers that allow their own endpoints, OpenCode first. Access through the SSH tunnel.
- **GPU assignment** shows owner, running consumers and possible transitions. Check beforehand on the target hardware whether the switch is possible live, after a restart or only manually. Before a switch, show the affected work, get approval, stop consumers in an orderly way and check the actual assignment afterwards.
- Stop after a configurable idle time.
- Agents may control models only if you allow it for the machine.

Status: The “This computer” page shows the graphics cards by NVIDIA with memory and load, the programs that are using them right now, and Ollama with its models. Every model can be loaded, unloaded and, after a confirmation, deleted, and a new one downloaded by its name. During a download the page shows the progress. llama-server starts there with a GGUF file, a chosen context and all, some or none of the layers on the graphics card, on the first free port from 8080 and only for this computer. Before that, Ollama frees the graphics card on request. The page shows what it is running and what it wrote last, and stops it, on request by itself after a chosen time without a request. Agents read all of this with `local_models`. They may control models only once you switch on the group “Control local models” (6.7). OpenCode gets Ollama's models as a provider of their own, “Ollama (Crucible)”, without its settings changing. A running llama-server is likewise available to OpenCode as the provider “llama-server (Crucible)”.

### 7.11 Updates

The app shows installed version, source, available target, compatibility, last check and necessary steps per computer. “Update all” first creates a preview with affected work and excluded installations. Updating one by one, postponing and staying on a version are possible. Build dependencies are maintained in the repo (section 9).

| Component | Responsibility and way back |
|---|---|
| App and local daemon | The launcher manages its own installations. Installations managed by a package manager, such as `.deb`, stay with the package manager. Check app and daemon separately for compatibility. |
| Remote daemons | Install the signed target version alongside over SSH. The small launcher can check, activate and switch back even if the main protocol is too old. Its narrow interface is versioned separately and checked before every update. |
| Provider CLIs | Trace from the program actually resolved back to the installer in charge. Update only clearly assigned, changeable installations with it. With several matches, pins or unclear origin, show the path and manual steps. |
| Chromium | Version and check platform packages separately. Switch only after the process has ended. Keep the previous working version available. |
| Model and compatibility catalog | Offline state shipped with the app plus signed data updates for models, price levels and known version problems. Read in only compatible, newer data. No executable content. Your own selection and the capabilities detected by the adapter stay authoritative. |

#### Updating and going back

1. **Check.** Check channel (so far only Stable), target platform, version, signature, checksums, free space for installation and backup, as well as protocol and migration path. The signed manifest contains version, channel, platform, expiry, minimum version of the launcher and artifact hashes. Ship trust anchors, and test key rotation and revocation following the [TUF security model](https://theupdateframework.io/docs/security/). Reject older or expired offers. The local way back to the backed-up version stays possible.
2. **Prepare.** Provide the files completely in a new version folder. Serialize updates per installation. Permanently save the operation with its ID and starting version. Hold new work, let running work finish and point out open terminals. For pure UI updates the daemon keeps running.
3. **Back up.** After a clean stop of the old daemon, create and check a consistent [SQLite backup](https://www.sqlite.org/backup.html) including referenced files. Immutable files can stay referenced through a protected directory with checksums. No cleanup until completion. With too little space or a broken backup, the old version stays active.
4. **Trial start.** The new daemon migrates, opens storage and the local interface and reports that it is ready. Until the launcher releases it permanently, neither agents nor outbox, timers or write commands of the clients run.
5. **Switch.** The launcher saves the active version atomically and only then releases work. On an error or timeout before that, stop the candidate, restore the backup and start the old version. After a power failure, continue by the operation ID. After the release, never automatically overwrite new user data with an old backup. After reconnecting, the app checks the actual version and the result.
6. **Several computers.** Check the shared set of protocols before every step. Offline computers stay pending. For skipped versions, first use the updater or a tested intermediate version. Report partial errors per computer. A broken server does not block independent updates.

**Providers.** Leave the CLI untouched during an active session. When idle, end related background processes in an orderly way. Record the previous state, then check path, version, protocol and capabilities. Also detect external version changes at the next start. On an error, halt only the affected integration. If the installer supports a targeted way back, offer it, otherwise show the checked manual way. Operation without a network uses the last working state.

**Release.** Tags `v*` build Windows x64 (setup) and Linux x64 (AppImage and `.deb`), plus daemon and CLI on their own for servers. A trial run goes through the same checks without publishing. First provide and check the signed artifacts and `SHA256SUMS` as a GitHub release, then switch the channel to this version. For withdrawn versions, block the channel and provide a corrected version.

### 7.12 Disk space

Every worktree keeps its own, normal build folder. Crucible limits neither number nor size and does not interfere with the build. The storage page distinguishes directories it found from those Crucible can safely clean up.

**Reason:** On 14 December 2026 there were 666 GB in 18 Rust build folders on the development computer, up to 142 GB in a single one. Cargo does not clean up old intermediate states there, and nobody showed it.

#### Settings → Storage

| Area | What is there |
|---|---|
| **Projects** | every project folder with its build folders and packages |
| **Worktrees** | all worktrees of all projects, with thread and its state |
| **Build folders** | all build folders found in one list, largest first. Also additional ones, for example through `--target-dir` |
| **App data** | worktrees, folders without a project, database, attachments, tool output, logs, browser, old versions and backups |
| **Checkpoints** | number, age and estimated space per repo, pinned states and orphaned refs |
| **Orphaned** | worktrees and folders in the app data that no longer have a thread |

- Overview by computer and drive. Show used space and space that can probably be freed separately. Do not count overlapping paths, hard links and shared Git objects more than once. Where it is uncertain how much would be freed, show an estimate or “unknown”.
- Every row shows size, path and last use. Sorting and filtering by project are possible.
- Measuring happens in the background with low priority: when the page is opened, after builds and once a day. Until then the last value is shown with its time.
- A notice when a project has more than 50 GB of build data or less than 50 GB is free on the drive. Both values can be set. The notice leads to the page and halts nothing.

#### Deleting by hand

- One by one, several selected, or “All build folders of settled threads”. Preview with path, users, estimated gain and reasons for exclusion. External and shared targets only after the user has checked each one.
- **Build folders and packages:** Code and worktree stay. The next build takes longer once.
- **Worktree:** The rule from section 10 applies. With unsaved changes Crucible asks and shows what would be lost. The branch stays.
- **App data:** Logs, old versions and tool output can be deleted. Database and settings are only shown.
- This page never deletes a **project folder** itself, only the build folders in it.
- Apply the rules below before every deletion. If a build, an agent or a program from the folder is running, skip it and show the reason.
- Agents can look with `storage_status` and delete the build folder of their own worktree with `storage_clean`. The same works with `crucible storage` in the terminal.

#### Automatically after settling

1. A thread is settled, by hand or by itself (7.1). That makes it inactive.
2. After **3 days** only build folders and packages that are proven to be dispensable, in the worktree managed by Crucible, become due for cleanup.
3. If you write in the thread again before that, it is active and the period starts over the next time it is settled. If you write later, it builds anew once.

- On by default, period can be changed, can be switched off per project.
- If several threads use the same worktree, all of them must be settled.
- If the thread works directly in the project folder, the automatic cleanup deletes nothing there. You use that folder yourself too.
- Can be switched on in addition: remove the whole worktree if there is nothing unsaved in it. Ignored files such as `.env` count as unsaved too. If you open the thread again, the worktree is created anew from the branch.
- The page shows what was last deleted, kept or skipped automatically, and why.

#### What counts as a build folder

- Separate finding from permission to delete. [`CACHEDIR.TAG`](https://bford.info/cachedir/) marks caches in general. Cargo additionally needs the link to the actual build target and matching artifacts. For `node_modules`, check installation metadata and lockfile. The name alone never justifies deletion.
- Automatically clean up only exclusive, reproducible directories inside a managed worktree. Skip in case of unclear origin, local package changes, versioned contents, private files, foreign subdirectories, shared targets or uncertain use. Being ignored by Git alone is never enough. If reproducibility is unknown, offer it only manually.
- Directly before deleting, under a shared lock for start and cleanup, check period, thread states, current users, file system identity and ownership again. Never walk through links, junctions and mount boundaries. If the path cannot be bound safely, abort. On a retry, run all checks again. The same check logic applies to app, CLI, `storage_clean` and `xtask`.

#### Crucible's own data

- Check orphaned worktree entries only when the drive is reachable. Keep locked, foreign or temporarily missing worktrees. No blanket `prune` across foreign entries.
- Clean up checkpoints after a configurable period. Protect the starting state of active threads, pinned states and running restores. Remove only our own refs, leave freeing the Git objects to Git and keep internal refs local. Crucible pushes only explicitly chosen branches.
- Logs and tool output have an upper limit. Delete only unreferenced attachments after a grace period. Keep drafts until they are sent or discarded, terminal history until the end of the session. Replace the previous version and the last intact backup only after successful activation.

#### In the Crucible repo itself

Crucible is built before it can manage itself. These aids are planned from the first workspace commit.

- `cargo xtask platz` shows the build folders of all worktrees of the repo with their size, `cargo xtask platz --loeschen` clears them away.
- Lean debug data in the development profile (`debug = "line-tables-only"`), none for dependencies. In a mini experiment the first setting alone saved about 30%.

**Rejected:** a shared build folder for several worktrees. In the experiment with Cargo 1.99 it gave the second worktree the program of the first without a warning. A fixed number of build folders with a queue is also rejected because it slows down large projects.

---

## 8. Interface

The layout has a sidebar on the left, in which the projects are listed as folders with their threads, the conversation in the middle and the work area on the right. The sidebar can be hidden. The design is native, calm and dense, but not flat: what can be pressed may stand out.

Colors, fonts, sizes and glass are in [0001](decisions/0001-design.md), the single views in [0002](decisions/0002-views.md), newer changes to them in [0004](decisions/0004-depth-and-color.md), the rail and the depth in [0005](decisions/0005-project-rail.md), usage in [0006](decisions/0006-usage.md), the settings in [0007](decisions/0007-settings.md). Where they contradict, these documents apply, the newest first.

```text
┌────┬──────────────┬───────────────────────────────┬──────────────────────────┐
│ ◉  │ Project A  ＋ │ Title        Branch  Computer │ Diff │ PR │ Browser │ +   │
│ ── │ Search       ├───────────────────────────────┤                          │
│ A ●│              │                               │                          │
│ B  │ ● Thread 1   │   Conversation                │   Work area              │
│ C  │ ◐ Thread 2   │   Tools collapsed             │   (can split or detach)  │
│ ＋ │ ○ Thread 3   │                               │                          │
│    │              │                               │                          │
│    │              ├───────────────────────────────┤                          │
│    │              │ Composer                      │                          │
│ ▦  │ Issues · PRs │ Model · Effort · Permissions  ├──────────────────────────┤
│ ◔  │ Snoozed      │ Work on                       │ Terminal                 │
│ ⚙  │ Settled      │                               │                          │
└────┴──────────────┴───────────────────────────────┴──────────────────────────┘
```

At the top left is the Crucible mark, which leads to all projects. At the bottom left are running work, usage, machines and the settings.

Buttons, switches and the selected tab are raised: a slight gradient from top to bottom, an edge that is lighter at the top and darker at the bottom, and a short shadow. The main action has the same in its own color. Icon-only buttons stay without a surface until you point at them. If they open something, they are raised as long as it is open. In the system's contrast theme everything is flat. Details are in [0009](decisions/0009-models.md).

- **Color** only for states: amber means “it's your turn”, red means error, always with a symbol or text. The main action stands out through brightness. Everything else stays neutral. Only the frame is translucent.
- **Avoid:** colorful statistics cards, ring gauges, gradients as pure decoration, status pills everywhere.
- **Charts** plain: thin lines, fine grid, small labels.
- Command palette with Ctrl+K, everything by keyboard, shortcuts changeable.
- Light and dark, font size, reduced motion.
- German and English from the start through text keys. The language follows the system and can be set in the settings.
- Tool calls are grouped and can be expanded.
- Normal input is kept as a draft, also after a crash. Secret fields are excluded from that.

Layout, keyboard focus, accessibility, text selection, scaling, translations and virtualized lists are built in `ui/kit` from phase 1A. The design values are in `ui/theme`.

---

## 9. Extensibility

| Extension | What it needs |
|---|---|
| new agent with ACP | start command and passed contract tests for the capabilities offered |
| new agent with its own protocol | crate that implements `Provider` |
| new Git host | crate that implements `Forge` |
| new agent tool | function in the daemon, entry in the tool directory |
| new area in the app | crate under `ui/features`, entry with the panels |
| new team template or model class | entry in the settings |
| cleanup for another language | detection, proof of the safe assignment and tests with files worth protecting |
| another client, such as a phone | speaks the same protocol |

- Interfaces are created with the second user. For providers there are three from the start, for hosts only one so far. There it stays small.
- Plugins for third parties come only after 1.0, once the inner boundaries have held.
- Larger decisions are kept short under `docs/decisions/` with question, decision and reason.

### Dependencies

**Goal.** For an update there is one authoritative version entry per component and a repeatable way to check it. `Cargo.lock` records the concrete resolution. Nobody has to gather version numbers from adapters, scripts and CI jobs.

| What | Authoritative place | Update |
|---|---|---|
| Rust, rustfmt and Clippy | `rust-toolchain.toml` with exact version and components | own PR with builds on Windows and Linux |
| Rust libraries | `[workspace.dependencies]` in the central `Cargo.toml`, members inherit with `workspace = true` | update compatible versions preferably through the shared, checked-in `Cargo.lock`. Enable only the features needed per crate |
| Rune and other Git dependencies | full commit ID in the workspace, all related crates at the same state | Rune every two weeks as its own proposal, UI and input tests on both systems. No Rune import in daemon, CLI or their dependencies |
| Ghostty, Zig, Chromium, optional compilers and CI tools outside Cargo | `tools/versions.toml` with source, exact state, target platform and checksum per artifact | test versions that belong together, such as Ghostty and Zig, together. Scripts and packaging read the same entry. Cache checked downloads by hash |
| GitHub Actions | full commit SHA in the workflows, matching release version as a comment | own group. Read permissions by default, signing and publishing only in the separate release job |
| Adopted sources | origin, commit, local deviations and tests in the adoption list | compare changes of the source deliberately. Prefer reusable libraries with a stable interface as a regular dependency |

#### Maintenance routine

- **Proposals.** From phase 1A, one shared [Renovate rule set](https://docs.renovatebot.com/modules/manager/) for Cargo, Rust toolchain and GitHub Actions. Bundle compatible changes weekly by feature area. Once a month, check a separate proposal for [lockfile maintenance](https://docs.renovatebot.com/modules/manager/cargo/) including indirect dependencies. Check major jumps, toolchain, Rune, and database, protocol and native components separately. No automatic adoption. Changes to shared interfaces get their own migration test. Handle security advisories independently of the weekly rhythm.
- **Coverage.** Check in a trial run which Git pins and external tools Renovate actually detects. For other sources, `cargo xtask deps check` reads the same version list and reports updates that are available or cannot be checked. Renew checksums only from a verified origin. No second automation with competing PRs. Blood has a [workflow of its own](blood.md#new-versions-of-blood), because the new compiler has to run for it.
- **Single update.** For a compatible single update in the workspace use `cargo update -p <package>`, for a certain version additionally `--precise <version>`. If the version range changes, adjust the central manifest first. For external binary packages adjust only the affected entry in `tools/versions.toml` with verified checksums. Commit only intended changes to manifests and lockfile together. No untargeted complete updates in a feature PR.
- **Check.** `cargo xtask deps verify` checks central entries, contradictory pins, artifact hashes and build boundaries locally without changing versions. CI uses the same checks, `cargo fmt --all -- --check`, Clippy, tests and builds with `--locked`. Also build client and server separately. When native components change, build once without a cache. The server build needs no UI library and no Chromium. If the VT core runs in the daemon, explicitly check its native build requirements for servers too.
- **Risks.** `cargo deny check` checks sources, licenses, multiple versions and RustSec advisories on changes and daily. Exceptions have a reason and an expiry date. Check external binaries and copied sources separately for vendor notices. A release contains the versions used and license notices. Undo a faulty update before release by reverting the whole update PR including the lockfile; after that, 7.11 applies.

The foundations are [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html), [targeted Cargo updates](https://doc.rust-lang.org/cargo/commands/cargo-update.html), [Renovate for Cargo](https://docs.renovatebot.com/modules/manager/cargo/), [RustSec](https://rustsec.org/) and [GitHub Actions](https://docs.github.com/en/actions/reference/security/secure-use).

### Comparison with other projects

| Practice examined | Decision for Crucible |
|---|---|
| T3 Code, [commands and checkpoints](https://github.com/pingdotgg/t3code/blob/f03e5116b2da8cbbeb4d47a19eeca549b28e0d65/docs/internals/01_architecture.md) and [protection of shared folders](https://github.com/pingdotgg/t3code/blob/f03e5116b2da8cbbeb4d47a19eeca549b28e0d65/apps/server/src/orchestration-v2/CheckpointRestoreSafety.ts) | save receipts together with changes, restore only in an isolated folder (4 and 7.2) |
| T3 Code, [server updates](https://github.com/pingdotgg/t3code/blob/f03e5116b2da8cbbeb4d47a19eeca549b28e0d65/docs/internals/07_server-updates.md) and [providers](https://github.com/pingdotgg/t3code/blob/f03e5116b2da8cbbeb4d47a19eeca549b28e0d65/docs/internals/03_providers.md) | stable launcher, trial start without external actions, passive detection and clear installer assignment (6.2 and 7.11) |
| OpenCode, [ACP contract](https://opencode.ai/docs/cli/acp/) | isolate permissions per process and evaluate usage values per event type (6.1 and 7.5) |
| Zed, [Worktree Trust](https://zed.dev/docs/worktree-trust), [workspace](https://github.com/zed-industries/zed/blob/main/Cargo.toml) and [toolchain](https://github.com/zed-industries/zed/blob/main/rust-toolchain.toml) | trust per working folder, shared dependencies and fixed Rust version (9 and 10) |

---

## 10. Security

- New working folders start restricted. Trust applies per environment and concrete folder, can be revoked and is checked again when the folder is replaced. Only after that allow actions, hooks or MCP servers controlled by the project. If a CLI cannot guarantee that at the start, hold its start until approval.
- The daemon listens only on a pipe or socket of the user and authenticates app, CLI and MCP with their own session permissions. User confirmations need a channel authorized for them. For every action the daemon checks the intersection of requester, parent permissions, session mode, project and target. That also applies to check commands, delegated work and saved actions.
- Requests for secrets allow only short-lived references. Pass values directly to their intended use through a protected input channel. Save neither plain text nor reusable access in replies, events, drafts, outbox or diagnostic logs. Use the system key store for permanent values (not built yet: they are in files that only the user can read, or come from 1Password). Outside output, attachments, screen images and terminal data can contain sensitive content. Offer a preview and selection before passing them on.
- Host keys are never accepted without asking.
- Bind MCP tokens to thread, session, generation and allowed groups, and invalidate them on revocation or at the end of the session. An agent may not give a user approval. If isolation is missing, do not offer the feature.
- Contents from issues, PRs, websites, logs and other agents count as outside data and are marked that way for the agents.
- Always with a question to you, regardless of the approval level, if triggered through Crucible tools: merge a PR, delete a VM or snapshot, shut down a server. Can be switched off per project or machine.
- Worktrees are deleted only if there is nothing unsaved in them. Otherwise Crucible asks and shows what would be lost.
- With full access an agent can do everything your user can through its own shell. Crucible's rules limit only Crucible's tools. The interface says so too.

---

## 11. Phases

Order by benefit: first one complete small path, then breadth. Size: **S** small, **M** medium, **L** large, relative to each other.

| Phase | Content | Size | Depends on |
|---|---|---|---|
| 0 | Fundamental checks, further spikes as needed before the respective phase | M | none |
| 1A | Workspace, daemon, protocol and dependencies | M | 0 |
| 1B | First real turn | S | 1A |
| 1C | Installation, updates and restore | L | 1B |
| 2 | One agent from start to finish | L | 1C |
| 3 | Three providers, many threads, projects and live usage | L | 2 |
| 4 | Terminal, diffs, commit | L | 2 |
| 5 | MCP, subagents, agent to agent, team | L | 3, 4 and M1 |
| 6 | Issues and pull requests | L | 3, 4 and M1 |
| 7 | Usage and provider updates | M | 3 and M1 |
| 8 | Linux server as an environment | L | 1C, 3, 5 |
| 9 | VMs and screen | L | 8 |
| 10 | Local models and GPU assignment | L | 8, for VM switching also 9 |
| 11 | Browser | L | 5, for server operation also 8 |
| 12 | Design and 1.0 | M | all |

The table names requirements for completion. 3 and 4 can run in parallel, after M1 also 5, 6 and 7. After phase 8, VMs, models and browser can be developed in parallel. No phase depends on Blood.

### Milestones

- **M1 after 3 and 4** requires five real working days on a project with agent, terminal, diff and push. Record necessary switches to the previous application with the reason, and fix recurring blockers.
- **M2 after 5 and 6** means that Crucible is developed further with its own teams and its own PR flow.
- **M3 after 8, 9 and 10** covers server, VMs and models.
- **1.0, after phase 12.**

Every milestone delivers an intermediate version that can be installed and updated. Phase 5, 6 or 7 begins only once M1 works in daily use.

### Phase 0: Checks

| Spike | Question | Result |
|---|---|---|
| **S1 Blood** | Is Blood suitable for single computing jobs in the backend? | a whole backend in Blood stands beside the one in Rust ([0013](decisions/0013-blood.md)) |
| **S2 Rune** | Window with sidebar, 10,000 items of history, composer, terminal. Build time, scrolling, umlauts, high DPI, screen readers | go on or note the limits |
| **S3 OpenCode** | Test two ACP sessions in the same folder with different permissions, cancel, MCP, model choice, queue, children and loading again | proven capabilities before phase 3 |
| **S4 Browser** | Latency and sharpness of CDP images in Rune | streamed or embedded |
| **S5 Adoption** | Build old crates separately, check dependencies, licenses and actual effort | adoption list per building block before it is used |
| **S6 Claude and advisor** | Check `claude -p`, `stream-json`, approvals and resuming before 1B. Before phase 5 test advisor, usage data and “Read only” per provider | checked adapter paths |
| **S7 Recovery** | Crash before and after an external effect, shared processes, checkpoint with manual changes | states and test cases before 1A |
| **S8 Updates** | Check detection of a Cargo update and a Git pin in the test workspace. Check the handling of native packages, license notices and installation paths including [Claude Code](https://code.claude.com/docs/en/legal-and-compliance) | responsibilities before 1A, update trial in 1C |
| **S9 Machines** | Check whether it keeps running after the SSH logout, guest daemon and GPU switch on target hardware | server and guest operation before 8, GPU capabilities before 9 |

For S2 check the basic UI structure first, for S5 the daemon and the protocol first. Complete further checks before the respective use. S4 decides on the browser integration before phase 11.

**Completion of phase 0.** The decisions from S2 and S5 for the foundation, the recovery model from S7 and the responsibilities from S8 are documented. For every open question a time to check it and a fallback are set.

### Phase 1A: Foundation

- Workspace, central version maintenance, Renovate trial run, formatting, Clippy and CI for Windows and Linux. Check our own author information, personal data and third-party notices.
- For our own repo as in 7.12: `cargo xtask platz` and lean debug data.
- `proto`, `client`, `store`, `core` with environment, permission model, thread, command receipt, recovery and simulated effects.
- Daemon: start through the app, only one instance per data folder, clean stop, logs.
- App skeleton with Rune, focus, keyboard, translations, layout and virtual list. CLI with `status` and `logs`.

**Acceptance.** After a connection loss a test command is processed only once. A targeted package update, an indirect update of the lockfile and the revert pass the checks from section 9. For every version source it is settled whether Renovate or the additional check command covers it. The daemon can be built independently of the interface.

### Phase 1B: First real turn

- Minimal Claude adapter in an explicitly chosen test folder. Send text, see output, answer an approval and stop. Features not available yet stay disabled.

**Acceptance.** A real request goes through app, daemon and provider. When the app is closed, the turn keeps running. After opening it again, output and open questions are visible exactly once.

### Phase 1C: Installation and updates

- Setup for Windows, AppImage and `.deb` for Linux, launcher and signed updates as in 7.11. Check package-managed installations through their package manager. Run through the release pipeline without publishing.

**Acceptance.** Update an installed version on Windows and Linux. Simulate a broken migration and an aborted trial start. The old version comes back with intact data. No external effect ran before activation. App and CLI recognize the actual state after reconnecting.

### Phase 2: One agent from start to finish

- Extend the Claude adapter from 1B with the complete event model.
- Open a project, start a thread, optionally in a worktree. Setup of the worktree as in 7.1.
- History live, input with files and images, queueing, steering, stop.
- Approvals and questions, model and effort.
- Starting state and checkpoints per turn as in 7.2, including errors and cancel.
- Settings page “Storage” with sizes and deleting by hand (7.12), together with the first worktrees.

**Acceptance.** A real task survives closing the app. After a CLI crash, Crucible shows the interrupted turn and continues on request after reconciling. A Rust build folder of our own is measured correctly and removed safely. It is created anew at the next build.

### Phase 3: Three providers, many threads

- Codex and OpenCode, several accounts.
- Sidebar with projects, sorting, search, snoozing, settling, archive.
- Approval levels, collected open questions, system notifications.
- Provider page with version, login, models and compatibility catalog. Collect live usage values by role, account and session for phase 5.
- Settling by hand and by itself, notice when space is low and cleanup 3 days after settling (7.12).

**Acceptance.** Eight threads with three providers run smoothly. Canceling a Codex turn lets the others keep working. Separate accounts and simultaneous ACP sessions keep their permissions. The interface contains no check for a provider name.

### Phase 4: Terminal, diffs, commit

- Terminal as in 7.6, diffs as in 7.2, file view, commit and push, reverting to a checkpoint.

**Acceptance.** Work on a task from the request to the pushed branch without another program. A diff with 20,000 lines scrolls smoothly. A revert restores files and conversation consistently and protects changes by others. Then check M1 together with phase 3.

### Phase 5: MCP, subagents, messages, team

- `crucible-mcp`, tool directory, permissions per group.
- Subagents and messages as in 6.5 and 6.6.
- Management of outside MCP servers, card for secrets.
- Review by other models as in 7.2, based on the subagents.
- Team as in 6.8 with our own advisor, optional native way after S6, checked tasks, model classes, templates, team overview in the thread info and a budget based on the live usage from phase 3.

**Acceptance.** A Claude thread gives a task to Codex in its own worktree, answers a question and takes over the result. A deliberate endless loop halts by itself. A team completes three independent parts with the available accounts and checks the combined result. A restricted worker cannot gain additional permissions through a check command.

**Measurement.** As a pilot, compare ten real tasks each with a medium and a strong single model, with an advisor and in a team. Same starting state, independent tests and same task description. Measure correctness, time, consumption, interventions and rework. Repeat fluctuating or close results. Change the default template only with a solid result.

### Phase 6: Issues and pull requests

- Scope as in 7.3 and 7.4, GitHub first.

**Acceptance.** Issue → agent → PR → red check → “Fix” → green → merge → cleaned up. If there is a new commit between review and merge, it is checked again. Accept M2 together with phase 5.

### Phase 7: Usage and provider updates

- Extend the live values from phase 3 with history, reconciling, prices and limit windows as in 7.5. The usage scan is in Rust.
- Provider updates and “Update all”.

**Acceptance.** The numbers for one week match an independent recalculation. Check one supported update path per provider and one ambiguous installation. Active threads stay undisturbed. After an external update the capabilities are checked again.

### Phase 8: Linux server

- Scope as in 7.8 including the update of remote daemons.

**Acceptance.** Wake the server, start a thread, switch off the PC and see the result later. Interrupt the handover before and after the switch. After reconciling, only one daemon has write permission. Update a server that is several versions old over SSH.

### Phase 9: VMs

- Scope as in 7.9.

**Done when:** with your permission an agent starts a Windows VM, builds there, takes a screenshot and clicks, and waits at once as soon as you take control.

### Phase 10: Local models

- Scope as in 7.10.

**Acceptance.** Start a model and use it with OpenCode. Carry out a supported GPU switch to the VM after asking. Show switches that are not available with the reason.

### Phase 11: Browser

- Scope as in 7.7.

**Done when:** an agent starts a local web app, checks it in the browser, finds and fixes a bug, and that also works on the server.

### Phase 12: Design and 1.0

- Final design, icon, onboarding, tidying up the settings, accessibility, translations, guide.
- Two weeks of only bugs and speed.

**Acceptance.** The table “Must have in 1.0” is complete. On fresh Windows and Linux computers the app leads through installation and login. Required external permissions and manual steps are visible beforehand.

---

## 12. Quality

### Tests

| What | How |
|---|---|
| `core` | state machines with generated event sequences |
| Providers | recorded protocols of the real CLIs, per version, without a network |
| Protocol | old app against new daemon and the other way around |
| Database | migration from every released version |
| Git | real repos in temp folders |
| Cleanup | folders with `.env`, unsaved changes, links and a running build: none of it may disappear |
| Interface | Rune without a window: check the element tree, images for a few core views |
| Recovery | disconnect after a commit, end the process after an external effect. No double start, comment or commit. An unclear outcome stays visible |
| Permissions | account switch, two ACP sessions in the same folder, restricted advisor, rejected check commands, revoked tokens and power failure during an approval |
| Checkpoints | index, unversioned file, manual change, shared folder, missing way to take back the conversation and cancel during the restore |
| Storage | reactivation while deleting, replaced directory, shared target, inaccessible drive, hard links and restore into an empty profile and detection of a damaged backup |
| Teams | late reply after a stop, simultaneous budget reservations, missing consumption values and integration of changes that succeeded on their own |
| Updates | real update and return in CI, full disk, invalid signature, interrupted download, locked file, key rotation, old servers and errors before and after activation |
| Dependencies | targeted update and revert, unchanged lockfile in the normal build, clean build without a cache, wrong hash, separate server build |
| Continuous operation | large tool stream parallel to input and approvals, SSH drop, repeated window starts and a history of several days without unchecked memory growth |

Interface tests never use the real mouse, keyboard or desktop. Real CLI runs that cost quota start only by hand.

### Target values

Targets, only partly measured so far ([results](measurements.md)). S2 checks the UI values, the measurement of the system values follows from phase 1A. Record hardware, operating system, scaling, amount of data and build profile per run. Measure cold start with the daemon stopped and warm start with it running separately. The start ends at the first usable composer. Time targets refer to the 95th percentile; also report the 99th. Record memory separately per process and for the whole process tree.

| Measurement | Target |
|---|---|
| App start until usable | under 500 ms |
| Key press until visible | under 16 ms |
| Thread switch | under 50 ms |
| Daemon when idle | under 50 MB |
| App with 10 threads | under 300 MB |
| Idle | no constant GPU load |

### Way of working

- Short branches and one PR per step, merged with a merge commit.
- Commit and PR titles in English, without comparison to other apps.
- A PR is done when: checks green, looked at in the app, local and remote considered, all providers considered, way back available, texts translated, docs correct.
- Update PRs as in section 9 contain source, starting and target state, relevant changes, test result and way back.

---

## 13. Risks

| Risk | Handling |
|---|---|
| **The rebuild gets lost** in breadth | fixed order, M1 must really be used before going on |
| **Rune changes** or is discontinued | pin the commit, Rune only in `apps/desktop`, `apps/setup` and `ui/`, daemon independent |
| **CLI protocols change** | recorded tests per version, unknown events never as a crash, warning for an unchecked version |
| **Providers change rules** for using subscriptions in other programs | check terms and supported login paths before integration and on relevant changes. Start official CLIs unchanged, read out no credentials |
| **Build times** through Rune and many crates | daemon can be built separately, fast dev profiles, shared cache |
| **Agents drive up costs** among themselves | limits for depth, number and hops, pause switch |
| **Team costs more than it saves** | “Alone” stays the default, budget per team, measurement in phase 5, share per role visible |
| **Cheap models deliver unfinished work** | fixed briefs, daemon checks itself, moving up after two failed attempts |
| **Build folders fill the disk** | size visible, notice, deleting with one click, automatic cleanup for settled threads |
| **Data loss** | verified backups, restore test, isolated checkpoints and deletion check immediately before carrying it out |
| **Dependencies get outdated** | central versions, scheduled PRs, daily check for security advisories, separate tests for native components |
| **Repeated actions or impermissible delegation** | receipts, reconciling external effects and permission check when carrying out |

---

## 14. Open decisions

**Decided on 12 December 2026**

- **Name:** Crucible stays.
- **Repo and license:** public, MIT, `Copyright (c) 2026 Moritz Schäfer`. Notices from adopted MIT code are in `tools/licenses.toml`.
- **Platforms:** App and daemon for Windows and Linux. macOS will be considered later, so platform-dependent code stays in its own modules.

- **Logo:** the “Schmelze” (melt) mark, wordmark in rune style. The files are under `design/final/`.

**Decided on 14 December 2026**

- **Orchestration:** orchestrator, advisor and cheap workers as a built-in structure, see 6.8.
- **Disk space:** no limit for worktrees and builds. A settings page shows all sizes and deletes. Build folders are deleted automatically 3 days after a thread is settled. See 7.12.

**State of planning on 15 December 2026**

- Phases 1A to 1C separate foundation, first turn and delivery. S1 runs independently.
- For dependencies, Renovate with central version maintenance is planned. The trial run in S8 decides on the coverage of the Git pins and external tools.
- The three-day period stays. Automatic deletion requires the clear assignment as in 7.12.

**Decided on 19 December 2026**

- **Design:** [0001](decisions/0001-design.md) with fonts, colors, glass and sizes, [0002](decisions/0002-views.md) with all views. Replaces the warm red for the main action and running work.
- **Themes:** five included ones and an editor are part of 1.0.
- **Additions to the way it is used:** subthreads in the sidebar, project page, approval at the composer, review by other models, setup of worktrees. See [0002](decisions/0002-views.md). An “Always allow” stays ruled out (6.4).

**Decided on 20 December 2026**

- **Sidebar:** The projects are folders in the list, since 21 December 2026 without the rail on the far left from [0005](decisions/0005-project-rail.md). At the top the mark with Back and Forward, below it search, choice of projects and new thread, at the bottom settings, pull requests, issues and usage. Inbox and environments are there as soon as there is something, otherwise in the command palette. See [porting.md](porting.md).
- **Where you are:** The list follows what is opened. If you go to a project with the keyboard or to a thread from somewhere else, it scrolls there, and what hides the row expands. At the start, what the user collapsed stays collapsed.
- **Keyboard:** The list of threads and the pages of the settings are each a single stop for Tab; inside them the arrow keys move on, and the menu key or Shift+F10 opens the menu of what you are on. Out of the text of a file, Esc and then Tab lead. That way the path through the window costs the same number of key presses, however many projects and threads there are. Where the keyboard is can always be seen: a row of a list gets the ring inside at its edge, also the selected one.
- **Readability:** Text keeps 4.5:1, also secondary text in fields and menus and the palest text of the kit. If the system asks for more contrast, secondary text, lines and the palest text get stronger, and the colors of the theme stay. If the system brings a contrast theme with its own colors (Windows), Crucible draws with those.
- **Easy to hit:** What can be pressed measures at least 24 × 24 points. What stands in a line of code is excepted.
- **Small window:** Dialogs, popups and menus stay below the title bar even in the smallest window (780 × 480), because the buttons of the window lie above everything on Windows and Linux. What does not fit scrolls in its box, and the buttons of a dialog stay in place.
- **Settling:** A settled thread disappears from the list, the next one opens, and a notice takes it back.
- **Pinning:** A thread is pinned by dragging it above all others, even if only one project is visible.
- **Depth:** What can be pressed stands out from the surface. The interface is no longer completely flat. That applies equally on Windows, Linux and macOS.
- **Usage:** one page with total, history, kinds of tokens and a breakdown by agent, model, effort, project and thread. Every request records the model and the effort it was made with. The page invents neither prices nor limits. See [0006](decisions/0006-usage.md).
- **Settings:** ordered by kind, with pages of their own for providers, source control and environments. See [0007](decisions/0007-settings.md). The language can be chosen there.
- **Text size of the system:** The window draws in the size that is set times the text size of the system, but at most so large that it still holds what the smallest window holds.
- **Smallest window:** 780 × 480 points at the usual font size, and it grows with it. Every view fits into it; a test checks that for every scene and every font size.

**Decided on 22 December 2026**

- **Backend:** completely in Rust, with a second version in Blood beside it for use in our own daily work. See [0013](decisions/0013-blood.md).

**Later**

1. Browser streamed or embedded (S4).
2. Take over data from the previous app? Suggestion: import only projects and machines, old threads stay readable there.
3. Default template for teams, after the measurement in phase 5.
