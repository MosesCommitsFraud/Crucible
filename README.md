<p align="center">
  <img src="design/final/icons/crucible-256.png" width="88" height="88" alt="Crucible logo">
</p>

<h1 align="center">Crucible</h1>

<p align="center">One desktop app for all your coding agents.</p>

<p align="center">
  <a href="https://github.com/MosesCommitsFraud/Crucible/releases/latest"><strong>Download</strong></a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="docs/guide/faq.md">FAQ</a> ·
  <a href="https://github.com/MosesCommitsFraud/Crucible/issues">Issues</a>
</p>

<p align="center">
  <img src="docs/images/crucible.webp" width="100%" alt="Crucible with several threads: an agent is working on a dark mode, with its tasks and subagents listed above the composer">
</p>

Crucible runs the agents installed on your computer and shows them in one window. Several can work at the same time, each in its own worktree if you like. You see who is done and who needs you.

It works with Claude Code, Codex, OpenCode, fx, Grok Build, Kiro, Antigravity, Muse Code and Pi on Windows, macOS and Linux.

> [!NOTE]
> Crucible is young and changes quickly. The [issues](https://github.com/MosesCommitsFraud/Crucible/issues) show what comes next.

## What you get

- **Your own subscriptions.** Crucible does not sell tokens. It uses the agents you are already signed in to, with several accounts if you have them.
- **Agents keep working.** They run in a daemon. You can close the window and check back later.
- **The whole path in one place.** Issue, agent, diff, commit, pull request, checks and merge, without switching apps.
- **Nothing gets lost.** In a Git project, Crucible saves the state of your files before a turn, and you can go back to it.
- **Fast.** The window is native and written in Rust, without a browser engine. The [measurements](docs/measurements.md) show how fast it is.
- **Open.** The source code is under the [MIT License](LICENSE).

### Review changes

Look at what a turn or the whole branch changed, and write comments right on the lines. The agent gets them with your next message. [More about changes](docs/guide/changes.md)

![Changes of a branch, old and new side by side](docs/images/changes.webp)

### Pull requests and issues

All projects share one list. At the top is what needs you: a failed check, an open review, or a pull request that is ready to merge. [More about pull requests](docs/guide/pull-requests.md)

![A pull request with its description, checks, timeline and merge button](docs/images/pull-request.webp)

Several can wait in a merge queue, and a live map shows who works on what in a project.

### Work on any computer

Hand a thread over to a server, a virtual machine or a Windows VM made just for it, and bring it back later. It goes on there while your computer is off. You see the desktops of your machines right in the window. [More about other computers](docs/guide/other-computers.md)

![The menu of a thread, with the computers and virtual machines it can continue on](docs/images/continue-on.webp)

### Limits and cost

See how much of your limits is left, when they reset, and what the work would have cost at API prices. [More about usage](docs/guide/usage.md)

![Limits, cost and history of the last 30 days](docs/images/usage.webp)

### Your look

One light and one dark theme, plus twelve made of glass over a dithered picture. You can add your own too. [More about appearance](docs/guide/appearance.md)

![The same window in four themes: Alpenglow, Aurora, Ember and Cloudbreaker](docs/images/themes.webp)

There is also a [terminal, a file editor and a browser](docs/guide/tools.md) beside the chat, and [voice input](docs/guide/chat.md#voice-input) that stays on your computer.

## Install

| System | File from the [latest release](https://github.com/MosesCommitsFraud/Crucible/releases/latest) |
|---|---|
| Windows (x64) | `…-setup.exe`, or the `.zip` archive without an installer |
| macOS (Apple Silicon) | `….app.zip` |
| Linux (x64) | `….AppImage`, `.deb`, or the `.tar.gz` archive |

Windows and macOS show a warning on the first start because the packages are not signed with a certificate from Microsoft or Apple. [What to do then](docs/guide/install.md#warning-on-the-first-start)

You need at least one agent that is installed and signed in. For example, this installs Claude Code:

```sh
# macOS and Linux
curl -fsSL https://claude.ai/install.sh | bash
```

```powershell
# Windows
irm https://claude.ai/install.ps1 | iex
```

Then run `claude` once in a terminal and sign in. [Set up agents](docs/guide/agents.md) covers all the others.

## Documentation

- [Install and first start](docs/guide/install.md)
- [Projects and threads](docs/guide/threads.md)
- [Chat, permissions and subagents](docs/guide/chat.md)
- [Other computers and virtual machines](docs/guide/other-computers.md)
- [Data and security](docs/guide/data-and-security.md)
- [Keyboard shortcuts](docs/guide/shortcuts.md)
- [FAQ](docs/guide/faq.md)

[All pages](docs/README.md)

## Contributing

Bugs and ideas belong in the [issues](https://github.com/MosesCommitsFraud/Crucible/issues). [Development](docs/development.md) explains how to build Crucible and what has to pass before a pull request. Please report security problems [privately](SECURITY.md).

## License

Crucible is under the [MIT License](LICENSE). The app lists the work it builds on under **Settings → About → Open source licenses**.

The names and logos of the agents belong to their owners. Crucible is not affiliated with any of them.
