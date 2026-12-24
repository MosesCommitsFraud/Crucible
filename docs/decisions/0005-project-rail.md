# 0005: Project rail and depth

> During the [port](../porting.md), the look of T3 Code and DevBench applies.

As of 20 December 2026. Reason: The projects should stand side by side like places you switch between, and the interface should no longer be completely flat. Where this document contradicts [0001](0001-design.md), [0002](0002-views.md) or [0004](0004-depth-and-color.md), this one applies.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## Rail

**Decided:**

- At the far left is a narrow rail with the projects. It is always narrow and cannot be expanded.
- At the top left is the Crucible logo, without a tile around it.
- Below it are the projects with their icon. Choosing a project shows its threads next to it.
- At the bottom left are the settings and everything else that does not need a place of its own.
- This is the same on every system. Windows and Linux are not latecomers behind macOS.

**Derived:**

- The rail is 60 px wide, a tile 40 px with 12 px rounding. It is a little darker than the list next to it.
- The Crucible logo leads to all projects. There the threads stand below the name of their project as before.
- The selected project rises from the rail and carries a stroke at the window edge.
- On the corner of a tile is the most important state of that project's threads: a round amber dot for "waiting for you", a red square for "failed", a dot in the accent color for unread, a running ring for work. It runs clockwise around the tile and draws a tail behind it that fades out softly, also in themes with a picture (asked for by the user, 24 December 2026). A waiting thread of another project is therefore no longer in the list of the selected one.
- Ctrl+Alt+↓ and Ctrl+Alt+↑, on macOS ⌘⌥↓ and ⌘⌥↑, go one project forward or back in the rail. "All projects" is above the first one, and after the last one it starts over. Both shortcuts can be changed. If the rail has more projects than it is high, it scrolls to the project you go to.
- For Tab, the projects of the rail are a single stop, at the selected project. From there, ↓ and ↑ go from project to project down to adding one, Home and End to the ends. Only Enter or Space selects. This way, getting past the rail costs one press of Tab, no matter how many projects there are.
- If a thread is opened from somewhere else, for example through the command palette, a notification or the usage, the list scrolls to it and the rail to its project, each only as far as needed. If its project is collapsed in the list or it lies in a collapsed section, that expands for it. At startup, however, whatever the user has collapsed stays collapsed.
- A right-click on a tile opens the menu of the project. Tiles can be ordered by dragging. Below the projects is the plus for a new one.
- The list next to it is 256 px wide and can be hidden. The rail stays. The button for it is in the title bar of the chat.
- Above the list is the name of the project, next to it search and "New thread". A new thread belongs to the selected project.
- The list is a single stop for Tab too, at the open thread. ↓ and ↑ go from row to row, Home and End to the ends; Enter opens. On the name of a project, ← collapses and → expands. The menu key or Shift+F10 opens the menu of the row. Tab skips the buttons a row shows under the pointer; what they do is in the menu. The filter above the rows stays a stop of its own.
- A thread is pinned by dragging it above all others. If all projects are visible, the target is the heading of its project. If one is selected, it is the "Threads" row above the list. It says "Pin here" while a thread is being dragged.
- Whoever chooses a project gets to the thread they last had open there, otherwise to the page of the project. Whoever opens a thread of another project, for example through the palette, is followed by the rail.
- The filter now only knows the agent. Which project is shown is what the rail says. The choice is kept across a restart.
- On macOS, the window buttons are above the rail, and the Crucible logo moves below them.
- Snoozed, settled and archived threads still rest at the bottom edge of the list, per project.

## Settling

**Decided:** Threads can be settled and then disappear from the list.

**Derived:**

- If the open thread is settled, the next one in the list opens, otherwise the one before it, otherwise a new thread of the project.
- After that, the foot of the list says "Settled" with "Undo". This brings back all that were settled together and opens the one that was open.
- Ctrl+Shift+S, on macOS ⌘⇧S, settles the open thread. The shortcut can be changed.
- The menu of a project offers "Settle what is read" with the number behind it. It takes all threads of the project that are read and idle. Whatever is pinned, unread or failed, and everything that is working or waiting, stays. "Undo" brings them back together. If there is no such thread, the entry is missing.
- When expanded, snoozed, settled and archived threads show the ten newest, the rest on request.
- Automatic settling after days or after a merged pull request remains a step of its own.

## Icons

**Decided:** Without an icon of its own, a project gets a generated one. This replaces the line icon for the kind of project from 0004.

**Derived:**

- The generated icon is a tile with two characters in a color that belongs to the name, on the same color at 17% opacity. In the rail, it fills the whole tile.
- The characters are the start of the name followed by the digit in it, otherwise the start of the last word, otherwise the end of the only word. `website` and `webapp` stay different this way. Words are split at anything that is neither a letter nor a digit, and at a capital letter after a small one.
- "Without a tile" from 0004 still applies to all icons that are not projects.

## Depth

**Decided:** Only the project rail has depth. Raised buttons existed for a short time and were not liked: buttons, switches and the rest are flat, as in Raycast, T3 Code and DevBench.

**Derived:**

- A button with a word and every field are only a little of the text color, without an edge, and do not give way when pressed (since [0017](0017-quiet-controls.md)). The primary action and the send button are only their strong color. A switch is a track and a dot, without gloss.
- Every tile of the rail lies on it as a thing of its own: light on the upper edge and a short shadow. The selected one stands out more.
- Where a row is about a provider, its logo is white on a tile in its color. In tight rows such as the model picker, it stays the bare logo.
- Whatever opens above the window has a soft shadow: menus and dropdown lists a short one (since [0017](0017-quiet-controls.md)), dialogs a long one. The dimensions are in one place in the theme.
- Whatever cannot be pressed right now is paler.
- Buttons that carry only an icon stay without a surface until you point at them.
- Surfaces with text on them stay a single color. Translucent glass over content remains ruled out.
- Selection always has a second form, in the rail the stroke at the edge.

## Comparison with the model

[Monocode](https://github.com/hardbeat920/monocode) was named as the model for the design. Looked through on 20 December 2026 in the source code (`crates/monocode-gpui`, commit `09d0443`) and in the project's two pictures.

The finding: The model is flatter than it looks. Almost every surface is the text color with little opacity. Only two things there have real depth, the send button and the tiles of the providers: a ring outside, two short shadows, a gradient from top to bottom, a light line at the top, a dark one at the bottom.

**Adopted:**

| From the model | Here |
| --- | --- |
| Structure of the send button | at first for all buttons, since 20 December 2026 only for the tiles of the rail |
| Tiles with border and gloss | every tile of the rail, the selected one more strongly |
| Providers on a tile in their color | providers in the settings and in the usage; whoever has no color of their own stands on slate |
| Search field with its own edge and shadow | no longer, fields are flat and without an edge |
| Shadows of menu and dialog at two heights | menus and dropdown lists, above them dialogs |
| Groups of the settings as a card with a title above | groups with a border |
| Settings in groups with a heading, search at the top | order by kind, see [0007](0007-settings.md) |
| Bar at the foot that names the consumption | "Usage" row at the foot of the list, see [0006](0006-usage.md) |

**Not adopted, with the reason:**

- Translucent glass over the content. There it exists only on macOS and Windows and only in dark mode. Crucible should look the same on every system and always carry text on a solid surface.
- The primary action in the text color instead of a color of its own. Here it carries the accent color of the theme, so that it stays the one even in a colorful theme.
- Two-line threads with a height of 60 px as the default. The list stays single-line; two lines are a setting.
- Consumption as a bar against a limit. The agents do not report their limits yet, and the page does not make any up.
- The projects as a menu in the header. Here they are in the rail, as decided.

