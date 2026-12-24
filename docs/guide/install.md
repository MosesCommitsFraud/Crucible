# Install and first start

## Download

The packages are attached to the [latest release](https://github.com/MosesCommitsFraud/Crucible/releases/latest).

| System | File |
|---|---|
| Windows (x64) | `…-setup.exe`, or the `.zip` archive without an installer |
| macOS (Apple Silicon) | `….app.zip` |
| Linux (x64) | `….AppImage`, `.deb`, or the `.tar.gz` archive |

For other systems you can [build Crucible yourself](../development.md#build).

## Warning on the first start

The packages are not signed with a certificate from Microsoft or Apple, so both systems warn you:

- **Windows:** Choose "More info", then "Run anyway".
- **macOS:** Allow the app under System Settings › Privacy & Security.

To check that a file is unchanged, compare it with `SHA256SUMS` from the same release:

```powershell
Get-FileHash .\crucible-desktop-windows-x86_64-setup.exe
```

```sh
sha256sum crucible-desktop-linux-x86_64.AppImage
```

## First start

![The welcome page with the agents it found and the search for projects](../images/welcome.webp)

1. Crucible shows which [agents](agents.md) it found. If one is missing, you can set it up here.
2. **Find my projects** reads the history of Claude Code and Codex, if you want, and suggests the folders you worked in.
3. **Start** opens the window. Add more projects with the plus in the project bar.

You can return to this page under Settings › About.

Before an agent works in a folder for the first time, Crucible asks whether you trust it. The agent reads and changes files there and uses the settings stored in that folder.

## Updates

Crucible looks for a new version shortly after it starts and then every four hours. It never installs anything by itself.

| Package | What happens on an update |
|---|---|
| Windows setup, AppImage | Crucible replaces itself when you press the button. It asks before it restarts. |
| all others | Crucible tells you and opens the page of the new version. |

Agents and terminals keep running. New versions of the agents are listed under Settings › Providers.
