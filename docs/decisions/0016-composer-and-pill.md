# 0016: Composer and pill

As of 24 December 2026. Reason: From [refurnish](https://github.com/maria-rcks/refurnish) comes what it has changed compared to T3 Code. Colors, project rail and everything we have already deliberately decided stay. Where this document contradicts [0002](0002-views.md), this one applies.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## Composer

**Decided:** The composer is compact as in refurnish.

**Derived:**

- As long as one line is enough, attach, text and send stand side by side, 48 px high. With more text, attachments or secrets, the text has the full width, and below it are attach, the chips and send.
- Attachments are chips in one row that can be scrolled sideways. A small picture in front shows what it is. The cross only appears under the pointer or with the keyboard, over the end of the chip, which stays as wide as it is (asked for by the user, 24 December 2026).
- Send and stop are rounded squares. After pressing stop, the button is pale and has no effect until the turn is over (asked for by the user, 24 December 2026). Send keeps the accent color of the theme, there is no shadow. Microphone and compact stand with send on a shared surface (asked for by the user, 24 December 2026).
- Below it, a calm line belongs firmly to the field, also in threads that are already running: on the left computer, folder and branch, on the right model, effort and permissions. With this, the branch is here too and not only in the thread details, and the setting "Composer context" goes away. Of the folder, only the icon is there, its name in the tooltip, and right next to it the branch without an icon of its own. For a new thread, "From main" says that a worktree is created (asked for by the user, 24 December 2026).
- Everywhere, the effort is shown by a gauge whose needle rises with the level (asked for by the user, 24 December 2026). There are no more bars for it, not in the usage either, and the setting "Effort display" goes away.
- When it gets tight, first the words of effort and permissions disappear, then those of the computer. If Crucible itself distributes across computers, that stays the longest.
- Model and effort each have a menu of their own. The window of the models closes with the choice. Behind every model is what is left of its limit, and at the bottom when it resets for the chosen one. The menu next to it has effort, speed, thinking and context in one list and stays open until you are done. → and ← switch between the two.
- The permissions have a button of their own everywhere and are no longer at the bottom of the window of the models.

## Pill

**Decided:** What there is to know or to decide right now stands in a pill above the field.

**Derived:**

- Only one thing is ever visible, in this order: approval, question or secret of the thread, the same from subagents, a reached limit, a message held back, warnings, that the agent is working and for how long, what is running in the background, notices. Pressing the arrow shows the rest.
- Open, it shows the running command, the files changed so far and up to four subagents (asked for by the user, 24 December 2026).
- After a turn that you were there for, it says for twelve seconds how many files were changed. Pressing it opens the changes (asked for by the user, 24 December 2026).
- The way to the end of the chat is a round arrow at its right edge. If it has nothing else to say, it says that itself, with the number of waiting messages, and the chat does not move for it. The stashed drafts are in it too, as a bookmark with a number (asked for by the user, 24 December 2026).
- It grows and shrinks in a quarter of a second, its content fades in, and the chat stays still meanwhile (asked for by the user, 24 December 2026).
- A prompt that is too long stands there until it is shorter, and that a long text became a file, as long as it is attached (asked for by the user, 24 December 2026).
- Requests open by themselves, and the chat makes room for them. They can be collapsed, their header is in the middle. Up to three short answers without an explanation stand side by side (asked for by the user, 24 December 2026). Keys and answers stay as they were: Your own text for a question still goes into the composer.
- Questions, approvals and secrets of subagents are answered in the thread above, with their names and one step from one to the next. The field belongs to their question only as long as it is open. Collapsed, it belongs to the thread again, and while you are writing, the question comes collapsed. An answer that was started keeps its question (asked for by the user, 24 December 2026).
- "Approve" is in the accent color as the main action, unlike in refurnish.
- The plan, queued and lost messages stay in the conversation, because that is where they are read.
- "Working for" is now only in the pill. The chat next to it has none and keeps its line.
- The menu of `/`, `@`, `$` and `#` and the stashed drafts stand at full width on the field, which has no round corners at the top for that time. The pill is gone for that long.
- Expanded, pressing anywhere else closes the pill again. The press still does what it is there for.

## Dictation

**Decided:** In the message that is dictated, a wave of dots stands at the lower edge of the field, and what is understood comes out of it: dots fly from it to the caret and become the words (asked for by the user, 26 December 2026). Everywhere else the recording has a place of its own and never stands in the card of a question or below what else is in the pill. There everything else moves up for it, and it looks as in refurnish.

**Derived:**

- No dot blinks anywhere, not even on the button for recordings in the browser, which is then only red.
- Its dots look as in [0018](0018-marks-of-dots.md).
- The wave follows how loud it is, from its middle outwards. The field is as high as with two rows meanwhile, so that no word stands on it. Once nothing is said any more it goes down, and the field shrinks again.
- Only new words fly. What a later reading corrects, or only spells in another way, is there at once. A word is in the message from the start and only seen later, so sending and saving never wait for it.
- Its dots grow and shrink slowly, and none goes out. With less motion, words are there at once and the wave only follows the voice.
- In another thread and while a question is answered, it is a pill of its own right above the field. While someone is speaking, it only shows how loud it is, as a line that fades out at both edges. There is no text, no dot, no clock and no cross. The button in the field ends the recording, Esc discards it, and its tooltip says so.
- The words stand in the message while they are said (asked for by the user, 25 December 2026). The model only takes whole recordings, so the last half minute at most is read again and again, and each reading replaces the one before it. The last one comes after the end and counts.
- What the user changes in these words, or writes right behind them, is never replaced. Only what is said after that is added, at the caret. All of it is one step to undo, and Esc takes it out.
- While the rest of the recording is turned into text, the line stays paler, as it last was. There are only words where they are needed: when the model loads for the first time, if nothing could be heard, and on errors.
- If the recording belongs to another thread, the tooltip gives its name, and pressing the pill leads there.
- On pages without a composer, for example in the settings, the same line stands at the bottom in the middle, with a button that ends the recording (asked for by the user, 24 December 2026).

## Chat and notices

**Decided:** The chat is calmer and more compact, as in refurnish.

**Derived:**

- A finished turn has a single small line with the duration, without a divider. It opens everything the agent did in it, even after a message that came in between. Collapsed, the user's own messages stand together above it.
- The pill says what the agent is doing right now. In the chat, the running steps are only the line "Activity" until it is opened. Failed ones still stand there open. The chat next to it has no pill and stays as it was.
- An error stands there only once: that of a turn in the turn, everything else and the state of the provider in the pill. Pages without a composer still show it at the top.

## Dialogs, commands and panel

**Derived:**

- Dialogs have smaller titles and spacing and at the bottom only a line instead of a colored bar. Confirmations are 400 px wide, and their button names what it does: "Archive", "Delete", "Close".
- The commands no longer have hints about keys at the bottom.
- An empty panel and the plus next to it only offer what can be opened right now.

## Header and messages

**Derived:**

- Before the title of the thread, only the icon of the project stands, without name and slash. It opens a new thread in it. If the task came from another thread, an arrow leads there.
- The buttons at the top right stay put when the panel next to them opens. The one for the thread details moves along into its row.
- A message that the agent has not read yet while working shows this with three dots next to it. Once it is read, nothing stands there anymore.
- Notices at the top right keep the card with the thread details clear.
- Who is in control of the browser only stands there when a page is open.
- `#123` and `owner/name#123` are links if the project has a repository on a server. If the pointer rests on one, a small card shows title, state, author, branch and checks or labels (**asked for by the user**, 24 December 2026). What is not known is only asked for then. Single-digit numbers only count after a word like "PR" or "Issue", because "#1" can otherwise also be a rank.
- The chapters stand at the left edge of the chat, as thin strokes. The one in view is lighter and longer (**asked for by the user**, 24 December 2026).
- Messages of the user directly after one another belong together: 2 px in between and small corners on the right side. Time and buttons then stand next to the bubble (**asked for by the user**, 24 December 2026).
- Files, folders, skills, secrets, computers, models and threads are the same kind of pill in the field and in sent messages. Since 26 December 2026 its color tells the kind, see [0018](0018-marks-of-dots.md). With the agent, they stay links, in the same colors.
- A quote is a pill among the words, and what is said about it stands right behind it, see [0018](0018-marks-of-dots.md).
