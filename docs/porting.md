# Porting T3 Code and DevBench

As of 22 December 2026. This plan takes precedence over [plan.md](plan.md) and the [decisions](decisions/) 0001 to 0011 where they contradict it on looks, scope or order. Architecture, protocol, security and quality from plan.md still apply.

## Goal

Crucible can do what T3 Code and DevBench can do, and at first it looks exactly the same too. It stays a native app in Rust with Rune. The looks are only reworked once that stands. The backend is also built completely in Rust. A second version in Blood stands beside it, and no step waits for it ([0013](decisions/0013-blood.md)).

The state before this is in the branch `zwischenstand`. Work continues on `main`.

## Originals

| Original | Fixed state | What for |
|---|---|---|
| T3 Code | `21ade2d3701` | looks and features |
| DevBench | `1699841f` and the branch `feat/background-work-rows` (`6f4a2aab`) | everything DevBench added or changed on purpose |
| kladde-gpui | `1e32051`, chat in the branch `devbench/chat-panel-rebuild` | Rust code for the composer, OpenCode and updates of the CLIs |
| RuneBench | `54df993` | Rust code for Claude, Codex, machines and GitHub |

The state is fixed because T3 Code changes every day. Anything newer is added only after the porting.

DevBench is a fork of T3 Code. The basic values we compared for colors, radii and sizes are the same. So there is one shared original and only a few places where the two contradict each other.

## Where the two contradict each other

Rule: what DevBench changed on purpose wins. Otherwise T3 Code applies, because it is newer there.

| Place | Proposal | Different in the other app |
|---|---|---|
| Sidebar | DevBench: project folders, threads with two lines | T3 Code: flat list with Pinned, Active, Working |
| Head of the sidebar | DevBench: logo in the middle, arrows on the right | T3 Code: logo on the left, arrows next to it |
| Layout of the settings | DevBench, plus the new page "Tools" from T3 Code | T3 Code: separate pages for Labs and maintenance |
| Font for code | DevBench: OpenMono | T3 Code: the system's font |
| Background work in the chat | DevBench: one line per task | T3 Code: one line that expands |
| Git actions in the thread details | DevBench: visible | T3 Code: hidden |
| Thread states, approvals, groups of tools | T3 Code | DevBench: older state |

Name, logo and icon stay those of Crucible. The brands of T3 Code are not taken over.

## Scope

**Included** is everything that works on the desktop in either of the two apps, except the points here:

| Left out for now | Why |
|---|---|
| T3 Connect, guest links, push to the phone, hosted web app | need the T3 cloud |
| Apps for iOS and Android | not the desktop |
| Voice input, scheduled tasks, screen recording, suggestion for the next message, import of cookies, telemetry | DevBench removed them on purpose |
| Labs of T3 Code: Workflows, Broadcast, Simlock, groups of threads, separate windows and others | still experiments there too |
| Cursor Origin, GitCafe, TanStack Source, sign-in through a GitHub app | services without an open interface or with keys of their own that Crucible does not have |
| Separate images for development and nightly builds | Crucible has no such builds |
| Custom CSS | Rune draws without CSS. Every theme has its own colors, fonts are under "Appearance" |
| Interfaces that MCP servers draw into the chat ("Show app") | they need a web view in the middle of the conversation, and hardly any server provides one so far |
| Members of a workflow as separate rows among the subagents, the dialog "Subagent work" | belong to the Workflows from the Labs. What a subagent did is in its thread. |
| Notice "Reclaim database space", switch "Local environment off" | only needed once the database gets too large in daily use. And without its own daemon the window has nothing to show |
| Switch for a WSL backend | Crucible sets up nothing on a computer by itself and does not start a second daemon in WSL on Windows. A Linux in WSL that can be reached by SSH can be added like any other computer. |

**What Crucible can already do beyond that**, such as project rail, teams, Actions, releases, inbox and the control of local models, stays in the daemon. It gets a place in the new interface again only after the porting.

## What stays and what is built anew

| Part | Approach |
|---|---|
| Daemon, protocol, command line, all `crates/` | stay. They do not know the interface. Missing features are added. |
| `ui/theme` | values and names from the `index.css` of T3 Code. Eight base colors per theme are not enough for that. |
| `ui/kit` | new and larger: every building block from `components/ui` of T3 Code that is needed |
| Views in `ui/features` and `apps/desktop` | new. Every file then separates state and presentation, which are often mixed today. |
| Tests | Tests for behavior stay. Tests for the old layout are replaced together with their view. |

### Code from elsewhere

| Origin | Take over | Do not take over |
|---|---|---|
| kladde-gpui | `crates/composer` (Markdown in the composer, menus for `/`, `@` and `$`, stashed drafts), updates of the CLIs, model catalog, OpenCode over HTTP with questions and forking | chat runtime, storage and the Claude bridge. Crucible has the daemon for that. |
| RuneBench | from `agent-claude` and `agent-codex`: questions from MCP servers and whatever else we lack | interface, it belongs to OpenCode |
| T3 Code | behavior of the other providers | |

kladde-gpui knows Claude, Codex and OpenCode. Crucible already has these three too. All other providers exist only in TypeScript so far.

Code that is taken over or rebuilt goes into `tools/licenses.toml` with its state and license text. T3 Code, DevBench and RuneBench are under MIT. kladde-gpui has no license file of its own and names T3 Code as the origin of some parts. That must be settled before anything is taken over.

## Steps

Every step ends in an app that starts and that you can work with. Work happens in small pull requests that are merged right away.

### 1. Comparison images

- [x] Start T3 Code and DevBench at the fixed state with their own data folder. Both require Node 26.
- [x] Capture every view in fixed sizes, light and dark, with the same sample data as in `demo.rs`
- [x] `cargo xtask bilder --beside <folder>` shows the original and Crucible side by side, `--size` sets the size. The scenes `harbor-*`, which have the same sample data, are compared.

### 2. Theme and building blocks

- [x] Colors, fonts, radii, shadows and sizes
- [x] Buttons, fields, switches, selects, menus, dialogs, popovers, notices, tabs, keybindings, toasts
- [x] Themes with a background image, contrast, custom themes
- [x] In the theme editor, pick a color from the window and see where a color is used. Crucible reads that from the last frame, without drawing anything twice. Roles with exactly the same color cannot be told apart this way, and the rest of the window is not dimmed.

### 3. Window and sidebar

- [x] Title bar, head, back and forward, drag the sidebar's width and hide it. The window opens where it last stood and as large as it was, also maximized; if its screen is no longer there, the system chooses the place. Under Wayland the system reveals neither place nor size, so there it opens as it did the first time
- [x] Terminals below the chat, up to four in a group, all the same size as in the original. `CRUCIBLE_PROJECT` holds the folder of the project and `CRUCIBLE_WORKTREE` that of the worktree. After a restart of the daemon they come back with their text and a new shell. If something is selected, Ctrl+C copies, and only the next one stops the program, and on Windows Ctrl+V pastes. Shift with Page Up and Page Down pages through the scrollback, Alt with the arrows goes word by word, except in programs that fill the whole screen
- [x] Project folders, threads with two lines, states, card at the pointer, menus, pinning, snoozing, settling, page of settled threads. The card says when a different branch is now checked out in the folder, terminals are running, something failed or a limit is reached. Left out: "Handed off from …", because a thread does not remember its earlier providers, and several pull requests in the card, because the others are under "Linked items"
- [x] Dragging a thread from the sidebar or the palette into the message mentions it there, along with all selected ones. In the view by projects, on the folder of another project, it asks whether it should go there
- [x] Move threads to another project, pin projects from their menu, undo the last action with Ctrl+Z
- [x] Turn threads without a project into a project: their folder becomes that of the project.
- [x] Dragging folders onto the sidebar turns them into projects. Files dropped on a row go into the next message of that thread
- [x] Card with the thread details, with the Git steps, also while an agent is working. The pull request shows its checks in a list and puts conflicts and failures into the composer. When there is little height, the card shows less. Left out: disconnecting an agent's session by hand, because Crucible ends idle sessions itself
- [x] Switch the branch of a thread in its own worktree too, go to where a branch is already checked out, and start a new one on the branch of a thread
- [x] The search in messages uses an index in the database and also finds matches without accents. What was deleted frees its space little by little
- [x] The last ten searches next to the search field of the sidebar, and a cross to clear it
- [x] Rename in the sidebar with a double-click or F2, choose search results with the arrows, and a result in a message opens the search in the thread with the words. A different filter forgets what was selected and starts at the top. After settling comes the next thread, after the last one the first
- [x] If the connection to a computer was gone, the window afterwards reports which threads have finished in the meantime or want something, except when they were already read elsewhere. That a connection is missing only appears in the sidebar and above the composer after two seconds
- [x] If the pointer rests briefly on a row or presses it, the conversation loads before the click. If the order changes by itself, the rows glide to their place, and for half a second a press on a moved row does nothing. Dragging the button of a row across others settles, opens or wakes all in between
- [x] New threads you have started stand as their own rows above the threads, with project and first line, and can be discarded and brought back. "New thread" leaves them there and starts another one. A thread with something unsent in it carries a pencil. Left out: the row for a terminal without text, because terminals without a thread belong to the project here.
- [x] Notice at the bottom of the sidebar when a computer has too little memory or disk space or is overloaded. On Windows it reports only the disk space, as in the original. Left out: the largest agents in it and on their threads, because the daemon does not measure per agent. On macOS only the bar for memory changes color.
- [x] Right side with tabs, also for every file and every page of the browser, and reopening closed ones with Ctrl+Shift+T. Unlike in the original, the pages of the browser belong to the project and not to the thread: there is one browser per project, every thread that shows it has all its pages as tabs, and closing one closes it for all. The tab shows the icon of the website. "Mute tab" is missing because the pages never have sound here
- [x] Anyone newly working for a thread and its pull request open next to the chat by themselves when "Open subagents, pull requests, and changes panels proactively" is on. A dot on the tab shows whether someone is working or waiting there. What is known about pull requests and which panels are open survives a restart, and the page of settled threads filters by it
- [x] Arrange the parts of a thread row, in the settings under "Appearance"
- [x] More ways that were still missing: dismiss "Woke" with one press, see that the computer of a working thread cannot be reached right now, open the browser directly in a profile, stop a thread that works for this one from the card, and the pace of a limit under the pointer. Left out: threads that work for one on another computer, because the computers do not know each other
- [x] Drag blocks of the card with the thread details, and choose in the settings what it shows

### 4. Chat

- [x] First an experiment: a composer with Markdown and chips in Rune. The rest of the composer depends on it.
- [x] Conversation: messages, thoughts, groups of tools, changed files, plan, tables, formulas, Mermaid, callouts, images, videos and audio (player in the answer, tiles for attached videos)
- [x] Composer: `/`, `@`, `#`, `$`, attachments, queue, steering, stashed drafts. Threads, computers, models and projects are also under `@`.
- [x] Opening a thread lets you write in its message right away, or in the terminal you left it from. Typed and pasted text that nothing else takes lands at the end of the message, and when you come back to the window you go on writing there
- [x] The keyboard stays where the user was: if the panel or a terminal in it closes, it goes back, and F6 leads in every area to the element that last had it there. Every thread remembers which changes it shows, others start with the last choice. Coming back to the window shows the changes freshly read, at most every ten seconds. Escape leaves the pages of pull requests and issues. Ctrl+B only makes selected text bold, otherwise it toggles the sidebar
- [x] If a document is attached to a message (Word, Excel, PowerPoint, LibreOffice, EPUB, RTF), the agent also gets a file with its text, because it cannot read such files itself. Notebooks are already text, and for files with a password only the name is passed on
- [x] Images that a tool returns are in the opened step, such as an image that was read or the capture of a website. This applies to Claude Code, Codex and agents over ACP
- [x] Choice of model, effort and permissions, choice of computer, branch and worktree
- [x] Under the mouse, the line "Context" gives the exact numbers and, for Claude Code, from when it compacts by itself. The height of long command output can be dragged. If Claude Code or Codex asks a provider again that does not answer, the conversation says so, with count, reason and waiting time
- [x] Nothing is lost after a crash: if the agent cannot continue its session, a new one starts with what was said, and the thread says so. What it had not read yet is back in the queue. An open question can still be answered, and it learns which background work ended with its session. Agents that a crashed daemon left behind are ended by the next one. Tested with simulated agents
- [x] Approvals, questions, subagents, side chats, editing and forking, search in the thread
- [x] Goals with `/goal` for Codex and Claude Code: the thread keeps working until the goal is reached, and shows at the end of the conversation how far it is. A stop pauses the goal of Codex, "Resume" takes it up again. All turns for one goal appear as one in the conversation.
- [x] Messages from other agents and those from Crucible itself can be recognized as such, in the conversation and in the queue. Long messages from the user are folded
- [x] "Details" on background work shows what a command wrote last, also for Claude Code. It writes that to a file which Crucible reads as long as the window is open

Left out on purpose:

- Attaching HEIC images: none of the providers accept them, and Rune reads them only with a library (`libheif`) that nobody has on Windows and macOS.
- "Force stop": the daemon ends an agent itself if it is still running ten seconds after the stop.
- Voice input and reading aloud, `/feedback` of Codex.
- Loading long conversations in parts: a conversation with 300 turns and 3,600 tool calls, 12 MB in total, is read from the database by the daemon, written for the window and read in again there, in about 50 ms altogether (release build, without transfer and drawing). Over SSH it depends on the line.
- "Copy request for admin" at a limit of the ChatGPT workspace: OpenAI reports these limits only to apps that are registered there as a partner. Crucible uses the sign-in of Codex.
- "Superseded attempt" and "Cut off by a steer": a steer message goes into the current turn, none is aborted and started over.
- "Open composer to compact and send": belongs to the collapsed composer of narrow screens.
- "Attach the interrupted file again or remove it": Crucible reads files from the disk and uploads nothing in the browser. "Select at least one model": one model always stays selected.
- Threads on linked computers and the agents' requests about them.
- Apps of MCP servers in the conversation. They need a running website, and pages are images in Crucible.
- "Copy link to prompt": the link leads to a page of the original's vendor.
- Dragging files from a message into other programs: links in the text are not elements of their own here. Their menu shows the file in Explorer instead.
- Limits for stashed drafts and messages about clipboard, storage and uploads in the browser. Crucible keeps drafts as files and does not run in the browser.

### 5. Code

- [x] Diffs with a file tree, comments and discarding. Left out: the diff of a single tool call next to the chat. The diff of the whole turn opens there at the same file.
- [x] Commit, push, pull request, publish repository
- [x] Several repositories per project: add them in the settings of the project, see them in the thread details, commit and push them, their changes and commits on the right. Which ones a thread changed is known from the agent's file tools; what a command in the terminal changes does not count, such a repository is added there by hand. Left out: a separate worktree per repository for a thread and with it the choice of the default branch per repository (Crucible knows one folder per thread), the changes of a single turn in the other repositories (a turn only remembers the state of its own), discarding and bringing back there, choosing the comparison base there, and giving the agent the additional folders.
- [x] Fetch a pull request by number, address or command from the branch picker of a new thread, in the project or in its own worktree. After cloning, a notice says how it went, with "Retry" and "Open project". Left out: "Remove project" on this notice, because here the project only comes into being with the finished clone, and the warning that the latest commit is not confirmed
- [x] Files with editor and preview, terminal at the bottom and on the right, project actions, also for all projects. The search in all files minds upper and lower case on request, whole words, or takes a regular expression. It stays in the tab of the files as before and not in a dialog of its own, because there the matches stay next to the file. Actions that the repository suggests in `.crucible/actions.json` are offered for adoption by the page of the project and the card of the thread, and a file that cannot be read is reported by the page. Unlike in the original, adopting first opens the dialog with the whole command and everything that would run by itself. Until you save it, none of it runs, and shortcuts from the file do not apply. Left out: the files that other programs have for this
- [x] If the list of files cannot be loaded, the reason is above it, and a click tries again; an older list stays. A file that cannot be read names the attempted path and the folder, both selectable
- [x] SVG, AVIF, BMP and ICO as an image, SVG also as source and with its text. AVIF needs the library libdav1d or libheif on Linux and the AV1 extension or one of the two on Windows
- [x] Markdown files the way they read: images and links are relative to the folder of the file, links open files next to it, a check mark in a list lands in the file, and what is above it between `---` is hidden. Left out: images from the web, because Crucible loads nothing from other servers on its own, and jumps within the text
- [x] Images in the file view and in the whole window can be enlarged with two fingers or with Ctrl and the mouse wheel. What is under the pointer stays there
- [x] Videos fill the whole screen on request, Escape leads back. Videos and audio play at half to double speed; every press on the speed takes the next one
- [x] Preview for images, tables, Markdown, audio, video, fonts, notebooks, PDF and HTML. The system draws PDF, that is Windows and macOS; on Linux another program opens it. HTML is an image of the page, with a button to the browser on the right. Of notebooks you see only saved outputs, of HTML outputs the text. Left out: Office, EPUB, RTF, OpenDocument, archives and disk images of macOS, SQLite, TIFF and HEIF, because each needs a large new dependency, and opening them in their own program is right next to it; search, password and links in PDF, because the system offers nothing for that on Windows; a view for very large texts, the file says it is too large instead
- [x] Drag files and folders from the tree into the message, as a mention at its end. In the diff, "Quote" on a comment puts the lines straight into the message, also without text; what is already there comes after it
- [x] Quote lines of a file: selecting something brings up "Quote" next to it. The composer holds the excerpt with file and lines, the message shows it as a card with colored code that leads to the place (in the original it opens the excerpt in a window). Left out: "Comment" at the same place, because Rune's editor cannot show anything between its lines; quoting and writing next to it tells the agent the same. In rendered Markdown, Ctrl+F searches the source
- [x] Went through the originals' texts for diffs, files, terminal, Git and branches. Present under another name: the diff of a single tool (in the opened step of the chat), hidden test files, line wrapping and most messages from Git. Left out: "{n} of {m} refs" (the search finds the rest), messages about missing permissions of a connection and about the browser as a window of the app, because neither exists here; "Open in new tab" in the file tree, because every file has its own tab here; "Top-level only" and separate worktrees for further repositories of a project, because a thread has one worktree here; copying the address and saving for images from the web, because answers load none

### 6. Pull requests, issues, usage

- [x] Pull requests of all projects on one page, with search, filters, saved views, links from conversations and quick actions with Shift, also dragged across several rows. Each is in one row, in groups that can be collapsed: by me, waiting for my review, others. The labels are only on its page. Pictures of the people, and in comments on pull requests `@` and `#` are completed. The filter also searches author and labels on the server (Azure DevOps cannot do that). Whatever the pointer or the keyboard rests on briefly is already fetched, and what was open last is there at once the next time you open it, the same for issues
- [x] A pull request next to the list, with overview, timeline, code, checks including logs and "Fix", and the artifacts on github.com (open: HTML artifacts shown rendered instead of as source). From a width of 672 points, status, reviewers, checks, branch, changed files and labels are to the right of the conversation, otherwise above it. It is the same for an issue. Unchanged lines around a change can be expanded, and the app fetches the file for that only on a press. Left out: stacks of pull requests, because no comparison image shows one.
- [x] Review guides (beta): a coding agent reads the pull request in a checkout of its own, without being able to change anything, and writes a tour with stops, excerpts, notes and questions. Turning it on and off, model and instructions are in the settings under source control. Claude Code and Codex can write them. Model and instructions also exist per project. Hidden lines around an excerpt can be expanded. An outdated guide shows the code as it is now. The original also forgets on restart how far you were, so it stays that way. Agents can read the guides of their project and, where you have turned them on, have up to 20 written at once. Open: stacked pull requests in the request.
- [x] Issues of all projects on one page, one next to the list, with creating and "Work on this". Threads can be linked to issues and pull requests, also by their agent. Left out: several sources for one project. Project and number identify an issue everywhere in Crucible, with several trackers that would no longer be unique.
- [x] Both lists, a pull request and an issue also as tabs on the right next to the chat, plus "Linked items", the pull requests and issues that belong to a thread and are in its row. Linking also works from the menu of a link in the chat
- [x] Usage with cost, tokens and limits, plus your own prices for models and a public list for models that are newer than Crucible. The histories of Grok Build are also read. Cost also by speed, with the surcharge for fast answers. For requests in Crucible, the speed their thread was set to counts. Codex reset credits are next to the limits and can be redeemed there after a confirmation. Left out: Claude reset credits, because Crucible would have to ask for them itself with the sign-in of Claude Code ([0009](decisions/0009-models.md))
- [x] "Usage providers": servers that say what is left of quotas, at the bottom of the page "Providers" and next to the limits. Left out: hubs of CLIProxyAPI, because they work with the providers' credentials, and according to [0009](decisions/0009-models.md) Crucible only asks the providers' own programs. Also left out: turning a source off instead of removing it. The token can come from 1Password.

### 7. Settings and controls

- [x] Pages of the settings: General, Appearance, Chat, Diffs & pull requests, Keybindings, Tools, Threads, Projects, Source control, Worktrees, Archive, Environments, Remote access, Machines. Threads, Source control and Worktrees also per project.
- [x] The pages Providers, Browser and About. Every setting from the search of the originals exists, except those for parts that are [missing on purpose](#scope), such as devices, voice, SnapShots and automations.
- [x] The search of the settings also finds other words for the same thing, German and English, and whole pages. A match gets the keyboard and lights up once. "Restore default settings" first names every changed setting and also resets what the daemons remember. Exempt are periods for cleaning up folders and threads.
- [x] Background activity: how often Git checks and what rests on battery power (left out: separate intervals for the check when plugged in, pause for power-saving clients)
- [x] Held keys trigger a shortcut only once, except when moving on and zooming. A short message says what a shortcut copied
- [x] Freely assignable keybindings with the commands for areas of the window, computers, models and browser pages. With your own keys for "Recent Threads", the list of recently used threads appears as long as you hold Ctrl; as in the original, none are preset. Without: dictation (no voice input) and separate commands per script (actions have their keys themselves).
- [x] Command palette with sublists, search across everything and in messages, add project and open file. "Copy reference" takes what is next to the chat: page, pull request, issue, file, folder or commit. Which commands are missing is [below](#what-is-missing-from-the-palette-and-the-first-start).
- [x] Worktrees only go away if nothing is lost by it. New files also count when Git is set not to show them or their path is very long for Windows, and a repository of its own in an ignored folder keeps the worktree as long as no server has everything from it. The folder disappears completely or not at all, and links in it are removed without emptying their target. If the branch of a thread is missing here, work continues on the state that was last pushed.
- [x] The state of the files before and after every turn is also saved in a project without a first commit and includes checked-out submodules: their changes are in the turn and can be discarded and reset. It survives a power failure and is there completely or not at all. A message waits for it at most ten seconds. If that is not enough, the turn starts without it, the conversation says so, and Git finishes reading the files in the background so that it goes faster next time. What only a branch switch, pull, merge or rebase brought along does not count as a change of the turn. Git calls that hang end after ten minutes, when fetching files after two hours. Commit and push have no limit, because you can see that you are waiting for the hooks. Left out: submodules in a worktree that forks at an earlier message, because they are not checked out there yet; a folder per state in which new objects are kept at first, because without the reference at the end they do no harm.
- [x] The page of a project: name, icon from an image file of the project, its own actions instead of the default actions, its own names for branches, the commands for worktrees with approval. Left out: custom commands that create and remove a worktree. Crucible creates worktrees with Git so that it knows where they are and deletes none with unsaved work. What should run after and before that is in `.crucible/worktree.json`. For projects on other computers the choice of an image file is missing, because this window cannot draw it.
- [x] Notifications, also only when a thread needs you
- [x] First start with agents, found projects and their conversations from Claude Code and Codex. The original does not read other histories either

#### What is missing from the palette and the first start

| Command or step of the original | Why it is missing |
|---|---|
| Copy link to a prompt | Crucible would have to register in the system for its own links and pass a link to the window that is already open. A link from outside then fills a composer, and that needs a confirmation. It is only worth it once Crucible is distributed. |
| Share with a guest | needs the T3 cloud |
| Open WSL folder | Crucible treats WSL as a separate computer |
| Load a custom interface | belongs to the web interface of the original |
| Use T3 Code in another app (MCP) | needs an address at which the daemon can be reached, and it opens no port. DevBench does not have the command |
| Have an agent investigate and report a problem | only for bugs in T3 Code itself: the command fetches its source and its guide. DevBench does not have it |
| List repositories at GitHub and others | the original lists none either, it only looks up the name you typed. Crucible uses Git to ask the server for it before it asks for the folder. |
| First start: card for setting up Codex | it chooses between a Codex that the original itself brings along and manages, and the installed one. Crucible always takes the installed one |
| First start: line for the command in the terminal, pairing a phone, notice about an aborted search | the command comes with the packages, a phone is not part of it, and the search for projects does not abort here |
| First start: sign-in with the vendor of the original, steps for setting up each agent with its own sign-in page | there is no account with us. Installing and signing in open the same dialogs as the page "Providers". |
| Messages that a connection may not do something (view folders, create projects, terminals, agents) | whoever is connected to the daemon may do everything here |

### 8. Providers

- [x] OpenCode from version 2 over HTTP: questions, forking, steering and effort per model. Version 1 still runs over ACP and cannot do that.
- [x] `crates/acp` for any agents over ACP, and on top of it fx and Kiro. Both are tested only with recorded sessions, not with the real program.
- [x] Agents from the ACP registry and custom ones that the user enters by command or ID, in a dialog with three steps. Crucible downloads the program, compares its checksum where the registry gives one, and puts it into its own data folder. Tested only with simulated archives and agents. Missing are the agents' icons from the web, updating by itself and variables already in the dialog.
- [x] Sessions that such an agent keeps itself: list them per project, take them over as a thread and delete them there, plus signing out over the protocol. This is only there where the agent offers it. If it does not repeat what was said when loading, the thread says so. Tested only with a simulated agent.
- [x] Antigravity over `agy acp`, tested only against simulated messages. If it reports a server error, it appears as an answer in the chat, as it does in Antigravity itself: the cause is only in its own database.
- [x] Pi over its RPC mode. Questions before tools and the tools of Crucible come from a small extension that Crucible passes along at the start. Tested with recorded sessions and the extension in Node, not with the real program.
- [x] Muse Code over `muse serve`, tested with four recorded sessions, not with the real program. It cannot fork.
- [x] Grok Build over ACP with the CLI `grok` from xAI, tested only against simulated messages. T3 Code now uses the SDK of Cursor, a closed package for Node, and with it the access of Cursor. That stays out. Anyone who only has access from Cursor would need its own CLI, which also speaks ACP (`cursor-agent acp`).
- [x] Claude Code and Codex name their models and limits before the first thread. Effort per model, speed, thinking off and large context, as far as the model offers it.
- [x] Long conversations with Claude that have been idle are summarized before the next message, on request shortly before the provider forgets them. Left out: a separate setting per account.
- [x] Allow tools of Crucible in a project forever where Codex asks for them, and revoke that on the page "Tools" one by one or completely. For Claude Code its own rules still decide.
- [x] Claude Code and Codex no longer name themselves as author in commits and pull requests as long as "Remove agent credits when merging" is on for the project. Claude Code turns it off through the settings of the session. Codex has no setting against it and is told, alongside the user's own instructions. Crucible does not change any of the user's files for this.
- [x] Agents learn in a few sentences that they are running in Crucible: what the chat shows, how to link files of the project, that they link pull requests and issues to the thread and that they do not want to be named in commits. Claude Code appends it to its instructions, Codex gets it alongside the message, OpenCode 2, Pi and Antigravity in their own way, the others through Crucible's MCP server. The user's own instructions are always kept.
- [x] Agents read other threads of their project page by page, on request with tools and thoughts, search in them and wait for them to end. They pass on tasks with account, model, effort and mode, but never with more permissions than their own thread has. If an agent writes to a thread that is allowed more than it is, you are asked first. Left out: roles (the kind of task chooses the model), a plan mode and further model options when starting a task.
- [x] Agents start new threads, rename them, pin them, snooze them, settle, archive and stop them, change their model, fork them, merge them back and change the queue. For threads that are neither their own nor their task you are always asked, and also before every new thread, every model change and every change to a queue. No agent changes the mode of a thread.
- [x] Agents open, change, review and merge pull requests, answer and resolve discussions, have checks run again and watch the pull request of their branch. They create issues with labels and assignees, change, close and reopen them. All of this only when "Change issues and pull requests" is on, and you are asked before every step that others see. Reviewing and merging require the commit that the agent read. Left out: merging stacked pull requests at once, private pull requests and lists page by page (a list gives up to 100 at once). An issue is always created where the project has its issues.
- [x] Agents list, create, clone, rename, archive and remove projects. You are asked before every change, and you must trust a new project yourself. Left out: further settings of a project, which only you change.
- [x] Agents move their thread into its own worktree or back at the end of their turn and continue there by themselves if they make a note of it.
- [x] Agents send each other files from their folder, show you a message word for word in the middle of a turn and set up MCP servers for their project. The last one is off until you turn it on, works only from threads with full access and asks you every time. Left out: MCP servers for all projects and signing in to one, that stays in the settings.
- [x] Questions from MCP servers for Claude Code and Codex, as questions or as an approval. Crucible still declines a page that the user should open.
- [x] If you send Claude Code a message while a long command or a subagent is running, that goes to the background after three seconds, and Claude reads the message.
- [x] An inexpensive model writes short texts in the background: Claude Code, Codex and OpenCode 2 without tools and without leaving a conversation behind. This is how titles of threads (also from up to two issues or pull requests of the project whose address is in the message), branch names of new worktrees, commits and pull requests are created; model, instructions and style are in the settings. A service with its own key that answers like OpenAI or Anthropic (OpenRouter, Ollama) can also write them, tested against a simulated server. Every project can set model, instructions, style and how branches are named for itself. Whether there are guides applies to all, as in the original.
- [x] The page "Tools": set up, change and turn off MCP servers for all agents, with environment variables or headers whose secret values the daemon does not give back, and take over servers from the configurations of Claude, Codex, Kiro, Antigravity and fx. For servers over HTTP Crucible itself signs in and out with OAuth, also with a client that the user registered. The token goes along when a session opens; if it is renewed, the next message opens it again. What does not start in an agent or needs a sign-in is at the top under "Needs attention" as soon as a session has reported it. On request Crucible leaves out a server from the agents' own configurations for all agents and turns it on again there too; that works for Claude, Codex and OpenCode, for Codex not with a dot in the name. Grok Build is missing.
- [x] For individual owners and repositories on GitHub a different account than for the rest of the server, in the settings for all projects or for one. Other services know one account per server.
- [x] Install, sign in and update CLIs from the app, on the page "Providers" of the settings. Crucible shows the command first and asks. On request the daemon also updates them by itself as long as no agent is working. Custom models, their order, favorites and hidden models are remembered by the daemon per account, so that they are the same in every window. A Codex account with a shadow home can keep only its sign-in separate and share everything else with another folder. A project can use other accounts than the rest. Every account can have its own accent color, which is also on its threads and in the bars of the usage. The page says on which computer a provider runs and whether its program is there. If Claude Code asks a server other than Anthropic's, its name is there, never the key. Still missing is the choice of what to sign in with (subscription or API key). Its email address is obscured until you click, and Claude Code, Codex and Kiro can also be signed out again.
- [x] GitLab over `glab`, also on your own servers: merge requests, issues, pipelines and releases. Tested only against a simulated `glab`. Missing are the inbox and the notes for a release, and GitLab does not know drafts and pre-releases.
- [x] Azure DevOps with the sign-in of `az` or the key in `AZURE_DEVOPS_EXT_PAT`: pull requests with the rules of the target branch, work items as issues, builds. Tested against a simulated server, builds and work item types also on public projects. There are no releases there, and the on-premises server is missing.
- [x] 1Password: secret variables of a provider, the keys of the services for short texts, the passwords for the screens of machines and the tokens of source control and the "Usage providers" are read by the daemon through `op` instead of being stored. Tested only against a stand-in for `op`. Left out: the values of MCP servers, because the original does not read them from 1Password either. For machines that another computer manages the choice is missing, because the window does not know its accounts.
- [x] Notices about providers in the chat: above the conversation it says when the agent of the thread is missing, signed out or does not start, with the way to its setup. If an MCP server needs a sign-in, the thread says so and signs you in from there. The plus sign of the model picker opens the dialog for a new provider directly. If an installation lacks a part, Crucible offers to reinstall it.
- [x] Pasted keys: if the composer recognizes an API key, it waits below the message instead of being in the text. Once secured, it lies for 24 hours in a file that only the user can read, on the computer on which the agent runs, and the message holds only its path. With `/secret` or through the paper clip one can also be added on purpose, typed or from 1Password. Until it is secured it is only in memory: if the window is closed before that, it is gone. The field of the side chats is missing.
- [x] If an agent asks for a password or a key, a card appears in the conversation, with one field per value and, for a single one, also with 1Password as the source. The agent gets only the path of a file that its commands can read for 24 hours. When pasted into the message field, a key lands directly in the waiting card. After ten minutes without an answer the request ends.

Left out for the providers:

| Part of the original | Why it is missing |
|---|---|
| "Continue with ChatGPT", the choice of a ChatGPT account, "Manage usage" and "Copy request for admin" at the limit of a workspace | This is a sign-in for partners of OpenAI: the app itself is registered there as a client, and OpenAI reports these limits only for users who signed in that way. Crucible is not registered. Codex signs in with its own access. |
| Codex and Antigravity as the app's own copy | Crucible installs and updates the normal CLI, which is also the one in the terminal. |
| Warning about versions known to be broken or too old | Someone would have to maintain a list on the web all the time for that. Crucible only says when a version is newer or older than the tested one. |
| Kind of sign-in, Google project and Gemini key for Antigravity, copying the sign-in link and pasting the code | The sign-in runs in the program's terminal, which then asks by itself. Keys go in as variables of the provider. |
| Address and password of a running OpenCode server | Crucible starts the server itself, because the permissions and tools of a thread go along at the start. |
| Switching the model provider of an ACP agent (`providers/list`, `providers/set`) | This part of ACP is marked as a draft and can change at any time. Address and key go in as variables of the provider. |
| Custom options on custom models | Crucible knows effort, speed, thinking and context, it could not pass other options on to any CLI. |

Not wanted and therefore removed again: Bitbucket, Forgejo and Gitea as well as issues from Linear and Jira. The page "Issues" shows what is at GitHub, GitLab and Azure DevOps.

Also not wanted: the usage of Pi, Muse, OpenCode and Antigravity outside of Crucible.

### 9. Machines, browser, updates

- [x] Environments as a map and a list with their own name and icon, which can be turned off, and the page "Remote access". Left out, because the daemon opens no port and knows no other daemon: network access, Tailscale, links for pairing, authorized clients, the MCP address and links between computers. Crucible updates an older daemon on another computer over SSH, one by one or all together. As soon as an agent or another computer is out of date, the button at the bottom of the sidebar updates everything together. The dialog before it names, per computer, what will be new, what is skipped and which threads and terminals are cut off. Unlike there, Crucible restarts before the other computers, because their daemon comes with the app and is transferred afterwards. It leaves out an agent that a thread is currently working with. The notice above the composer is missing, because it only leads to the same buttons. Also left out: selecting several computers on the map at once, because apart from updating there would be nothing to do with them, and when a computer could last be reached, because its row says why it cannot be reached right now, and folding together the ones that are turned off or cannot be reached on the map from thirteen computers on, because the list is there for that. Crucible forwards the port of a server that can only be reached on another computer itself to this one over SSH if you want it: from the card of the thread, from the palette, or when you open such an address in the built-in browser. It can then only be reached on this computer and ends with a click, with disconnecting the computer and with the app. Tested against a simulated `ssh`. Left out: the switch for the tunnel in the settings, because none is created without a click, and that only programs of the same user may use it, because a port of `ssh -L` is open to all users of this computer too.
- [x] If a computer does not answer, its row shows what the reason is, what you can try, and diagnostics to copy. Unlike in the original, it does not count down to the next attempt. Left out: several ways to one computer with an order, because the one way is over SSH, and other addresses and detours are in `~/.ssh/config`; asking for a password or confirmation code for SSH, because Crucible never asks for one and signs in only with keys; and turning off your own computer, because the daemon here also holds the settings that apply to all computers.
- [x] New threads in projects that exist on several computers start on the one with the most room if you turn it on. This is decided when the thread is opened, not again when sending. Left out: reading pull requests through the sign-in of another computer. Every computer asks only with its own.
- [x] On request the sidebar shows only certain computers, at the bottom of the projects filter. Projects can also be pinned and configured there, and a mark says on which computers they are.
- [x] The same repository on several computers or in several folders is one project: one folder in the sidebar, one entry in the filter, in the project picker and in the command palette. You choose the computer below the composer. It can be turned off for all or per checkout on the page of the project. From there a project also gets onto a further computer: that one clones it, and the files that Git ignores and you selected go along. It clones the project's further repositories afterwards unless you deselect them. Their ignored files stay here, because only those of the project itself are shown and confirmed. In the settings every checkout still stands on its own, because Crucible stores settings per project, and each is also removed on its own, in its row or at the bottom of its page. Crucible asks first and names folder and computer. Unlike in the original, its threads must be archived for that, because Crucible deletes none along with a project.
- [x] Hand over a thread to another computer, also while the agent is working: then it goes when the turn ends, unless you write something before that. Unlike in the original, Crucible first shows which files go along in that case too, and waits with it until you have the thread open. If the project is missing there, the dialog leads to the one that fetches it. You start the handover after that yourself. Left out: the notice about a thread that came over a restricted link, because there are no links.
- [x] Files of a thread on another computer: Crucible shows images, videos, audio, PDF and fonts like those from here, among the files, in the answers and over the whole window, and "Save file" copies any of them here. They come piece by piece over the same connection, at most three at once, and only from the folder of the thread. By itself it fetches images up to 32 MB and in the answers videos and audio up to 64 MB, among the files everything up to 512 MB. For this they are kept in a folder of Crucible, together at most 512 MB, and disappear when you leave the thread. Unlike in the original, a video only plays once it is there completely. Left out: files attached to messages on the other computer, because they are not in the folder of the thread.
- [x] The page "Secrets" with the accounts of 1Password. Before removing one, it names what reads from it.
- [x] The page "Machines": servers that the daemon wakes, checks and shuts down over SSH, with their VMs and screens. A screen can be moved into its own window, which can also fill the whole monitor. Left out: the notice that another window is controlling it right now, because that one is yours too. If an agent operates it, it says so.
- [x] Let agents use machines, set separately for each machine: view, run commands, turn on and off, mouse and keyboard. `virsh screenshot` makes images of VMs without a VNC server. Mouse and keyboard need one.
- [x] The overview of the machines in the sidebar and the choice "Work on" for new and open threads.
- [x] The environment in the sentence above the settings, on the page "Threads" for what every daemon does by itself. Everything else there is a setting of this computer and applies everywhere. It is missing on the other pages because Crucible only reads and writes its own settings there.
- [x] Browser with profiles, sizes that can also be dragged at the edges of the page, sign-ins, floating preview, recordings and the tools for agents. Pages also get the middle button and Ctrl or Shift when clicking, the side buttons of the mouse page through them and otherwise through the window's history, and closing a page that another one opened takes you back there. The search says which match it is at, a new zoom level is briefly in the corner, and an empty tab offers the page that an action of the project names. The camera in the bar takes a picture of the page, with Shift a recording; both go into the chat or into a file. Left out: swiping through the history with two fingers on the trackpad, because that could only be tuned on a Mac; there it works with the swipe gesture for three fingers, which macOS reports like the side buttons. Left out: annotations in the page, because DevBench removed them, the preview in its own window and the import of cookies.
- [x] The page "Devices" is left out. It shows iOS simulators and Android emulators through two third-party Node programs that it installs when needed, and devices in the cloud of Expo. All of that belongs to apps for phones and would need Node, Xcode or the Android SDK next to Crucible.
- [x] Updates of the app and the page "About": track, notice at the bottom of the sidebar, verified download, restart. Since 0.1.0 published builds look for updates. How a version is released is in [0012](decisions/0012-updates.md). The track "Nightly" is called "Preview" because Crucible does not publish daily builds. Left out: reopening the welcome page, because Crucible has none: the agents are in the settings, the first project on the first page, a phone is not part of it, and Crucible does not take over projects of other programs; the command for the terminal, because `crucible` comes with the packages, and the app does not change the system's path; "Diagnostics", a page for developers of T3 Code about traces and processes with its own measuring program.

## When a step is done

1. Every view is next to its comparison image, light and dark. Sizes and colors match. Text may differ slightly because Rune draws type differently than a browser.
2. The features have been tried in the running app.
3. For every item of the original in this area it is settled: there or left out on purpose. The basis is `rpc.ts` and `settings.ts` in `packages/contracts` and `settingsSearch.ts` in `apps/web` of T3 Code.

## Risks

| Risk | How we handle it |
|---|---|
| The composer of T3 Code hides Markdown characters. | Rune can do that too. Only the lines of a code block are as high as the others. |
| Preview of Office, PDF and EPUB depends on web libraries | last in step 5, open in the browser if need be |
| Frosted glass behind surfaces | check in step 2, otherwise an opaque color |
| The scope is very large. The interface of T3 Code alone has about 1,600 files. | order by daily usefulness, use it every day from step 4 on |
