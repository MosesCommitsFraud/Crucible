# Pull requests and issues

Crucible shows the pull requests and issues of all projects. You get there from the bottom of the project bar.

## Set up

Crucible uses your host's command line tool and its sign-in.

| Host | Program | Sign in |
|---|---|---|
| GitHub | [`gh`](https://cli.github.com/) | `gh auth login` |
| GitLab | [`glab`](https://gitlab.com/gitlab-org/cli) | `glab auth login` |
| Azure DevOps | [`az`](https://learn.microsoft.com/cli/azure/install-azure-cli) with `az extension add --name azure-devops` | `az login` |

Settings › Source control & issues shows whether everything was found. For GitHub you can also store a token there instead of using `gh`.

## The list

![Pull requests with the group "Needs you" at the top](../images/pull-requests.webp)

**Needs you** comes first, with the reason in each row: conflicts, failed checks, a requested review or "Ready to merge". Point at a row to see the matching button.

The lists show at once what Crucible heard last, also after a restart, and are refreshed behind that.

## Merge queue

![Three pull requests in the merge queue, of which one is merged](../images/merge-queue.webp)

Put several pull requests into the queue, from the **…** menu of each or with <kbd>Shift</kbd> held on its row. Crucible merges them one after another, once the checks of each have passed. That goes on while the window is closed, as long as the daemon runs.

If one has conflicts, failed checks or was changed after you queued it, the queue stops there and says why. **Resolve conflicts** hands it to an agent, **Continue** goes on with its latest state. With **Update branches first** each branch gets the newest commits of its base before its checks count.

This is Crucible's own queue. It needs no merge queue on GitHub.

## Live map

![The live map of a project: open pull requests above the line "Now", threads and commits below it](../images/live.webp)

On the page of a project, **History › Live** shows who works on what right now. Above the line "Now" are the open pull requests, below it the threads at work and what happened last. Press a pull request to see its files and checks, and to merge it. The map keeps itself up to date while you look at it.

## A pull request

![Description, reviewers, checks and activity of a pull request](../images/pull-request.webp)

One sentence below the title says where it stands. Below it are the summary, timeline, code and checks. You can comment on lines, submit a review, check out the branch and merge.

If a commit was added since the page loaded, GitHub refuses the merge. So you never merge something you have not seen.

Edits and answers you began stay when you leave the page or restart Crucible.

## Review guide

![A guide explains the change in steps](../images/review-guide.webp)

For large changes, an agent can write a tour. It explains the code in reading order and names the places you have to decide on. Turn it on under Settings › Source control & issues. It is still a beta and uses quota.

## Issues

![An issue with its description and comments](../images/issue.webp)

**Work on this** starts a thread with the issue as its task.

## Inbox

![The inbox with a review request, a mention and a failed check](../images/inbox.webp)

Your GitHub notifications are here. Filter them by kind or repository, and clear them one by one or all at once.
