# 0002: Views and controls

> During the [port](../porting.md), the look of T3 Code and DevBench applies.

> Partly replaced by [0004: Depth and color](0004-depth-and-color.md): window, color, interface font and the structure of several views.

As of 19 December 2026. Builds on [0001](0001-design.md) and uses its fonts, colors and dimensions.

**Task:** Look through T3 Code, OpenCode and DevBench closely and put together a coherent overall design from them, clean like the browser Ardia. Usage and sidebar should follow T3 Code, diffs OpenCode and T3 Code.

**Status:** Provisionally accepted on 19 December 2026 and therefore the basis for building. Details will be refined later. Everything is drawn except the items in [section 18](#18-open).

**Added on 19 December 2026** after looking through Raycast Agents, whose features and design were explicitly liked: single-line threads with child threads, project page, single-line composer, approval at the composer, review by other models, setup of worktrees and first start. The details of these are derived. Where the app is already built differently, this version applies.

All px values are logical pixels at 100% scaling.

## Summary

| Area | Decision |
|---|---|
| Principle | Rows instead of cards, every piece of information in one place, color only for states |
| Sidebar | grouped by project, one row per thread with its state as an icon, child threads indented |
| Project page | composer, with the project's threads, issues, pull requests and actions below it |
| Composer | one line, grows while you type. Approvals and questions are attached directly to it |
| Review | other models read the changes, findings can be selected and fixed |
| Model and effort | one button, one window, which also holds Alone, With an advisor and Team |
| Thread info | a 280 px column on the right in the chat, a menu when the work area is open |
| Subagents | line in the conversation, list in the info, threads of their own also in the sidebar |
| Issues and pull requests | one shared form: 440 px list, detail next to it |
| Worktrees | disk space per worktree with selection and deletion |
| Usage | limits, history, table, without tiles |

## 1. Rules against arbitrariness

These rules apply to every new view.

1. **Rows instead of cards.** Lists, settings and figures stand on the surface and are separated by spacing or a fine line. Only diffs, the composer, the list of findings and places that need an answer get a frame. No frame within a frame, except for a code surface.
2. **Color only for states.** Amber means "your turn", red means error. Otherwise green and red appear only in diffs and in the terminal. Success is a gray check mark. Chart lines may have one color per provider.
3. **A state is a word or an icon.** No filled pills, no colorful labels. If there is only an icon, every state has its own shape. The word is in the tooltip on hover and for screen readers.
4. **Every piece of information has one place.** The branch is in the info and not also below the composer.
5. **One filled primary action per area.** Everything else is text or has a fine border.
6. **No decoration.** No gradients, no glow, no textures, no illustrations in empty views, no suggestion tiles. The only exception: above the composer, the chat fades into the card color over 24 px, so that the text does not break off hard.
7. **No letter-spaced capitals** and no provider logos. Groups are simply called "Claude", "Codex", "OpenCode".
8. **An icon only if it tells something apart.** Menu items with a name that is already clear need none.
9. **Numbers** have digits of equal width and are right-aligned. Anything unknown is called "unknown" and not 0.
10. **Text** says what happens. "You can merge as soon as all checks are green" instead of a disabled button without a reason.

## 2. Building blocks

| Building block | Dimension |
|---|---|
| Row | 30 px, 8 px rounding, 8 px padding |
| Row with two lines of text | 52 px in lists, 50 px in the sidebar, if turned on there. 13 px at the top, 12 px at the bottom |
| Composer | 44 px when empty, otherwise by content |
| Step in the conversation | 28 px |
| Button | 30 px, small 24 px with 6 px rounding |
| Icon button | 28 × 28 px |
| Header | 44 px, second bar in the work area 36 px |
| Menu | 10 px rounding, 4 px padding, rows in it 6 px rounding |
| Surface on hover | white 6% dark, black 4% light |
| Selected row on the card | white 8% dark, black 6% light |
| Menu surface | `#1E1E1E` dark, `#FFFFFF` light |
| Bar | 4 px, neutral |
| Spinner | 12 px, 1.5 px stroke |

New colors:

| Role | Dark | Light | Contrast on the card |
|---|---|---|---|
| "Your turn", on the card | `#E0B060` | `#865800` | 9.1:1 and 6.2:1 |
| "Your turn", on the frame | `#F0C67E` | `#744C00` | |
| Error, on the frame | `#FFB3B3` | `#9E1F15` | |
| Chart, Claude | `#D97757` | `#B85432` | 5.8:1 and 4.8:1 |
| Chart, Codex | text color | text color | |
| Chart, OpenCode | `#5B9BBD` | `#3A7897` | 5.9:1 and 4.9:1 |

The values for the frame reach at least 4.6:1 even at 88% opacity over white or black, selected rows included.

## 3. Sidebar

The model is the project folders from T3 Code. DevBench already has project groups and two-line threads as the default.

- **At the top:** search, filter, new thread. Below that "Waiting for you" with a count. It holds all open approvals and questions of all threads, including those from subagents.
- **Project:** first letter, name, arrow. When collapsed, it shows the count.
- **Thread:** one row with the title, on the right the icon of the pull request and at the far edge exactly one state. On hover, the actions appear in the same place, without anything moving.
- **Child threads:** Subagents with a thread of their own are indented below their parent thread, connected by a fine line. Native subagents are not listed here, because you can only read them.
- **Second line:** can be chosen in the settings: Off, Branch or Last step. The default is "Off".
- **Numbers:** While Ctrl is held down (macOS: ⌘), the numbers 1 to 9 appear instead of the states. Ctrl and a number opens the thread.
- **Below that:** "Snoozed" and "Settled".
- **At the bottom:** Issues, Pull requests, Usage, Machines, Settings.
- **Group by state** can be chosen in the filter and in the settings. Then whatever needs you comes first, followed by "Working".
- **Collapsed:** icon bar from 0001. A dot on the project shows that something is waiting for you. On macOS, the window buttons are then at the start of the card.

| State | Icon |
|---|---|
| waiting for approval | hand, amber |
| has a question | question mark in a circle, amber |
| error | exclamation mark in a circle, red |
| working | spinner |
| finished and unread | dot in the text color |
| idle | nothing |

The icon of the pull request is gray and only turns red when a check has failed. All icons reach at least 3:1 on the frame, also when selected and over a light or dark background. The connecting line is decoration; the indentation alone is enough to understand it.

The header shows the path: "Crucible › Check recovery", for a child thread with the parent thread in between. Every part can be clicked.

## 4. Composer

- When empty, it is one line: `+` on the left, model with effort, permission level and send on the right. While you type, it grows upward, and the controls then slide below the text.
- **Suggestion:** After a turn, the empty field shows the next sensible step in gray, for example "Commit and open a pull request". Tab accepts it as text, but only you send it. It follows fixed rules based on the state of the thread and costs no model call. Can be turned off.
- **Keyboard:** Whoever starts or chooses a thread with Ctrl+N, the "New thread" button, the palette or Ctrl+1 to 9 types straight into the field (macOS: ⌘). A click in the list leaves the keyboard in the list, so that the arrow keys continue there.
- Send becomes stop while the agent is running and the field is empty.
- Computer, base branch and "Own worktree" appear only on the project page, above the field. After that, they are in the info.
- Queued messages stand dashed at the end of the conversation, which is where they will land. Actions: "Send now", "Edit", "Remove".

### Commands with `/`

`/` at the start opens a list above the field, each row with a short explanation. The skills are below it.

| Command | Effect |
|---|---|
| `/review` | other models look through the changes, see [section 9](#9-review-by-other-models) |
| `/model` | switch model and effort |
| `/permissions` | switch permission level |
| `/worktree` | move the thread to its own worktree or back |
| `/fix` | fix checks and comments on the pull request by itself |
| `/compact` | summarize the conversation and free up context |
| `/usage` | limits and reset |

The names follow the language of the interface. The English ones always work.

### Model and effort

One window, 500 px wide and always the same height, opens upward.

- **At the top:** Alone, With an advisor, Team. This combines the separate choice from section 6.8 of the plan with the model picker.
- **On the left:** search and models by provider. Local models are listed with the name of the computer.
- **On the right, 190 px:** effort, below it "Fast" and context size.
- After you choose the model, the window stays open and jumps to the effort. ↑ and ↓ change the row, ← and → the column, Esc closes.
- **Team:** template, model per role and budget in the same place.
- After that, the button shows "Opus 5.5 High" or "Team Balanced".

### Permission level

Always visible, with a word. The menu shows all five levels with one line of explanation each. The default is "Supervised".

## 5. Thread info

A 280 px column on the right next to the chat, without a frame of its own and without a shadow. When the work area is open, the same content appears as a menu under the button in the header.

| Order | Content |
|---|---|
| 1 | place of work, branch, changes with `+` and `−` |
| 2 | pull request with one state and exactly one action, linked issue |
| 3 | Running: programs in the background, with port or running time and a button to stop them |
| 4 | tasks with a count |
| 5 | subagents or team, with running time and last step |
| 6 | context with a bar |

- Empty sections are left out entirely.
- Action on the pull request in order of priority: resolve conflict, fix, mark ready, merge.
- "Fix by itself" on the pull request is a switch and off at first. When it is on, a red check or a new review wakes the thread. This is "Watch" from section 7.4 of the plan.
- A click on a port opens the browser in the work area.
- In a team, row 5 also shows orchestrator, advisor and consumption. This replaces the separate bar above the conversation from section 6.8 of the plan.

## 6. Subagents

- **In the conversation** one line: task, model, last step, running time, state.
- **In the info** the list, including finished subagents.
- **In the sidebar**, Crucible subagents appear as a child thread. Opened there, the conversation fills the whole card.
- **A click** in the conversation or in the info opens the subagent next to the parent thread in the work area. At the top are model, effort, place, running time and "Stop", then the task.
- Crucible subagents have "Write" at the bottom. Native subagents are read-only, so the button is left out there.
- "Stop" asks for confirmation in the button itself: the first click turns it into "Really stop?" for three seconds.
- Approvals and questions from a subagent also appear in the parent thread, with the name of the subagent.

## 7. Work area and diff

Tabs: diff, terminal, browser, opened subagents, pull request, files, screen of a machine. `+` shows the same list with one letter each as a shortcut.

- **Diff:** single-column, can be switched to split. Source on the left, rare options in a menu.
- 2 px bar on the left, changed words with a stronger background, unchanged lines as an expandable line with a count.
- New files are shown without a green surface, because otherwise everything would be green.
- **Viewed:** a circle per file. The bar keeps count, for example "1 of 3 viewed". If a viewed file changes, it is open again.
- Comments on lines are collected and sent to the agent together.
- **Files:** In the text of a file, Tab indents. Esc, then Tab or Shift+Tab leads out again with the keyboard; after the Esc, the line above the file says "Tab leaves the text". Any other key takes that back, and a second Esc releases the keyboard as in every field.
- **Terminal:** a tab of its own, can be split, a selection can be given to the agent.
- **Browser:** While the agent is in control, the bottom says what it is doing, with "Take control" next to it.

Values in the diff:

| Role | Dark | Light |
|---|---|---|
| Line added | `#0DBE4E` 10% | `#18A46C` 10% |
| Line removed | `#FF2E3F` 10% | `#D52C36` 8% |
| Word added | `#0DBE4E` 25% | `#18A46C` 24% |
| Word removed | `#FF2E3F` 28% | `#D52C36` 15% |

In dark mode, syntax colors on highlighted words are mixed half and half with the text color. Otherwise purple would reach only 2.8:1 there; mixed, it is 4.9:1.

## 8. Conversation: approvals, questions, errors

- **Steps** are gray sentences without an icon: "Read 3 files, 2 searches". Commands are in OpenMono. Only errors have an icon.
- **Finished turns** shrink to "Worked for 48s" and the answer. A click shows what happened, [in three levels](0004-depth-and-color.md). Without an answer, everything stays open.
- **Approval** at the composer, in one frame with it: command, place, reason, "Deny" and "Allow". The conversation only says "Waiting for your approval". "Allow" applies once, there is no "Always allow".
- **Text instead of a button** denies and gives the agent the text as a new direction. That is why the field says "Or say what should happen instead".
- **Keys:** Ctrl+Enter allows, Ctrl+Shift+Backspace denies, on macOS ⌘↩ and ⌘⇧⌫. Both apply to the approval and the plan that are being shown, and only while there is nothing in the composer: what you have written is sent with Enter as before, as a denial with a reason. If a settings page or the palette lies over it, the keys do nothing, because nobody should allow what they cannot see. Questions stay with digits and Enter. The keys are shown as a hint on the buttons and can be changed in the settings.
- **Several open approvals** come one after another, with "1 of 2".
- **System notifications** name only the thread and that it is waiting. They do not contain the command or answer buttons, because others can see the screen and nobody should allow a command unread. A click opens the approval.
- **Question** at the composer, answers with 1 to 9 or as your own text.
- **Plan** with "Change" and "Implement plan".
- **Error, limit, sleeping server, preparation of a worktree:** always one line with an icon, text and one action. No colored box.
- If a step ran on another computer, its name is in the line.

## 9. Review by other models

`/review` or the suggestion in the composer turns it into a sentence: "Review **all changes** with **Opus 5.5** and **GPT-6.2 Sol**". Every bold part is a menu. Below it is room for "What to pay special attention to?".

- **Scope:** all changes, uncommitted, against base or one commit.
- **Reviewers** have the level "Read only" and run as subagents of their own. Several models work independently of each other. Identical findings are combined.
- **Result:** a list in the conversation, grouped by errors, test gaps and improvements. Every finding has a level, title, one sentence, file with line and who found it.
- **Levels** P0 to P3. Only P0 and P1 are red.
- **Select and fix:** P0 to P2 under "Errors" are preselected. The primary action names the count: "Fix 2".
- **Per finding:** "Ask", "Done", "Dismiss". A click on the file shows it at the line in the diff.
- **Reviewing again** remembers finished and dismissed findings and shows what is open.
- A finding is a claim by the reviewer. Nothing is changed until you have made your selection, and then under the permission level of the thread.

## 10. Issues and pull requests

Both use the same form: the list on the left, the detail on the right.

**Issues**

- A row shows title, number, project, labels and age. "in progress" with a spinner means that a thread is working on it.
- Labels are text without color.
- "Work on this" opens a new thread with the issue linked and its own worktree. Only you send it.
- Selecting several: "Start one agent each" appears at the bottom.
- New issue: dialog with the repo's template, title, fields, labels and assignee. "Create and work on this" is the second action.

**Pull requests**

- Groups: Yours, For review, Others. On the right is exactly one state, the most important first: check failed, conflict, changes requested, waiting for you, checks running, draft, ready to merge.
- Tabs: overview, commits, files, checks.
- **Checks:** failed ones first and expanded, with the error message and an excerpt from the log. Plus "Whole log", "Re-run", "On GitHub".
- The primary action depends on the state, here "Fix check". Merge is at the bottom, with the reason if it is not possible yet.
- "Check out" explains both ways: own worktree or this repo.

## 11. Worktrees and storage

Settings → Storage, implemented according to section 7.12 of the plan.

- Table: worktree, thread with state, bar, size, last used. Largest first.
- Only worktrees whose build folders are safe to delete are preselected. Locked ones give the reason.
- Primary action "Delete build folders", next to it "Remove whole worktrees".
- Switch: worktrees, projects, app data.

## 12. Usage

- **Limits** first: provider, period, bar, remainder, reset. The mark in the bar shows how much of the period has passed. If the bar goes past the mark, the limit will be reached before the reset if things continue like this. From 85%, the number turns amber.
- **History:** 1.5 px lines, fine grid, without filled areas. On the left the total as "Equivalent at API prices" and the share per provider.
- **Table** by model, project, thread, role or computer.

## 13. Machines

- For each machine, the name, the state as a word and one visible action. CPU, memory, disk and GPU as rows with bars.
- VMs are indented below their server.
- Permissions for agents as four switches: read status, commands and files, power, control the screen. All are off at first.

## 14. Project page, worktrees and first start

**Project page**

It replaces the "New thread" view and opens with a click on the project.

- At the top the name, below it in one row computer, base branch and "Own worktree", then the composer.
- Below that tabs: Threads, Issues, Pull requests, Actions. They show only this project.
- "New thread" opens the page of the project used last. Through the name you switch the project or choose "Without a project".

**Setting up a worktree**

Settings → Projects, per project:

| Field | Effect |
|---|---|
| After creation | command, for example `cargo fetch`. The first message waits until it is done |
| Copy along | files that Git ignores, for example `.env` |
| Before removal | command for cleaning up |

- The entries are in `.crucible/worktree.json` in the repo and apply to everyone who works on it.
- Commands from the repo only run once the folder is trusted. If they change, Crucible asks again and shows the difference.
- If the command fails, that appears as a line in the thread: "Retry" or continue without the setup.
- Existing setup files of other programs are recognized and offered for import, never run without asking.
- A repository can suggest actions in `.crucible/actions.json`: `{ "actions": [{ "name": "Test", "command": "cargo test", "sign": "test" }] }`, with the same fields the dialog has (`page`, `opens_page`, `on_worktree`, `first`, `on_settle`, `ends`). They do nothing until the user has seen one in the dialog and saved it. After that it is the user's own, and a change to the file does not change it.

**Moving a thread**

A thread can move from the project folder to a worktree of its own and back. Crucible asks whether the open changes come along or the new place starts clean. Nothing is deleted in the old place. Locked while the agent is working.

**First start**

One page instead of several steps: at the top the agents that were found, with sign-in and "Install", below them projects from Claude Code and Codex to check off. "Skip" is always possible. Nothing is moved or changed during the import.

## 15. Other views

- **Command palette:** 560 px, threads, issues, pull requests and actions in one list.
- **Settings:** The navigation replaces the sidebar. One row per setting, the control on the right.
- **Deleting and archiving:** Undo instead of a confirmation, as long as the step can really be taken back. This does not apply to files on disk.

## 16. Lack of space

| Width of the card | Behavior |
|---|---|
| from 1040 px | chat and info column side by side |
| below that | info as a menu |
| Work area | starts at 600 px, at least 400 px, the chat keeps at least 400 px |
| no room for both | work area lies over the chat |

In the header, the project name is dropped first, then the title is shortened. In the composer, the word of the permission level is dropped first, then the effort. Send always stays.

## 17. What comes from where

Behavior and structure are adopted, no code, no brands and no themes.

| Source | Adopted | Left out |
|---|---|---|
| T3 Code, `bc53b79` | one button for model and effort, fixed height, info with one action per pull request, queued messages in the conversation, structure of the usage page, project folders | provider bar, favorites and "NEW" in the model window, 16 configurable info items, the same information in several places, blue main color |
| OpenCode, `0ec852c` | diff with a narrow bar and word highlighting, subagent as one line, stop in two steps, cards without dividers to the frame, undo instead of a dialog | scattered session data, two model pickers, "Always allow" as the main button, hidden permission level |
| DevBench, `598c9ed` | project groups with two lines, "Work on this", log excerpt for checks, machines with four permissions, VMs below their server | pills and boxes in comments, overloaded menus and toolbars |
| Raycast Agents, manual and pictures | single-line threads with child threads, project page with composer, single-line field with suggestion, approval at the field, steps as gray sentences, review by several models, "viewed" per file, setup of worktrees, import at the first start | floating button groups, Inter, very pale text, blue links, colored icons in the settings, permanent permission, features for teams |
| Ardia | translucent frame with an opaque card, few identical building blocks, rows without frames of their own | browser tabs |

No interface was found in T3 Code, OpenCode and DevBench for issue templates, several selected issues and a constant overview of the space per worktree. These parts are newly designed. These three were evaluated from their source code, Raycast Agents from the [manual](https://manual.raycast.com) and from published pictures, as of 19 December 2026. None of them was run.

## 18. Open

1. **Polishing** of the individual views, as soon as they can be seen in the app.
2. **Other themes:** Amber, error and chart colors are only checked for "Monochrome".
3. **Narrow windows** are described but not drawn yet.
4. **Theme editor** is not drawn yet, see 0001.
5. **Importing old threads:** Whether conversations from Claude Code and Codex can be read and continued reliably has not been checked. Until then, the first start only imports projects.
6. **Ctrl and a number** can overlap with other shortcuts, above all in the terminal. To be settled when building the keyboard shortcuts.
7. **File name** `.crucible/worktree.json` is a suggestion.

Noted for later, not drawn: scheduled tasks that the daemon starts even without a window, and a keyboard shortcut that attaches the currently active window to a thread as a picture.

## Effects on the plan

- Section 6.8: "Alone, With an advisor, Team" sits in the model window. The team bar becomes part of the info.
- Section 7.1: project page, setup and moving of worktrees, import at the first start.
- Section 7.2: review by other models and "viewed" per file.
- Section 8: The machine picker "Work on" is on the project page above the composer, later in the info.
- Section 1, "Later": schedules and attaching the active window.
