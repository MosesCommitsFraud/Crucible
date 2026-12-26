# Terminal, files and browser

To the right of the chat is a panel with tabs. `Ctrl+Alt+B` shows and hides it, `Ctrl+T` opens a new tab.

## Terminal

![A terminal below the chat with running tests](../images/terminal.webp)

`Ctrl+J` opens the terminal below the chat, in the folder of the thread. Inside it, `Ctrl+N` opens another one and `Ctrl+D` splits it. Programs keep running when you close the window.

## Files

![The file tree and an open file](../images/files.webp)

| Shortcut | What it does |
|---|---|
| `Ctrl+E` | show and hide files |
| `Ctrl+P` | go to a file |
| `Ctrl+Shift+F` | search in all files |
| `Ctrl+O` | open the folder in your editor |

You can edit files here too. Markdown, pictures, PDFs, tables, notebooks and videos have a preview.

A link in the chat may also lead to a file outside the project. A click shows it read only, with buttons for your editor and its folder. This works for threads on this computer. From another computer, Crucible only gets files of the project.

## Browser

![A local web page beside the chat](../images/browser.webp)

`Ctrl+Shift+J` opens the browser. It runs where the agent works, so `localhost` always means the right computer. Each project has its own profile, and your sign-ins do not mix.

Crucible uses an installed Chrome, Chromium or Edge. If there is none, the tab offers to download its own copy.

Agents may only use the browser after you allow it under Settings › Browser. They then work with your sign-ins in that project. **Take control** pauses them while you click yourself.

## Thread details

The card at the top right of the chat shows the computer, branch, changes, actions, context and limits. Right-click it to choose what it shows.

## Command palette

![The command palette with actions and shortcuts](../images/commands.webp)

`Ctrl+K` finds commands, projects and threads.

## MCP servers and tools

Under Settings › Tools you add MCP servers that every agent gets. You can take over servers from your agents' own configuration.

You also set there what agents may do through Crucible itself, such as start threads or change issues. Sensitive groups are off until you turn them on.
