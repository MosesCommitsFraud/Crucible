# 0015: More compact

As of 24 December 2026. Reason: [refurnish](https://github.com/maria-rcks/refurnish) changes a lot about T3 Code the way Crucible should have it too. Only what differs from T3 Code there is taken over, and without the colors. What Crucible deliberately decided differently before stays. That includes the project rail from [0014](0014-looks-for-0-1.md).

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## List of threads

**Decided:** A row says what its thread is waiting for. Everything is more compact. The rail with the projects stays as it is. When it gets tight, only the icon is there instead of "Approval" or "Failed". Everything also looks good over a background picture.

**Derived:**

- The threads of the chosen project stand in the order of what they need: Pinned, Needs you, Working, Drafts, Idle. Every part has a plain heading with its number. An empty one is not there, and pressing the heading collapses it. The open thread stays visible even then.
- With all projects, the threads still stand in the folders of their projects, with the rows as before. Whoever turns off the folders in the settings sees the same parts for all projects together. Before, that was a single list.
- "Needs you" first has what is waiting for an answer or has failed, then what is done and not yet read, each with the newest at the top. What is working stays in its place as long as nothing new is written.
- What is working is no longer collapsed by itself.
- After a break of six hours, what was finished before it no longer counts as new and stands under "Idle". It stays unread. What was marked as unread by hand stays at the top.
- A row is 46 px high. On the left is the sign of its state, the same as in the folders and at the tiles of the projects, and moving dots for "working" (**asked for by the user**, 27 December 2026). Type and colors are those of the folders too. Next to it are the title and on the right only the time. For running work it is its duration.
- Below it is the command that needs an approval, the question or the error. Otherwise the project with its picture and the branch are there. If a project is chosen in the rail, what the agent is doing or the branch is there.
- At the end of this line are the pull requests with number and color of their state, the issues, the computer and the logo of the provider (**asked for by the user**, 24 December 2026). The name of the agent is no longer there. If several pull requests are linked, the row shows those still being worked on, at most two, and "+n" for the others. Next to issues it is only one. The own computer is only an icon, another one also has its name. The card under the pointer names up to four pull requests with title.
- Whoever has arranged the rows themselves or turned off the second line keeps them that way.
- If the room in a row is not enough for the title and the word of the state, only its icon is there. What is measured is how wide both really are, and the title keeps at least 96 px. The word is then under the pointer, and a screen reader always reads it out.
- Search and "New thread" are in the title row of the list. The search is an icon that opens into the field. Without the project rail, the plus for another project is next to it. Below it, with the rail, the name of the project with its menu stands as before.
- Notices stand at the foot of the list in a single line. If there are several, a button with their number shows the others.
- If a limit has at most 20% left, that stands at the foot of the list, with what is left and the time until it resets. The cross hides it until then, pressing it opens the usage (**asked for by the user**, 24 December 2026).
- The foot of the list is one line that is always of use: at the left "Settled" and "Snoozed" with their numbers, at the right what is left of each subscription and the sign for updates. Pressing a shelf shows its threads at the end of the list, pressing it again hides them. If there is little room, first the names of the shelves go, then the subscriptions with the most left. The one a warning speaks of is not said twice. Warnings, "Undo" and an update that is under way stand above this line (**asked for by the user**, 25 December 2026).
- While a thread is being dragged, two areas for snoozing and settling stand below the list. When snoozing, the menu asks until when. On its project's folder, a thread that was put away comes back (**asked for by the user**, 24 December 2026).
- If a thread is idle while agents are still working for it, an hourglass and "Waiting" stand there. Commands in the background do not count, because a dev server is always running.

This replaces the section "List of threads" from [0009](0009-models.md) for the list of a project and "The list stays single-line" from [0005](0005-project-rail.md). The sentence from [0014](0014-looks-for-0-1.md) that with a chosen project all its threads stand there without a heading still applies to the heading of the project.

## Thread details

**Decided:** The card says what is left of the session limit, the weekly limit and the context. An icon opens the folder instead of a row of its own.

**Derived:**

- A row is 28 px high. A fine line stands between the parts.
- First comes the computer. At the end of its row are the program that opens the folder and an arrow for the other programs.
- After that comes the branch. At the end of its row are the next step of Git and "…" for all others. If a step is running or one has just succeeded, that stands in a row of its own below.
- Then follow pull request and issues, the changes with + and −, further repositories and the project actions. What the changes are compared with is under the pointer.
- Then the limits stand there as a number, without bars. One that is used up faster than its time passes carries an icon. The context has a thin bar and next to it the button that compacts it. What a provider says nothing about is missing.
- Limits and context are visible from the start. Whoever has deselected them or reordered the parts of the card keeps that.
- If the computer or the branch is moved, the icons at its end go along. If they do not stand directly behind it in a custom order, they are rows of their own again.
- What is set on the card itself stays: width, extent, background, lines, programs, content and order. This here is only how it looks without a choice of your own. If the programs stand side by side as icons, they have a row of their own again.
- If there is no room for "1 failed" next to the next step of a pull request, only the number stands there.
- In a low window, the card leaves out what counts least, as before. Because it is more compact, that comes later.
- If there are more than two limits, only the tightest is there and expands the others. Servers, running commands and the lineage can be collapsed in the same way, and the card remembers that.
- The bar of the context is divided by what is in it. The numbers are under the pointer.
- A subagent has two lines: its name, below it model, effort and what it is doing right now.
- Whether the card is open from the start for a thread can be set.

This replaces the order from the section "Thread details" in [0009](0009-models.md).
