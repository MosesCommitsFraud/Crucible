# 0003: Terminal

As of 19 December 2026. Belongs to [Plan 7.6](../plan.md).

**Decision:** `alacritty_terminal` turns a program's output into the screen. Until now the plan called for `libghostty-vt` here.

## Why

| | alacritty_terminal 0.26 | libghostty-vt 0.2 |
|---|---|---|
| Building | Rust only | needs Zig on every development machine and in CI |
| License | Apache-2.0 | MIT or Apache-2.0 |
| In use | for years in Alacritty and Zed | interface still young |
| Scrollback, wrapping, selection, search | included | in part |

Only `crates/term` knows the library. A later switch therefore stays limited to one crate.

## Structure

- The daemon keeps the screen of every terminal and answers the programs' queries, even without a window.
- When the daemon ends, whatever runs in the terminals ends too. Their text is kept under `terminals/` in the data folder. The next daemon shows it again, and as soon as someone looks, a new shell continues below it.
- A window keeps its own screen with the same library. On opening, the daemon sends output that rebuilds the scrollback, screen, cursor and modes. After that, only the program's output follows.
- Drawing uses Rune's character grid `grid`.

## Limits

- Programs cannot reach the clipboard (OSC 52). Copying works through the selection.
- Links from OSC 8 and the selection are missing in the rebuilt screen.
- Synchronized updates (mode 2026) take effect immediately. If programs flicker because of that, a timer will be added.
- Kitty's extended keyboard protocol is off.
