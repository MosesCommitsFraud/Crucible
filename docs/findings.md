# Findings from phase 0

As of 19 December 2026. Tested on a Mac with an Apple processor, and all tests also run in CI on Linux, Windows and macOS. "Open" means there is no proof yet. The questions are in [section 11 of the plan](plan.md#11-phases).

## Overview

| Check | Result | Open |
|---|---|---|
| S1 Blood | released on 22 December 2026 as 0.0.19, postponed at first, on `main` as a second backend since 23 December 2026 ([0013](decisions/0013-blood.md)) | separate experiment, see [issue 11](https://github.com/MosesCommitsFraud/Crucible/issues/11) |
| S2 Rune | carries the interface, times below the targets ([measurements](measurements.md)) | screen readers, high DPI on Windows, memory with ten threads |
| S3 OpenCode | connected over ACP | a turn with a real model, MCP, children |
| S4 Browser | streamed over CDP: fast and sharp enough ([measurements](measurements.md)) | upload to the graphics card in the real window, server |
| S5 Adoption | rewritten instead of taken over | reference build of the old crates |
| S6 Claude | connected over `stream-json` | a turn with a real model, advisor |
| S7 Recovery | implemented and tested | power failure |
| S8 Updates | rules and check command are in place | Renovate trial run, updates of the app |
| S9 Machines | not started yet | before phases 8 and 9 |

## S2 Rune

**Continue with Rune.** Window, sidebar, conversation, composer and dialogs run in headless tests with real clicks and keys, without touching the mouse or the screen.

- Long conversations are in Rune's virtual list. Even with 1,200 entries or 20,000 changed lines, the median frame is below 4 ms, measured without a GPU. On 20 December 2026 this was measured again on Windows, along with start and idle in the real window.
- Rune gives no keyboard ring to the rows of a list that you go through with the arrow keys. Crucible draws it there itself. A test goes through the whole window with Tab and requires at every stop that you can see where the keyboard is.
- On macOS a single part of the window can be transparent. On the other systems Crucible draws the sidebar opaque.
- Notifications need an app bundle on macOS.
- Rune has no stable release yet. Crucible therefore depends on a fixed commit, and only `apps/desktop`, `apps/setup` and `ui/` may use Rune. `cargo xtask deps verify` checks that.

**Fallback:** Daemon, protocol and CLI do not know Rune. Another interface replaces only `apps/desktop`, `apps/setup` and `ui/`.

## S3 OpenCode

Version 1, tested with OpenCode 1.19.6 over `opencode acp`:

- With its default settings OpenCode hardly ever asks. Crucible passes the permissions through the environment at the start. If OpenCode does not confirm them, the session does not begin.
- Every session is its own process. Two sessions in the same folder therefore have separate permissions.
- The protocol cannot put a message into a running turn. Crucible queues it.
- OpenCode has no "Auto", so it is not offered there.

From version 2 over the HTTP server of `opencode serve`, tested with OpenCode 2.6.6, but without a message to a model:

- Here too every session has its own process. The server listens only on this computer and requires a password that is gone when the process ends.
- The permissions belong to the session and come after those of the user and the project. Reading, changing, commands, other folders and turned-off servers and skills respond as intended at every level.
- Commands of the agent would see the server's password in their environment and could use it to give themselves permissions. Crucible therefore sets the environment of the session anew.
- MCP servers are added over the connection so that their secrets are not in the environment.
- The list of models is still empty right after the start.

**Open:** A turn with a real model runs only by hand, because it costs usage: `cargo test -p crucible-opencode -- --ignored answers`.

## S4 Browser

**Streamed, as in the plan.** The daemon starts Chromium without a window and gets the images through `Page.startScreencast`. An embedded engine is not necessary. Measured with `crates/browser` against the installed Edge 159 on Windows: `cargo test -p crucible-browser --release -- --ignored --nocapture`.

- A press is in the image after 8 ms at the median, after 15 ms at double pixel density. Even the slowest twentieth is below 25 ms. On top of that comes the one frame until the window shows it.
- A JPEG with 1600 × 1200 pixels becomes pixels in 3 ms. Rune swaps an image in place (`Pixels`), so a running image needs no new tree.
- **Sharp only with the start switch:** The pixel density from `Emulation.setDeviceMetricsOverride` does not reach the screencast. Chromium must start with `--force-device-scale-factor` at the density of the screen, and `startScreencast` needs `maxWidth` and `maxHeight` in pixels. If the density changes, for example on another screen, Chromium restarts.
- Chromium names the port in the file `DevToolsActivePort` in the profile. That is more reliable than its output.

**Open:** How long uploading such an image to the graphics card takes in the real window, and the delay over SSH from the server. Both before phase 11.

## S5 Adoption

The daemon is newly written, with the experience from DevBench as a model. The reference build of the old crates from [adoption.md](adoption.md) was not run and is no longer needed for the foundation. It stays mandatory before individual building blocks for servers or VMs are taken over.

## S6 Claude Code and Codex

Tested with Claude Code 2.1.330 and Codex 0.171.0.

- Claude Code runs as `claude -p` with `stream-json` in both directions. Approvals come as a request over the same stream.
- Codex runs as `codex app-server`. All five permission levels open a thread. Codex names models and effort levels without a request to a model.
- Both CLIs keep their sign-in themselves. Crucible reads no credentials.

**Open:** A turn with a real model, by hand with `cargo test -p crucible-claude -- --ignored` and `cargo test -p crucible-codex -- --ignored answers`. Advisor and usage data follow before phase 5.

**Fallback:** An adapter that fails affects only its provider. The others keep working.

## S7 Recovery

- Every command has an ID. The same ID returns the first receipt, different content is rejected.
- Events, receipt and pending effects are in one transaction.
- If an effect was unconfirmed after a crash, it is reported once and never repeated.
- Running turns count as interrupted after a restart. Nothing starts by itself.
- Before resetting files Crucible saves the current state, including your own changes. This only works in a separate worktree in which no agent is working.

Tested with a lost connection, a killed daemon, a damaged database and 200 generated event sequences.

## S8 Updates and dependencies

- Versions are only in the root manifest, Git dependencies at full commits, Actions at commits.
- `cargo xtask deps verify` checks that in every PR. `cargo-deny` checks licenses, sources and RustSec.
- Crucible does not update the providers' CLIs. It shows their version.

**Open:** The Renovate trial run needs the GitHub app to be installed ([issue 3](https://github.com/MosesCommitsFraud/Crucible/issues/3)). Updates of the app itself come with the packages ([issue 14](https://github.com/MosesCommitsFraud/Crucible/issues/14)).

**Fallback:** `cargo update -p <package>` by hand, checked by the same CI.

## Forks of OpenCode and T3 Code

We read the descriptions of the projects, and for OpenCode (Rune) also the code. Nothing of it was taken over.

| Project | Basis | Idea for Crucible |
|---|---|---|
| [Overtune](https://github.com/dankuomu/opencode-overtune) | OpenCode (Rune) | fits best. Threads of all projects with their own status including subagents, groups independent of the folder, preview next to the chat |
| [OpenCode Vim](https://github.com/leohenon/opencode-vim) | OpenCode | Vim keys in the composer, can be turned off |
| [shuvcode](https://github.com/shuv1337/shuvcode) | OpenCode | follows OpenCode closely, found nothing of its own |
| [M3 Code](https://github.com/MiaAI-Lab/m3code) | T3 Code | finds local model servers itself and never silently falls back to the cloud. Useful for phase 10 |
| [N3 Code](https://github.com/jasonkneen/n3code) | T3 Code | native macOS shell instead of Electron |
| [T3 Kanban](https://github.com/what1f/t3kanban) | T3 Code | threads as tasks with a goal and a check step. Useful for phase 5 |

## When the open questions are checked

| Question | When | Otherwise |
|---|---|---|
| Real turn with all three providers | before M1, by hand | offer only tested providers |
| Screen readers, high DPI, GPU | in M1 in daily use, phase 12 at the latest | note the limits |
| Power failure | with the updates in 1C | recovery from the backup |
| Advisor, usage data | before phase 5 | start without the advisor |
| Browser: upload in the real window, path from the server | before phase 11 | lower frame rate, separate window |
| Server, guest daemon, GPU | before phases 8 and 9 on the target hardware | local operation only |
