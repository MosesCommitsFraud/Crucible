# Usage

`Ctrl+U` opens usage.

![Limits, cost and history of the last 30 days](../images/usage.webp)

## Limits

At the top is a card for each account. It shows how much is left of each time window, such as the week and the session, and when it resets. The mark in the bar shows where it would be with even use. If the bar ends to the left of the mark, the limit will not last at this pace.

Above the bars is how the week went and how it goes on at the same pace. It says whether the limit lasts, or when it will be empty. The same is in the thread details and, with what you used lately, below the composer of a new thread. You can turn the latter off under Settings › General.

The bottom of the sidebar shows what is left of your subscriptions, and warns you when a limit has 20% or less left.

## Cost and tokens

The cost is an estimate at API prices. With a subscription you do not pay it, it only shows what the work was worth. If Crucible knows no price for a model, it says "Unpriced".

Below you see how much each model and day used. Choose the period at the top right. **Custom range** opens a calendar for days of your own, up to a year back.

## Year on GitHub

At the end of the page is what you did on GitHub in the last year, a square for each day. It needs [`gh`](https://cli.github.com/) to be signed in. You can hide it in the menu of the environments at the top.

## Work outside Crucible

Claude Code, Codex and Grok Build write their conversations to their own files. Crucible can use them to count what you used without Crucible. It asks for each agent separately first.

It reads tokens, model, effort, folder and time, never the text. None of it leaves your computer. If you turn this off, Crucible also deletes what it stored for it.
