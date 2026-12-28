# Changes

`Ctrl+D` opens the changes of the thread beside the chat. They follow along, also when you change a file in your editor or commit in a terminal.

![Changes of a branch, old and new side by side](../images/changes.webp)

## What you compare

At the top left you choose what to see: the last turn, everything not committed yet, the whole branch or a single commit. For a branch you can also change what it is compared with.

The buttons on the right change the view: stacked or side by side, with or without line wrapping, with or without changes that only touch whitespace.

## Comment on lines

Select one or more lines and write a comment. Comments collect in the composer and go to the agent with your next message.

## Commit, push, pull request

![The menu to commit, push and create a pull request](../images/commit.webp)

Crucible always offers the next step. If you leave the message empty, a model writes it for you. Settings › Source control & issues sets which model and which style it uses.

If the change is on the default branch, Crucible asks first and offers a separate branch.

## History and branches

![All branches of a project as a graph, with their pull requests and threads](../images/branches.webp)

The page of a project has a **History**. It shows all branches at first. **This branch** lists the commits of the branch that is checked out. **All branches** draws all of them as a graph. Each branch shows its pull request, how many commits it is ahead of the default branch and behind it, and the threads that work on it. **Live** is the [graph of the pull requests](pull-requests.md#graph).

## Go back to an earlier state

In a Git project, Crucible saves the state of your files before every turn. If Git takes too long for that, the turn starts without it and the conversation says so. The menu of your message has **Bring the files back to before this message**. You see what will change first.

> [!IMPORTANT]
> This also takes back what you changed yourself since then. Commits are kept.

**Edit from here** lets you rewrite an earlier message and continue the conversation from there.
