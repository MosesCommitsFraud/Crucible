# Chat

## Composer

`Enter` sends, `Shift+Enter` starts a new line. You can change this under Settings › Chat.

| Character | Opens |
|---|---|
| `@` | files of the project |
| `$` | skills |
| `/` | commands |
| `#` | pull requests and issues |

These commands come from Crucible. The agent adds its own. `/goal`, `/fork` and `/undo` only work with agents that can do that, such as Claude Code and Codex.

| Command | What it does |
|---|---|
| `/model`, `/effort`, `/permissions` | change the model, effort and permissions |
| `/goal` | set a goal the agent works on until it is reached |
| `/side` | ask a side question without disturbing the thread |
| `/fork` | branch off a new thread from the last answer |
| `/undo`, `/redo` | take back the last message and restore it |
| `/compact` | summarize the conversation and free up context |
| `/clear` | start a new session, the history stays visible |
| `/worktree` | move the thread between the project folder and its own worktree |
| `/secret` | hand over a key that does not appear in the chat |

Drag pictures and files into the composer, or attach them with the paper clip. `Ctrl+S` puts a draft aside.

### Drag into the message

You can also drag in what Crucible shows: links, files, threads, subagents, pictures, pull requests and issues. The message then names them, so that the agent knows what you mean. Files, threads and tools each have their own color there.

### Point at something

Open a picture, a PDF or a page of HTML and press the button with the dashed square, or `P` in an enlarged picture. Draw a box and say what you mean. Your words go into the message together with the place.

## Model and effort

![The model picker above the composer](../images/models.webp)

You can change both in the middle of a thread. If a model has a limit, the list shows how much of it is left.

## Permissions

| Level | What the agent may do without asking |
|---|---|
| **Read only** | only read, and nothing else. Not every agent has this level. |
| **Supervised** | only read. It asks before commands and changes. |
| **Auto-accept edits** | change files. It asks before everything else. |
| **Auto** | routine work. The agent decides what that includes, and not every agent supports it. |
| **Full access** | everything your user may do. |

Use full access only where a mistake does no harm.

## Approvals and questions

![An agent asks whether it may run a migration](../images/approval.webp)

When an agent needs you, a card opens above the composer. `Ctrl+Enter` approves, `Ctrl+Shift+Backspace` declines. If you write a message instead, you decline and tell the agent what to do in one step.

![A question with three answers to choose from](../images/question.webp)

For questions, choose an answer or write your own.

## While the agent is working

A new message redirects the agent as soon as its current step is done. With an agent that cannot do that, it waits in the queue. `Ctrl+Enter` puts the message in the queue instead. Settings › Chat sets which of the two is the default. `Esc` stops the agent while the composer is empty.

Moving dots show that work is going on, and how they move says what is being done, such as thinking, reading or changing something. Once the agent is done, only its answer stays open. What it said and did on the way is folded behind "Worked for".

## Subagents

![Subagents beside the chat, one of them waiting for an approval](../images/subagents.webp)

An agent can hand parts of its work to others, even to another provider. They appear to the right of the chat. Click the title of a running one, in the details or above the composer, to see everything it does. When one of them needs an approval, you answer right in the thread above it.

With **Team**, the agent hands out work by itself. "Frugal", "Balanced" and "Thorough" set how strong the workers' models are. Create your own mixes under Settings › Team templates.

## Voice input

![A running recording, shown as a wave of dots in the composer](../images/dictation.webp)

The microphone next to the send button, or `Ctrl+Shift+D`, starts and ends a recording. While you speak, a wave at the lower edge of the message follows your voice, and your words come out of it. They get more exact as you go on. You can edit them at any time: what you change stays as it is. `Esc` discards the recording and takes its words out again. From ten seconds on, Crucible asks first. Your speech is turned into text on your computer and never leaves it.

The first time, Crucible downloads a speech model for this (2.4 GB). It understands 14 languages. Voice input does not work on Windows with an ARM processor yet.
