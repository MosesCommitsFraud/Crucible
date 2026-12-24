# 0004: Depth and color

> During the [port](../porting.md), the look of T3 Code and DevBench applies.

As of 19 December 2026. Reason: the feedback after the first try: too pale, too sparse, too monotonous. Where this document contradicts [0001](0001-design.md) or [0002](0002-views.md), this one applies.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## Window

**Decided:** A title bar of our own that matches the rest. Nothing in the style of Liquid Glass: no round glass buttons, no color gradients, no light edges, no shadows on the composer, no fading while scrolling. No features for sharing or for teams.

**Derived:**

- Sidebar, chat and work area are flush columns over the full height. The card with a margin to the edge is dropped.
- Lines are the exception. Where color or spacing already separates, there is none, so not next to the sidebar and not below titles, tabs and search fields. What remains is the line between chat and work area and the one between rows of a group in the settings.
- All columns start with the same row of 48 px. In the sidebar, it holds the window buttons, the collapse button and "New thread".
- The frame is 80% opaque instead of 88%. Text keeps a contrast of 4.5 even in front of the worst background.

**Decided** (21 December 2026, #413): At the bottom is a row with key hints.

**Derived:**

- It lies on the frame below the card, 30 px high and without a line. The sidebar still reaches all the way down.
- Right-aligned, it names the shortcuts for whatever is in front, each as keycaps with a short word: in a thread Changes, Terminal and Search, with an open approval Allow, Deny and Search, in the settings only Search, otherwise New thread and Search.
- If there is not enough room, the hints on the left are dropped, and Search stays. A shortcut the user has removed is not named.
- It is silent for screen readers. The shortcuts are in the settings and in the command palette.

## Color

**Decided:** The single-color look is no longer the default.

**Derived:**

- New default theme "Crucible" with blue as the accent, a neutral background and a slightly cooler frame. "Monochrome" can still be chosen.
- The accent color stands for work, new things, selection and progress. Amber means: waiting for you. Red means: failed.
- Every state still has its own shape, color is never the only sign.
- Surfaces come in levels: background, group, message, composer. Each is a single color and surrounded by a line at most. The composer is the lightest, menus are as light as the composer.
- Controls stand out from their surface through their fill, not through an outline. A test keeps every fill visible, in every theme and on every card a custom theme can have.
- Changed lines are tinted more strongly.

## Font

**Decided:** Inter for the interface, OpenMono for code. This replaces IBM Plex Sans.

## Icons

**Decided:** Projects show their own icon. All icons are flat, without a tile and without a color gradient. Agents appear with the real logo of their provider. This replaces "no provider logos" from 0002.

**Derived:**

- Without an icon, a project gets a line icon for its kind (web, package, app, folder) in a color that belongs to its name.
- The settings have the same line icons as the rest, in the navigation each in its own color.
- Running work is shown everywhere by a turning ring. With "Reduce motion" it stands still. The field of nine sparks that was here first was no longer wanted by the user on 24 December 2026.

## Views

**Decided:** Sidebar, info, model picker, changes and settings are redesigned. Nothing should look sparse anymore.

**Derived:**

- **Sidebar:** 284 px. The search opens through its icon in the title bar. Threads stand below the name of their project and say on the right when something last happened. A collapsed project shows the most important state of its threads. The bottom says how many agents are working right now, with the filter next to it. On hover, the icon of a project turns into the arrow that collapses and expands it. Snoozed and settled threads rest at the bottom edge.
- **Title of the chat:** the icon of the project and the name of the thread, nothing else.
- **Project page:** A question as the heading. Project, branch and "Own worktree" are in one row above the composer, with threads and actions below it.
- **Composer:** In the chat one line, as long as nothing is written. After that and on the project page, the text is above attach, permissions, model and send. Full access appears in amber. Permissions, model and effort are words without an arrow.
- **Model picker:** a narrow list by agent, the logo in every row, the search at the bottom. A choice closes it. The effort has its own menu and `/effort`, and a gauge shows the level (since [0016](0016-composer-and-pill.md)).
- **Info:** plain lists without cards for environment, agent with context, running work, tasks with progress, subagents and changed files. A file leads to its changes.
- **Changes:** a single bar with scope, files and how many of them have been viewed. Individual commits are in the menu of the scope. Every file carries a letter for what happened to it.
- **Steps in the chat:** three levels. A finished turn shows its answer and above it "Worked for 48s", even the newest one. Expanded, it shows one quiet sentence without an icon per section: "Edited main.rs, ran 2 commands". That opens into the individual steps with icon, name and target, and each of those into diff, output or thoughts. Whatever is running right now is a shimmering sentence. A turn without an answer stays open. The duration and the button to copy the answer appear on hover. Long changes are cut short until you want to see them in full.
- **Window:** Every system gets the same title bar. On Windows and Linux, the window buttons are on its right, and nothing lies beneath them. Only macOS is translucent; the colors carry the surfaces even without it.
- **Search in the conversation:** the same bar as in changes and files, with ⌘F or Ctrl+F. It starts at the last match and expands whatever hides it. The words are highlighted in the text, in messages as well as in answers; the message or answer you are at more strongly and with a border. Only someone who jumps to a place from elsewhere sees it highlighted as a whole. If a panel is next to it, Ctrl+F searches there; if it shows "No changes", there is nothing to find there, and Ctrl+F searches the conversation.
- **Palette:** tabs for All, Threads, Projects and Actions, to be switched with Tab. Threads and projects carry the icon of the project, keys are shown as caps at the right edge and are called Ctrl, Alt and Shift on Windows.
- **After a slash:** icon and name on the left, on the right what the command does. Whatever is only possible once the agent is done is pale and says so.
- **Menu of a thread:** also mark as unread and, for the open one, copy the conversation as Markdown.
- **Settings:** The name of the page is in the title bar. Groups on surfaces of their own. On and off is a switch. Above the navigation is a search that leads down to the individual row. Under "Agents" you can choose for each model whether it appears in the picker. The one in use always stays there.
