# 0011: The browser

As of 21 December 2026. Reason: Plan 7.7, a browser that the user and the agents operate together.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## Streamed, not embedded

**Decided** (Plan 7.7): The daemon starts Chromium without a window and controls it over CDP. The window shows the pictures and sends mouse and keyboard back.

**Derived** from spike S4 ([measurements](../measurements.md)): From the press to the unpacked picture, 8 ms pass locally in the median and 24 ms at 95%, even at double pixel density. That is fast enough, so there is no embedded engine for the local case. One way for this computer, for servers and for agents.

## Where it runs

**Derived:**

- Every project has one browser in the daemon of the computer its threads work on. `localhost` therefore always means the computer of the agent, on a server too.
- Every browser has its own profile with Crucible's data, per project. Sign-ins stay until the next time but do not mix between projects.
- Besides that there are named profiles and incognito. A named profile applies in all projects; without one, it stays with the project's profile. The daemon knows which one is usual, because agents use it too. For one thread, another can be chosen in the menu. Incognito is deleted as soon as its browser stops. Removing or clearing a profile does so on all connected computers, and the entry only disappears once each has deleted it.
- Crucible takes an installed Chromium, Chrome or Edge, or the one from `CRUCIBLE_CHROMIUM`. If there is none, the tab says so.
- The browser starts when it is first opened and keeps running as long as the daemon runs.

## In the window

**Derived:**

- A "Browser" tab next to changes, files and context. At the top are back, forward, reload (or stop, as long as the page loads), the address and the "More" menu with new tab, hard reload, console, appearance, zoom and clearing cookies and cache. If the browser has several tabs, they stand below.
- The page gets exactly the size of its place and the pixel density of the window, at most 2. The picture stands at the top in the middle in points of the page, so a point in the picture is the same point in the page.
- An address without a scheme becomes `http://` for `localhost`, `127.0.0.1` and `*.localhost`, otherwise `https://`. What is not an address goes to the search engine from the settings, to DuckDuckGo if none is chosen. What no tab can show, such as `mailto:`, does not open, and neither does `javascript:`: A pasted script would otherwise run as the open page.
- Pressing the page gives it the keyboard. Text goes in as text, other keys with their names on the web, shortcuts with their modifiers. The wheel scrolls the page.
- Pictures come as JPEG at quality 80, as measured in S4.
- If there is no Chromium, Chrome or Edge on the computer of the thread, the tab offers to download a copy of its own. Only at the press of a button, never by itself, because it is a good 100 MB.
- What is downloaded is Chrome for Testing without a window in a fixed version. Before unpacking, the SHA-256 is checked. Google publishes none, so they are calculated from the downloads and compared with the MD5 from Google's storage. A new version comes with a new version of Crucible.
- For downloading and unpacking, Crucible uses the system's programs (`curl`, `tar` or `unzip`), no HTTP library of its own.
- A button in the bar counts warnings and errors of the page, failed requests too, as soon as there are any. It opens the console below the page. A newly loaded page starts empty. Chromium sends afterwards what came before it was shown. The window does not show plain logs, agents get them with `browser_console`.
- The zoom goes from 25 to 500%, in the steps of a browser. The appearance is like the system, light or dark. Both apply per tab and stay when switching. What a new tab starts with is in the settings on the "Browser" page.
- Links from the chat and from terminals open in the system's browser or, if the user sets it so, in a new tab next to the chat. With ⌘ or Ctrl they always open in the system. In the terminal, one click is enough, unless the program in it wants the mouse.
- The device toolbar gives the page a size of its own: a device from the list or free dimensions from 240 to 3840 points. The page then stands in the middle in front of a slightly set-off surface and is scaled down until all of it can be seen.
- Zoom makes the page smaller in its own points and draws it correspondingly larger. The place stays filled, and Chromium draws sharply up to double density.
- As a device from the list, the page takes itself for one with touch. A page without a `viewport` tag then lays itself out 980 points wide, as on a real phone.
- An empty tab offers the last pages of the project and what the thread has started. The window keeps this history on its computer, at most 50 pages per project and without a name and password in the address. Incognito and a subagent's own browser do not go into it.
- If a page does not come, the window itself draws what the reason was, with Chromium's error code and "Reload".
- What a page asks (notice, yes or no, an input, leaving, a sign-in over HTTP, files) stands in the window over the page, because Chromium has no window of its own for it. If nobody is watching or the user switches the tab, it counts as declined, otherwise the page would stand still. Name and password of a sign-in only go to this page and are not saved.
- The window draws select lists as a menu of its own. In frames with a process of their own and from 2000 entries on, it stays with Chromium, there the keyboard helps.
- Copying in the page puts the text on the window's clipboard, pasting takes it from there. The clipboard on the browser's computer stays untouched.
- The user picks files for a page on their computer. If the browser runs elsewhere, they travel along, together at most 11 MB.
- The browser puts a download on its computer. The window asks where it should go and only then fetches it. Downloads that are not fetched disappear after a day.
- A small pointer shows where an agent is pressing right now.
- If the panel does not show the browser, it can float over the chat: when an agent opens a page (unless it says `background`), when the panel closes over a page, or with the button in the bar. "Auto-show floating preview" turns the first two off. The page keeps its size and is only drawn smaller, and it takes the same input there. Where and how large the preview stands applies per thread until the window closes.
- A port that a program of the thread opens opens in a new tab of this browser and not in the system's browser. There, `localhost` would be this computer and not the one of the thread.
- If an agent opens a tab, the window sees it in the row of tabs right away.
- The page itself reports its title as soon as it changes. Chromium does not report it reliably when a script sets it.
- If for 15 minutes no window has shown a tab and no agent has used the browser, it stops. Next time it starts again, with the profile and therefore the sign-ins.
- Screenshots and recordings of the agents stay for a day.

## Agents

**Decided** (Plan 7.7): Agents open, read, click, type, wait, run scripts and take screenshots. As long as you are in control, the agent waits.

**Derived:**

- The tools are a group of their own, "Browser", among Crucible's tools and off until the user turns them on. They click and type, and that in the project's profile, so with the user's sign-ins there. Turning them on is the approval for it. The switch is on the "Browser" page of the settings, and a project can handle it differently.
- Agents work in the same browser the user sees next to the chat. Every step can be seen there, and the user can step in at any time.
- `browser_read` gives title, address, text and numbered elements. `browser_click` and `browser_type` take these numbers and press as with the mouse. The numbers are valid until the next read.
- `browser_go` takes an open tab somewhere else, `browser_close` closes it. `browser_act` can do what else a hand does: point, press a key, scroll, choose in a menu, drag and put files into a field.
- A dialog of the page does not hold up the agent. It learns the text and answers with `browser_dialog`. Before that, no tool does anything in this tab. If someone is watching, the user can answer too. Only the user answers a sign-in.
- `browser_view` gives a tab a size and light or dark colors. If a window shows it, the same setting changes there that the user has too. Otherwise it applies until a window shows the tab and takes it over.
- Crucible stays attached to tabs that agents have used, so that a dialog waits even when no tool is running.
- Without anything specified, a tool takes the tab that the project's agents used last.
- `browser_console` gives warnings, errors, uncaught exceptions and failed requests since loading. Chromium keeps them until someone asks. It does not always keep plain logs from before.
- A screenshot lands as a PNG with Crucible's data. The agent gets the path and looks at it with its own tool for images.
- `browser_record_start` and `browser_record_stop` make a video of a tab, with the agent's pointer. The video is made in a second, invisible page of the same Chromium, so without another program. It lies with the screenshots, disappears with them and becomes at most 50 MiB large. If wanted, it also shows pressed keys and mouse clicks, the user's as well. What goes into a password field, a frame or an element of the page with a name of its own is never shown, because there the kind of field cannot be recognized for sure. Frame rate (30 or 60) and displays apply to the computer the browser runs on.
- "Take control" stands in the bar as soon as the group is turned on. As long as you are in control, every tool waits up to a minute and then tells the agent that you are in control.
- Independent here are threads that another agent has started: subagents and workers of a team. They get a browser of their own with an empty, temporary profile. It disappears when the browser stops. The window shows them this browser and says that your sign-ins are missing.
- The switch "Share logins in the browser" on the same page gives them the project's browser too. It is off until you turn it on. That is the explicit approval from Plan 7.7.

## Open

- Nothing from Plan 7.7.
