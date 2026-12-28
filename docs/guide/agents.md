# Set up agents

Crucible does not come with an agent. It runs the programs on your computer, with their sign-in, settings and limits.

| Agent | Command | Set up in Crucible |
|---|---|---|
| Claude Code | `claude` | yes |
| Codex | `codex` | yes |
| Antigravity | `agy` | yes |
| OpenCode | `opencode` | follow the maker's instructions |
| fx | `fx` | follow the maker's instructions |
| Grok Build | `grok` | follow the maker's instructions |
| Kiro | `kiro-cli` | follow the maker's instructions |
| Muse Code | `muse` | follow the maker's instructions |
| Pi | `pi` | follow the maker's instructions |

![The Providers page with Codex and Claude Code](../images/providers.webp)

## Add an agent

1. Open Settings › Providers.
2. If the program is installed, it is already in the list. Otherwise choose **Add provider**.
3. Sign in. The agent's own program handles the sign-in, and Crucible does not read along.

If Crucible cannot find a program, enter its path on the provider's page under "Runtime".

## Several accounts

Add the same provider again and give it a name, such as "Work". This works for Claude Code, Codex and OpenCode. Each account has its own sign-in and its own limits. You choose which one a thread uses in the same place as the model.

Claude Code deletes conversations after 30 days. For an account you add, Crucible sets 365 days, as `cleanupPeriodDays` in the `settings.json` of that account's folder. If you set a value there yourself, it stays.

## When you reach a limit

Settings › Threads decides what happens then:

- **Resume after usage limits:** The thread continues as soon as the limit resets. This also counts if the limit only stopped subagents in the background: they continue from where they stopped.
- **Snooze until limits reset:** The thread leaves the list until then.
- **Fallback model:** New threads use another model when the usual provider has no quota left.

[Usage](usage.md) shows how much is left.
