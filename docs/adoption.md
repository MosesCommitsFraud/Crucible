# Crucible: What is taken over from existing code

Working list for the planned adoption of code. As of 19 December 2026.
The manifests and selected implementations have been checked. Build, integration and acceptance tests are still outstanding for S5. The sizes estimate the effort of adapting the code.

Line counts are Rust lines including comments and tests.

## Most important find: the earlier Rust daemon

The Git history of DevBench contains, at commit `9752a5b2` (1 December 2026), a Rust daemon of its own, about 26,000 lines. It matches the architecture in the plan in large parts.

For the reference build, unpack the complete state into a new, empty directory outside of Crucible. The crates inherit versions and dependencies from the root manifest. The manifest also refers to `apps/desktop` and `src-tauri`. An export of only the crates is not a workspace that can be built on its own.

The following examples assume a complete working copy of [DevBench](https://github.com/MosesCommitsFraud/DevBench). This step is optional for working on the plan. The archive contains the historical DevBench workspace. Whether the old crates are compatible with macOS is still open.

### macOS and Linux

Run this in the Crucible folder. If DevBench is somewhere else, adjust the first line accordingly. The export needs Git and tar. The last line checks with Cargo whether the three old packages compile on the current system.

```sh
(
  set -eu
  repo="../DevBench"
  commit=9752a5b27a19e691e3c0ca010a6af31428bca0ec
  target="$(mktemp -d)"
  echo "Reference state in $target"
  git -C "$repo" archive --format=tar --output="$target/source.tar" "$commit"
  tar -xf "$target/source.tar" -C "$target"
  cd "$target"
  cargo check --locked -p devbench-proto -p devbench-client -p devbenchd
)
```

### Windows

Start this in PowerShell from the Crucible folder. The first line also assumes a DevBench folder next to it.

```powershell
$env:DEVBENCH_REPO = (Resolve-Path -LiteralPath '../DevBench' -ErrorAction Stop).Path
$target = Join-Path ([IO.Path]::GetTempPath()) ("crucible-s5-" + [guid]::NewGuid())
New-Item -ItemType Directory -Path $target -ErrorAction Stop | Out-Null
$archive = Join-Path $target 'source.tar'
git -C "$env:DEVBENCH_REPO" archive --format=tar --output=$archive 9752a5b27a19e691e3c0ca010a6af31428bca0ec
if ($LASTEXITCODE -ne 0) { throw 'Git export failed' }
tar -xf $archive -C $target
if ($LASTEXITCODE -ne 0) { throw 'Unpacking failed' }
Push-Location $target
try {
    cargo check --locked -p devbench-proto -p devbench-client -p devbenchd
    if ($LASTEXITCODE -ne 0) { throw 'Reference build failed' }
} finally {
    Pop-Location
}
```

### Selection of the crates

Keep `Cargo.lock`, `LICENSE-MIT` and `LICENSE-APACHE` of the reference state for comparison. Crucible uses its own workspace and its lock file.

| Crate | Lines | Content | For Crucible |
|---|---|---|---|
| `devbenchd` | 12,721 | running terminals, sessions, SQLite, Alacritty terminal state | Check process management and behavior without a window. Do not build in a second terminal engine permanently |
| `devbench-core` | 4,190 | SSH, forwarding, guests, status, Wake-on-LAN, VNC client | VNC for `screen`, compare the rest with `runebench-machines` |
| `devbench-providers` | 4,097 | detecting and updating CLIs, usage | `updates`, `usage` |
| `devbench-proto` | 2,496 | WebSocket, JSON and binary frames, `welcome` requires exactly the same protocol version | Check types and tests. Build length framing and version negotiation for N and N−1 anew |
| `devbench-git` | 1,331 | Git | `git` |
| `devbench-client` | 993 | connection | Adapt reconnecting and subscriptions to the new protocol, no blind repetition of write commands |
| `devbench-mcp` | 616 | MCP | `mcp-bridge` |

The daemon controlled agents through terminals. Crucible needs structured events, so the thread model is new. The old plan in the same commit (`docs/plan-agent-workspace.md`) contains further considerations.

## From [RuneBench](https://github.com/MosesCommitsFraud/RuneBench)

Checked comparison state `54df9930e6e0875d56f821ea9b60392a66e9e2c5`.

| Crate | Lines | Depends on | Effort |
|---|---|---|---|
| `agent-codex` | 6,211 | `rune-core::machine` | medium to large. Detach the state machines from Rune, check process boundaries by account and permissions. `turn.rs` already handles a missing abort confirmation separately |
| `agent-claude` | 5,255 | `serde_json`, `opencode-kit` only for tests | taken over as `crates/claude`, switched to our own events. The running session reports models, `probe.rs` is dropped |
| `runebench-machines` | 2,907 | nothing from the app | small: SSH, status, Wake-on-LAN, VMs |
| `runebench-forge` | 2,577 | `gh` as a process, network crates | medium to large. Check data model and tests, a direct GitHub API needs a new transport. Leave out Linear and Jira |
| `runebench-local-models` | 1,723 | nothing from the app | small: llama-server, Ollama, GPU |
| `terminal` | 8,649 | Rune, `opencode-kit`, WebSocket, `build.rs` and `build_support.rs` for Ghostty and Zig | large. Separate VT core, PTY transport and presentation. Centralize versions and hashes. Check a cold start without a cache and with a local archive |
| `browser-pane` | 25,635 | Rune, `opencode-i18n`, separate CEF engine | large: only if we decide for embedded |
| `opencode-code-view` | 9,721 | four OpenCode crates | medium to large: virtualized diffs |
| `update-delta` | 1,840 | to be checked | small: smaller update downloads |
| `win-install` | 996 | to be checked | small: installation per user |

**Do not take over:** `session-view`, `opencode-kit`, `opencode-ui`, `opencode-runtime`, `opencode-storage`, `apps/desktop`, `apps/server`. They are built around the OpenCode model. They are still useful for looking up Rune solutions.

**Design:** Look at the values for color, type and spacing and define them anew in `ui/theme`. Do not take along any OpenCode brands or themes.

## From the current DevBench (TypeScript)

Comparison state `598c9edb10fd075967083be3022cdda55b6b7553`. As a model for behavior, not as code. Also consult the T3 Code sources on recovery, updates and provider limits linked in section 9 of the [plan](plan.md).

| Topic | Place |
|---|---|
| Decisions and pitfalls | `docs/internals/01_architecture.md`, `03_providers.md`, `07_server-updates.md` |
| Claude, Codex and OpenCode in detail | `apps/server/src/orchestration-v2/Adapters`, `apps/server/src/provider`, `packages/provider-opencode` |
| Watching and reviewing PRs | `apps/server/src/pullRequest` |
| Tools for agents | `apps/server/src/mcp/toolkits` |
| Machines, VMs, VNC | `apps/server/src/machine`, `docs/user/machines.md` |
| Usage and limits | `apps/server/src/usage`, `docs/user/usage.md` |
| Browser for agents | `apps/server/src/preview` |
| Layout | `apps/web/src/components` |

## From kladde-gpui

`crates/chat/src/usage` (2,489 lines) as a Rust reference. First check `devbench-providers/src/usage` including the price logic, `limits` and `tests/usage.rs`. Compare both against the same anonymized data. Keep maintaining only one Rust scanner. A later experiment with Blood ([0013](decisions/0013-blood.md)) uses the same expected results.

## License

- RuneBench is under MIT with `Copyright (c) 2026 Anomaly`. For code that is taken over, this notice must stay in `LICENSE` or `tools/licenses.toml`.
- The historical DevBench workspace names `MIT OR Apache-2.0`. Before taking anything over, check source, chosen license, notices and bundled third-party parts for each file. For RuneBench also consider the entries from `THIRD_PARTY_NOTICES.md` that are really needed, native libraries and assets.
- Ship public license notices without local paths. Private paths and credentials stay local.

## Later updates

| Building block | Origin, commit and paths | Local changes | Comparison test and last checked state |
|---|---|---|---|
| Nothing taken over yet | - | - | - |

Add one row per building block when it is built in. Get a stable library that can be used on its own through Cargo where possible. For copied parts, separate the adaptation to Crucible from the original algorithm. For an upstream update, compare the affected paths from the last commit taken over to the candidate, port relevant fixes one by one and run the comparison tests. Only then update the row. Section 9 of the plan applies to external version information.

## Order

1. `proto`, `client` and daemon skeleton (phase 1A)
2. `agent-claude` (phases 1B and 2), `agent-codex` and live usage (phase 3)
3. Terminal core, diff view (phase 4)
4. `forge` (phase 6), usage (phase 7)
5. `machines` (phase 8), VNC (phase 9), `models` (phase 10)
