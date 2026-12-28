# 0006: Usage

As of 20 December 2026. Reason: Whoever works with agents should see what they have used and what caused it, without guessing. Adds to section 7.5 in the [plan](../plan.md).

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## What the page shows

**Decided:**

- The usage is easy to understand and broken down: you see what caused the total.
- It does not have to look like it does in other programs.

**Derived:**

- The page is in the settings and has a button of its own at the bottom left of the rail.
- The foot of the thread list says what the last 24 hours cost. The row leads to the page. If no agent worked during that time, nothing is shown there. If no agent names a price, it shows tokens.
- The window asks for this every five minutes, and as soon as a request ends.
- Everything is on one page, at most 760 px wide: first the limits, below them the cost. At the top you choose the computer, provider and period (24 hours, 7, 30 or 90 days).
- Since 26 December 2026 the limits look as in [0018](0018-marks-of-dots.md). Since 28 December 2026 their course stands above them, see [0019](0019-areas-and-course.md).
- Under the limits, every provider has a row with the time window that runs out first: in large type how much is left, next to it a bar per account and when it resets. A mark in the bar shows where it would be with even consumption. The other windows that hold up every model, such as the session beside the week, always stand below it with a smaller bar. A press on the name opens those of individual models, if there are any. The color changes at 20% and at 10%. Windows for individual models do not count here, because they do not hold up the other models.
- A right-click on this row keeps more time windows permanently below it ("Also show") (**asked for by the user**, 24 December 2026). The choice applies to the provider and is kept.
- The card on a bar shows all time windows of the account with what is left and when they reset, plus the subscription and the even consumption (**asked for by the user**, 24 December 2026).
- The bars grow once when the page opens, each row a little after the one above it. In the history, cost and tokens fade into each other (**asked for by the user**, 24 December 2026).
- Below that, cost, tokens and what the cache has saved are in one row. A press on cost or tokens determines what the history and the shares show.
- Under the pointer, the history gives both cost and tokens for a day or an hour: in total, per provider, by kind of token and per model (**asked for by the user**, 24 December 2026).
- The history has one curve per provider. Below it, every provider has a row with share, cost and tokens. It opens what that is made up of: input, cache, output and what higher speed cost. "All providers" shows the same for all of them together.
- "Breakdown" splits by model, time, effort, project or thread, the largest first. A model opens a window of its own, a project or thread leads to itself.

## Honesty

**Derived:**

- Cost is the equivalent at API prices, as the agent reports it, and labeled that way: not your bill.
- If an agent reports no price for a request in Crucible and Crucible knows none for the model, it says "Price unknown" there, and below the total it says how many requests are missing. A zero would be false information.
- The page counts cost until you choose yourself. If not a single request in the period shown names a price, it counts tokens on its own: a page that says "Price unknown" everywhere and whose chart stays empty says nothing. Whoever chooses cost gets it anyway.
- The sentence saying how many requests without a price are missing is with the price and not with the tokens, because tokens count every request. If the price is missing everywhere, "Price unknown" already says it all, and the sentence is left out in the token view.
- Every request records which model and which effort its thread was set to when it began. The split by model uses the model of the request. A switch in the middle of a thread therefore shifts nothing.
- Effort counts across all agents, from "Default" for what the agent uses on its own to "Max". Its icon is the bars from the composer.
- In a narrow window, the choice of the split is below its name instead of next to it. In the same way, cost or tokens are below the period there, and the details next to the total are below it. The day is then called "24h" for short.
- Requests from before this change know neither their model nor their effort. They count toward what their thread has now, and the page says so as long as there are any in the period.
- Claude Code reports the limits of a subscription while it works: per window (five hours, week, week per model) the share used, when it resets and whether it is warning or used up. Crucible stores that with the consumption of the request and shows per account what was last reported, with a bar and the reset. If a window has reset since then, it says that instead of the old share. If consumption is above the share of time that has passed, the page says that at this pace it will be used up before the reset; not yet in the first tenth of a window. It does not calculate a remaining time. With Codex, Crucible asks for it at the start of a session (`account/rateLimits/read`, which only reads the account and costs nothing), after that Codex reports changes itself; per pool a first and a second window with share, duration and reset, for a model's own pool under its name; a window is then named after its duration. OpenCode reports nothing; where no agent has reported anything, the page says so.
- Consumption of deleted threads stays in the total and appears as "Deleted threads" in the split.

## Where the numbers come from

**Derived:**

- Every request already stores what it used. The page asks the daemon for all requests of the last 90 days and adds them up itself. Changing the period or the split therefore needs no new query.
- For this, the daemon only reads, and over a connection of its own, as with the search in the conversations. The agents' work does not wait for it.
- The page asks anew each time it is opened. A button adds everything up again on request.

## What ran without Crucible

**Decided:** The usage also shows what the agents used outside Crucible.

**Derived:**

- Claude Code and Codex write their conversations to history files of their own. Crucible only reads them after a yes, for each agent separately. As long as there is no answer, the question stands in the place of the cost, after that a switch at the end. Whoever turns it off also deletes what was read from the daemon's memory.
- What is taken over is tokens, model, effort, folder and time, never the text. None of it leaves the computer.
- Every answer counts once, even if a forked or resumed session repeats it. Conversations that Crucible itself ran count only as a thread.
- Accounts created in Crucible have a folder of their own that only Crucible uses. It does not ask about them.
- A folder inside a project counts toward the project, any other appears under its own name.
- The daemon remembers how far it has read a file and after that reads only what was added. After a restart it reads everything once.
- Claude Code and Codex delete old history files after a while. That is why the daemon stores every answer it has read in a file of its own in its data folder, with the same details as above and without text. What is there continues to count, even if the history file is missing or the daemon restarts. Anything older than 400 days is dropped. Whoever turns reading off also deletes this store for that agent.
- At the end of every request, Grok Build writes to its history files what it used and what it cost, per model. Crucible reads these too only after a yes. They do not name the folder of a session.
- The history files of Claude Code and Codex usually name no price. Crucible works it out for them from the vendors' published API prices (as of 23 December 2026, in `crates/claude/src/history.rs` and `crates/codex/src/history.rs`). For requests in Crucible, what the agent reports applies, otherwise the same calculation.
- If a model is missing there, for example because it is newer than this version, the daemon fetches LiteLLM's public price list from GitHub and takes from it only what applies at the vendor itself. Without such a model it never asks for it. It sends nothing about the usage when doing so, holds up the page for ten seconds at most, tries at most once a minute and treats a good list as current for one day. Crucible's own prices take precedence, because they were looked up at the vendors. If a model is not listed there either, it stays "Price unknown".

## Open

- Limits of OpenCode, as soon as it reports them.
- What Claude Code or Codex deleted before Crucible read it for the first time is missing.
- The usage of OpenCode and Antigravity outside Crucible. Antigravity writes it to databases of its own, whose structure it does not describe.
- Split by role in the team and by computer (plan 7.5).
