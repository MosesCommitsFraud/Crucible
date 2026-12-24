# 0007: Settings

> During the [port](../porting.md), the look of T3 Code and DevBench applies.

As of 20 December 2026. Reason: The settings are growing. They should read like a reference book: ordered by kind, every row explains itself, and what is still missing says so.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## Order

**Decided:**

- Providers, source control with issues, and environments each have a page of their own.

**Derived:**

- The settings stand in the place of the chat, next to the rail and the thread list, and not as a window on top. Both stay usable: choosing a thread leaves the settings.
- First comes the list of pages, each with an icon, its name and, on the right, what is chosen there ("Dark · Crucible", "3 of 4 on"), otherwise what can be set there. A page takes the place of the list, and the arrow with its name leads back.
- Esc goes back one step at a time: out of the search, from a provider to the list of providers, from the page to the list, from there to the chat.
- From 880 points on, list and page stand side by side, so also in the usual window next to the thread list.
- The rows of the list grow with the window (32 to 44 points), so that it fills the height and does not hang in the top corner.
- In themes with a picture, the settings have the same clear background as the thread list next to them, without frosted glass (**asked for by the user**, 24 December 2026). The chat behind them cannot be seen in the meantime.
- There is no X for closing (**asked for by the user**, 24 December 2026). Esc, the gear and any thread lead out.
- What belongs to the chat, including the pill above the composer, never lies over the settings (**asked for by the user**, 24 December 2026). The only exception is a running recording: its line stands at the bottom in the middle, because otherwise nothing says that the microphone is on. That the daemon cannot be reached is shown in the chat and at the bottom of the thread list, and only until it answers again.
- If a version cannot read something in `window.json`, only that goes back to its initial value. Everything else stays, and the old file lies next to it as `window.json.unreadable`.
- If less than 560 points were left, the thread list gives way as long as the settings are open. Its button brings it back and closes the settings.
- The list of pages is ordered by kind. A little space separates the kinds, no word above them is needed:
  - General: appearance, notifications, keybindings. This kind comes first.
  - Agents: providers, usage.
  - Code: projects, source control, storage.
  - Connections: environments.
- The page of the agents is called "Providers", because it stands under "Agents" and shows the programs and accounts, not the work.
- The search across all pages stays and knows the new rows too.
- For Tab, the list of pages is a single stop, at the page shown. ↓ and ↑ go from page to page, Enter shows it. In the search, ↓ and ↑ go from hit to hit while the keyboard stays in the field. Enter leads to the row on its page, and Tab reaches the switches of the hits.
- The hits of the search are the rows themselves (**asked for by the user**, 24 December 2026): ordered by page, with their number, and switches and choices work right there. The heading of a page leads to it. Next to the list, the hits stand in the place of the page, otherwise in the place of the list. What is not a row on its page right now, for example in a collapsed part, leads there instead.
- Where there is only room for list or page, one comes in from its side and the other leaves: 160 ms in, 120 ms out (**asked for by the user**, 24 December 2026). If the system asks for less motion, they only cross-fade.

## Rows

**Derived:**

- Every row has a name, a sentence below it if needed, and the choice on the right.
- "Settings" stands large above the list (20 points), the name of the page larger above its rows (24 points), and below it what is chosen or can be set there. Above each group, its subject stands in semibold (15 points), with a thin line to the end. The rows (14 points) are up to 1088 points wide and lie on the page without a box, a line separates each two. The icons in the list of pages have a single color.
- The language of the interface comes first on the first page and is named in both languages: like the system, Deutsch or English. Each language is called there what it calls itself, so that it can be found even in the wrong one. Notifications and the buttons of the window follow the choice.
- Keys are called what they are called on the keyboard of the language: "Strg+Umschalt+S" in German, "Ctrl+Shift+S" in English. macOS writes symbols that need no language.
- If a choice differs from the usual one, an arrow to its left resets it. Otherwise nothing stands there. This way a quick look shows what was ever changed.

## Providers

**Derived:**

- On the left is the list of all accounts with icon, name and state in one word. A dot means usable, a warning sign means that something is missing.
- On the right is everything about the chosen account:
  - State: the program with its version, and whether threads can work with it. If not, the reason stands there with the button that fixes it (sign in, or go to the instructions).
  - Account: name, another account of the same agent, remove. What the agent manages itself stands there as a sentence.
  - Models: each with a switch for whether it appears in the picker.
- A newly added account is chosen right away.
- If there is no room for the details next to the list, every account has a page of its own that its row leads to.
- As many theme tiles stand in one row as fit legibly: six in the usual window, three in the smallest. The colors of a custom theme stand in one column there, and the buttons of a row wrap.
- The smallest window grows and shrinks with the font size: 720 × 480 points at 100%, 900 × 600 at 125%. This way the interface has the same amount of room at every size.
- **Text size of the system (derived):** The chosen size is multiplied by the text size the system asks for (Windows: Settings › Accessibility › Text size, 100 to 225%; GNOME: Large Text; macOS has none). At 125% in the system and 100% in Crucible, the window therefore draws at 125%. Larger system text only counts as far as the window can then still hold what the smallest window holds: In a window of 1280 × 820 points that is at most 170%, in the smallest window the chosen size stays. This way the smallest window does not grow beyond a small screen, and nothing slips out of the window. Whoever wants more makes the window larger.
- A test goes through every scene in the smallest window at every font size: nothing that can be pressed lies outside the window. Exempt is what scrolls sideways.
- There are no environment variables per account, because the daemon does not know them. The page shows nothing that does not exist.

## Source control

**Derived:**

- The page shows the programs Crucible works through: Git and the GitHub CLI, each with its version. If one is missing, it says so there with a button to the maker's instructions. Crucible installs nothing itself.
- The daemon asks the programs for their version when the page is opened. It does not ask about sign-ins, because that would go to the network.
- Crucible does not read issues and pull requests yet. The page says so and what works until then.

## Environments

**Derived:**

- "This computer" shows the system, the state of the connection, the version of the daemon, since when it has been running and what it is doing right now.
- "This computer" has a row "Shell": what a new terminal starts there. The choices are the shell of the system and the shells the daemon finds on the computer, no agents. On Windows the one of the system is `cmd`, whoever wants PowerShell chooses it here. Actions of the projects keep running in the shell of the system, because they are written for everyone who works on the project. If the daemon no longer finds the chosen shell, the one of the system starts. The choice belongs to the computer; with further computers, each gets its own.
- "Other computers" says that a server as an environment is still to come.
- The page has a button of its own at the bottom left in the rail, next to usage and settings.

## Open

- Defaults for commits and pull requests, providers of the repositories, issue trackers.
- Other computers with kind of connection and state.
