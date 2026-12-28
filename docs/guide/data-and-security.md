# Data and security

## What stays on your computer

Conversations, settings and file states are in the [data folder](background.md#where-the-data-is). Crucible has no server of its own, no account and no telemetry.

## What leaves your computer

| Where to | What | When |
|---|---|---|
| your agent's provider | your conversation and what the agent reads | while it works, through its own program |
| GitHub, GitLab, Azure DevOps | requests and your actions | when you work with pull requests and issues |
| GitHub | a request for your contributions of the last year | when you open usage, `gh` is signed in and the year is not hidden |
| GitHub | a check for a new version | shortly after the start and every four hours |
| GitHub | a request for a public price list, with nothing about you | when the price of a model is missing |
| makers of the agents | a check for new versions of their programs | when that check is turned on |
| Hugging Face and npm | the download for voice input | the first time, after you press the microphone |
| Google | the download of Chrome for Testing | only if there is no browser and you download it |
| Open VSX | your search for themes | only when you search |

On top of that comes what you set up yourself, such as MCP servers or other computers.

## What agents may do

- An agent only works in a new folder after you trust it. You can take that back in the project's settings.
- [Permissions](chat.md#permissions) apply per thread. With **Full access**, an agent can do everything your user can do. Crucible cannot hold it back then.
- Commands that a repository brings for new worktrees only run after you approve them. If they change, Crucible asks again.
- The browser, changing issues and pull requests, VMs and local models are off for agents until you turn them on. Even then you are asked before an agent shuts down a VM, restarts it or sets it back to a snapshot.

## Secrets

Do not write passwords and keys in the chat. `/secret` hands them over outside the history. They are kept in private files that this agent's commands can read for 24 hours.

## Connections

- Only your user can reach the daemon, through a pipe or a socket. It opens no port.
- The daemon only hands out files of a thread's own folder. Your window reads a file outside of it by itself, once you click a link to it.
- Crucible reaches other computers only over SSH, also their screens. It never accepts an unknown key without your confirmation.
- While the screen of a machine is open over RDP and you use it, what runs there can read your clipboard. You can [turn that off](other-computers.md#screens).

## Updates

The list of versions is signed. Crucible checks the signature, size and hash, refuses older versions and only installs when you press the button.

Found a security problem? Here is how to [report it](../../SECURITY.md).
