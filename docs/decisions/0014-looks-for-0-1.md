# 0014: Looks for 0.1.0

As of 23 December 2026. Reason: Before the first release, Crucible should look better in some places. Where this document contradicts [0001](0001-design.md), [0004](0004-depth-and-color.md) or [0005](0005-project-rail.md), this one applies.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.
- **Open** means: still to be settled.

## Glass over a picture

**Decided:** The look of [Cloudbreaker](https://github.com/Haaris-7/Cloudbreaker) is available as a theme, with the dithered picture behind the window and the surfaces made of glass.

**Derived:**

- Cloudbreaker comes as two themes, "Cloudbreaker Evening" and "Cloudbreaker Bright".
- The picture covers the whole window and stands in its middle. Every dot of the picture is exactly a whole number of screen pixels wide, at every scaling. Otherwise the dithering flickers.
- List and chat only darken the picture. The panel on the right, the terminals at the bottom, the settings and everything that opens above the window are glass with blur behind it.
- The "Glass" slider applies here too. Turned all the way down, there is no blur.
- With this, text lies on a picture for the first time. Every text color has a contrast of at least 4.5 to 1 even over the lightest spot of the picture, and a test makes sure of it.
- Whoever asks the system for more contrast or for less transparency sees no picture.
- Source code, diffs and messages keep a solid surface.

**Open:** whether you can choose a picture of your own that Crucible dithers itself, and whether there are pictures for a light window.

## Themes

**Decided:** Without a picture there is now only one light and one dark theme. All others lie over a picture, of mountains, aurora or space, that is dithered like the one of Cloudbreaker. Buttons and gradients have the colors of the picture. The picker in the settings follows from that. Glass and darkening are as strong as with Cloudbreaker and the colors not too vivid, so that every text is easy to read.

**Derived:**

- Ten themes join Cloudbreaker: Alpenglow, Ember, Rose, Iris, Aurora, Grove, Carina, Andromeda, Keyhole and Graphite. The list of themes in [0001](0001-design.md) therefore no longer applies.
- All with a picture exist only in dark. Whoever sets the window to light gets the theme there that is chosen for light.
- Whoever had chosen one of the earlier themes gets, in dark, the one with a picture in the same color: Grove, Ember and Iris are still called that, Ocean becomes Carina and Orchid becomes Rose. In light they get the light theme.
- `tools/scenes.py` turns a photo into the picture: 768 × 480 dots, eleven levels from black up in one or two colors, ordered dithering, black towards the bottom. No level is lighter than the sky of Cloudbreaker, so that everything stays readable. The colors are muted, and what is fine and restless, such as stars, is weaker than on the photo.
- The photos are in the public domain or under CC0. Where each one comes from is in `tools/licenses.toml`.
- In the settings, every theme is shown as a small window with its picture: at the top "Crucible Light" and "Crucible Dark", below them the ones with a picture, last the user's own.
- A click shows the theme right away: A window that is always light turns dark for a dark theme, and the other way round. Whoever follows the system keeps doing so. Then two cards are chosen, and sun and moon say which applies to what.

## Project rail

**Decided:** The rail with the projects from [0005](0005-project-rail.md) comes back. The projects stand on the left like the servers in Discord, next to them only the threads of the chosen one.

**Derived:**

- At the top is Crucible's logo for all projects, below it every project as a tile of 40 px with its picture or its two letters. The chosen one stands out and has a bar at the edge of the window.
- At the corner of a tile is what matters most in this project: something is waiting, something has failed or something is done. It is the same icon in the same color as at the thread in the list. The tile is cut out around the icon, so that the background can be seen there and not a circle in a color of its own.
- If an agent works in a project, a light runs around the edge of its tile, also next to such an icon. A dot does not say that clearly enough.
- Pinned threads stand at the top in their project and nowhere else. Their project is therefore not named on them.
- At the bottom of the rail are the ways that used to be below the list: Pull requests, Issues, Usage, Environments, Machines, Inbox and, in the corner, the settings.
- If a project is chosen, its name stands above the list and opens its menu. In the list the heading goes away, and all its threads are there. With all projects, the list looks as before.
- Whoever opens a thread or a new draft of another project is there in the rail afterwards. If all projects are chosen, it stays that way.
- Whoever chooses a project gets to the thread they last had open there.
- Ctrl+Alt+↓ and Ctrl+Alt+↑ go through the rail, with "All projects" above the first.
- Tiles can be dragged, a right-click opens the project's menu. Pinned projects are at the top.
- The rail stays when the list is hidden. Whoever does not want it turns it off under "General". Then everything is as before, with the filter above the list.
- The rail takes 60 points. So that everything next to it stays as before, the window opens 1340 instead of 1280 points wide, and the smallest is 780 instead of 720 points wide.
- With the rail, the filter above the list is only there where there are several computers, or as long as the list is limited to several projects.

## Pull requests and issues

**Decided:** The lists and the pages of a pull request and an issue look as in [refined-t3code](https://github.com/giovaborgogno/refined-t3code). Its sidebar is not added.

**Derived:**

- Every entry stands in a row of 36 px, in groups that can be collapsed. A prefix like "fix(cart):" is quieter than the rest of the title.
- From 672 points of width, state, reviewers, checks, branch, files and labels stand on the right next to the conversation. On narrower pages they stand above it.
- Comments are cards, events are single lines between them, the oldest first. The field for a comment stays at the bottom.
- Labels are only on the page, not in the list.
- At the very top is the group "Needs you" (**asked for by the user**, 24 December 2026): first your own pull requests where something is stuck (changes requested, conflicts, failed checks), then those that can be merged, then those waiting for your review. The other groups do not repeat them. That applies to the usual order. Any other gives a single list without groups, and its button names it.
- In these rows, the reason stands in words as long as the title next to it can be read in full (**asked for by the user**, 24 December 2026). Under the pointer or with the keyboard, the one button for it appears at the end: merge, review or open. It lies on top of what is there and shifts nothing. Merging asks once more in the same place. The actions with Shift stay.
- What requires no review and whose checks have all passed can be merged too.
- On the page of a pull request, a sentence below the title says how it stands, with the button for it (**asked for by the user**, 24 December 2026). In the bar at the top the button only appears once the sentence has scrolled out of view.
- With issues, "Assigned to you" stands in the row if it is you (**asked for by the user**, 24 December 2026). The service's program says who you are there, or a pull request of your own does. If neither knows, nothing stands there.
- As long as a list is loading, a single calm line stands there instead of gray bars (**asked for by the user**, 24 December 2026).
- In the glass themes, the picture shines through these pages too. The headings of the sections scroll along there, because if they stayed at the top they would have to cover the text below them with a bar.
- Who merged or closed something, and whether a review is wanted from the team instead of from you, the service does not say. That is why neither stands anywhere.

## Window and input fields

**Decided:** Crucible draws its title bar itself, and the window buttons are in it. There is no white border around the input fields for messages and comments.

**Derived:**

- On Windows and Linux the buttons are on the right in the topmost row, on macOS on the left. What the app shows there keeps room for them on every page, also next to a pull request.
- If the border color of a dark theme is translucent, the border of the input field stays so too. A test keeps it quiet in every theme that comes with the app.

## The page about Crucible

**Decided:** It looks again as before the rebuild: at the top the logo, the name, a sentence and the version to copy, below them the details and the work of others. Only Lucide, T3 Code, OpenCode and Blood are listed there.

**Decided on 24 December 2026:** As with T3 Code, all other license notices are in the app and not as Markdown in the repository.

**Derived:** From the page, a row leads to the open source licenses. All libraries, fonts, icons and pictures are there with their license texts and a search. The build collects them from `Cargo.lock` and `tools/licenses.toml`. The author's own projects are not in it.
