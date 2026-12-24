# Usage

`Ctrl+U` opens usage.

![Limits, cost and history of the last 30 days](../images/usage.webp)

## Limits

At the top is, for each provider, the time window that runs out first: how much is left and when it resets. The mark in the bar shows where it would be with even use. If the bar ends to the left of the mark, the limit will not last at this pace.

When a limit has 20% or less left, the bottom of the sidebar says so too.

## Cost and tokens

The cost is an estimate at API prices. With a subscription you do not pay it, it only shows what the work was worth. If Crucible knows no price for a model, it says "Unpriced".

Below you see how much each model and day used. Choose the period at the top right.

## Work outside Crucible

Claude Code, Codex and Grok Build write their conversations to their own files. Crucible can use them to count what you used without Crucible. It asks for each agent separately first.

It reads tokens, model, effort, folder and time, never the text. None of it leaves your computer. If you turn this off, Crucible also deletes what it stored for it.
