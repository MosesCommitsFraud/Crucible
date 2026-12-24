# 0009: OpenCode Desktop and DevBench as models

> During the [port](../porting.md), the look of T3 Code and DevBench applies.

As of 20 December 2026. The basis is the feedback after the first longer trial: Many functions are too thin, and buttons, switches and settings do not please.

## Who is the model for what

| Area | Model |
|---|---|
| Chat, forking, going back, functions of the composer | OpenCode Desktop |
| Sidebar, model picker, look of the composer, thread details, card of the changes | DevBench |
| Breakdown of the context | OpenCode Desktop, as exact as possible |
| Skills, plugins, MCP, browser, the "About Crucible" page | OpenCode Desktop |
| Accounts of the providers, usage, source control, pull requests, environments | DevBench |
| Buttons, switches, settings | Raycast, DevBench, T3 Code |
| Working with Git and GitHub: review, Actions, issues, inbox, history, releases; calm, dark look | Lycoris |
| Limits of the subscriptions always in view, several accounts, feedback from GitHub to the agent | Orca |

The narrow project rail at the edge stays as it is. The list of threads next to it follows DevBench.

## List of threads

At the top are the search, a button for another project and one for a new thread. A project is a heading that expands and collapses its threads. Collapsed, it names their number. A thread has two lines: title with state or age, below it its own branch or the computer and the icon of the provider. The second line can be turned off in the settings. If the pointer rests on a thread, a card next to it shows everything that has no room in the row.

## Thread details

They stand next to the chat in a box of their own with rounded corners, as tall as their content. At the top is where the work happens: folder, editor and project actions. Below follow branch, pull request, the next step towards the server and the changes. Only then come agent, tasks, subagents and files. In a narrow window, the same list is a menu.

## Buttons

Buttons are no longer flat. They have the same depth as the tiles of the project rail: a little lighter at the top than at the bottom, an edge that catches light at the top, and a short shadow. The main button keeps its color, is a little lighter at the top and has an edge that is light at the top and dark at the bottom. For buttons, this replaces "no color gradients, no light edges" from [0004](0004-depth-and-color.md). The chosen tab stands out in the same raised way. Switches get the same depth: the track a sheen, the knob an edge and a gradient. Input fields stay without a shadow. In a Windows contrast theme, gradient and shadow go away, the edge stays.

## Rules for this

- Everything in the chat applies to Claude Code, Codex and OpenCode. What a provider cannot do is visibly missing there and is not imitated.
- OpenCode is under the MIT license. Code taken over or rebuilt goes into `tools/licenses.toml` with its revision and license text.
- Lycoris is under the GPL-3.0, Crucible under MIT. Only workflows and design come from there, no code. What is missing is in issues #404 to #409.
- Orca is under the MIT license. What is taken from it is in issues #414 to #417.
- Texts in Crucible do not compare with other programs.

## Going back and forking

At every message it is possible to go back or to continue in a new thread.

- **Going back** hides the message and everything after it and puts its text into the composer. Until the next message, this can be undone. Only with that message is the rest gone. What it used stays counted in the usage.
- **Forking** creates a thread with the same history up to that point. Copied turns do not count towards the usage. It works in the same folder or, if wanted, in a worktree of its own with the files from back then.
- **Files** never go back by themselves. In a worktree of its own, the button for that is right next to it. Otherwise the agent learns with the next message that the files may already contain later work.

Every turn remembers its place at the provider. The next session branches off there, the old one stays unchanged at the provider.

| Provider | Way |
|---|---|
| Claude Code | `--resume`, `--resume-session-at` with the last message of the agent and `--fork-session` |
| Codex | `thread/fork` with `lastTurnId` |
| OpenCode from version 2 | `fork` with the message that follows the place |
| OpenCode 1 over ACP | only knows forking whole sessions. The buttons are missing there. |

Turns from the time before have no such place. It is not possible to go back beyond them.

## Context

A ring in the header of the chat shows how full the context is. It opens the "Context" tab next to the chat: total, map, history over the turns and two lists whose entries lead to the place in the chat.

| Figure | From where |
|---|---|
| Total and size | counted by the provider |
| System prompt, tools, MCP, agents, rule files, skills | Claude Code names them on `get_context_usage`, once per session. No message goes to the model for this. |
| Files, commands, messages, thoughts, images, subagents | estimated from the length of the entries and fitted into the rest of the total |
| Unattributed | what is then still left. Codex and OpenCode over ACP do not name their base equipment, there it stands here. |

After a compaction, only what came later counts. What a subagent reads does not count, because it lies in its own context.

## Limits of the subscriptions

At the bottom of the sidebar, each subscription has the time window that is closest to its limit, and pressing it shows all windows above with level and reset. Only what the providers' programs say themselves counts:

| Provider | Way |
|---|---|
| Claude Code | `rate_limit_event` in a running session |
| Codex | `account/rateLimits/read` at the `app-server`, at the start and in every session |

Crucible reads no credentials of the providers and does not query the providers' interfaces itself. Anthropic only allows other people's programs to start the unmodified Claude Code, with the sign-in the person has done there themselves.
