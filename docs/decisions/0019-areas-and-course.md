# 0019: Areas, and the use at a glance

As of 28 December 2026. Reason: Some concepts come from [dither-code](https://github.com/alextyhwang/t3plus), formerly t3+. Only its ideas, as its license allows no commercial use: nothing of its code is here. The thread list stays as it is, and so do our backgrounds and colors. Where this document contradicts [0005](0005-project-rail.md) or [0006](0006-usage.md), this one applies.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## Areas

**Decided:** Projects can be put into areas, such as one for work and one for what is private (asked for by the user, 28 December 2026).

**Derived:**

- The areas stand side by side above the list, with "All" first. Without any area nothing is there, and everything looks as before.
- The bar of the projects and the list show only what belongs to the chosen area. A project is in one area at most. Threads without a project are only in "All".
- A project gets into an area through its menu. The name above the list opens a menu for a new one, and a right-click on an area renames it or takes it away. Its projects stay.
- A dot at an area that is not shown says that something in it waits for the user or has news, in the color of the most urgent one. It does not blink.
- Whoever opens a thread of another area is there afterwards. What is added while an area is shown belongs to it.
- Areas belong to the window, like the order of the projects. The daemon knows nothing of them.

## Course of the limits

**Decided:** What is left of a subscription is drawn as an area of pixels over the days: on the page of the usage, in the thread details and below the field of a new thread (asked for by the user, 28 December 2026).

**Derived:**

- It shows the longest window that stops every model, usually the week, from three days ago to four days ahead. Several accounts of an agent count together, as in the limits.
- What was is what the agents said in their turns, which the daemon already keeps. A straight line joins two of these times. A window begins whole.
- What will be goes on at the pace of the window so far, with an edge that has gaps. In the first tenth of a window there is no pace, and so nothing is drawn there. If it is empty before it starts over, it says when, in the color for warnings. [0006](0006-usage.md) had left such a time out.
- In the thread details it can be hidden like every other line. It goes first where there is little height.

## A new thread

**Decided:** Below the field of a new thread stand the statistics (asked for by the user, 28 December 2026).

**Derived:**

- These are the course of every subscription, the tokens of each day of the last 13 weeks, and what each agent used in the last 14 days with the cost of 30 days. Each leads to the page of the usage.
- What is not known is left out, and so is everything in a low window. A switch under "General" hides them.
- The numbers are added up once and only again when something is new, not with every letter that is written.

## Pixels

**Derived:**

- Areas below a curve are dense at their edge and dissolve towards the ground. This also holds for the history of the usage. The days of the year on GitHub are filled more or less instead of being paler.
- A square covers whole pixels of the screen, or the pattern would flicker.
- The colors are those of the agents and of the theme.

**Decided:** Whatever is a chart looks like this, on the page of the usage and on those of Git, but nothing else, and all of it stays easy to read (asked for by the user, 28 December 2026).

**Derived:**

- A bar that says how full something is or how large a part is dissolves at its end, as in the thread details. This holds for the agents and models on the page of the usage and for downloads. A bar of several parts has straight edges and solid colors, as its colors are explained below it.
- In the graph of the branches and in the merge queue the lines turn in steps, and the commits are squares without their corners. The lines themselves stay solid, and their colors and places are the same as before.
- Signs, rings of progress, the level of the microphone and the map of the computers are no charts of this kind. They stay as they are.
