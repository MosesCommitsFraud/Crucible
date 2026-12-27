# 0008: Pull requests through the host's program

As of 20 December 2026. Reason: A thread mostly works on a branch, and that branch often has a pull request. Crucible should show how it stands without switching windows. Adds to sections 7.3 and 7.4 in the [plan](../plan.md) and is the first step towards [#25](https://github.com/MosesCommitsFraud/Crucible/issues/25).

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## How Crucible knows

**Decided** (Plan, 7.4): GitHub first. Access is an interface, further hosts come when needed.

**Derived:**

- The daemon asks GitHub's own program `gh` (`gh pr view --json …`) in the folder of the thread. `gh` brings its own sign-in, so Crucible stores no token and asks for none.
- For GitLab it asks `glab` in the same way (`crates/forge`). Which server it is comes from the address of `origin`: the name of the server, otherwise which program is signed in there. It asks Azure DevOps with `curl`: `az` issues a key that is valid for about an hour, because `az` starts Python anew for every single request. The daemon does not store it and never passes it on as an argument. For everything else it asks `gh`.
- Whoever does not want to sign in with `gh` gives Crucible a token for a GitHub server. The daemon checks it there, puts it in its data folder like the tokens of the MCP servers (`services.json`, readable only by the user) and never gives it back to a window.
- Bitbucket, Forgejo and Gitea and the issues from Linear and Jira existed until December 2026. The user does not need them, so they are gone again. The daemon skips entries for them in `services.json`.
- `gh` must never wait for input. It runs without input, without prompts (`GH_PROMPT_DISABLED`) and on Windows without a window of its own. After 20 seconds it counts as silent.
- If `gh` is missing, is not signed in, or the branch has no pull request, the answer is the same: There is none to show. Whether `gh` is installed is shown in the settings under source control.
- While agents build something, a program takes several times as long to start. On Windows, whatever asks a server therefore starts with a higher priority.
- The window shows at once what it heard last of a pull request and asks again meanwhile. If nobody can be asked, that stays.
- The query goes to a server. The window therefore asks only for the open thread: when it is opened, after a push and then once a minute.

## What the window shows

**Derived:**

- In the header of the thread, to the right of the title, there is an icon for the state (open, draft, merged, closed) with the number. Next to it is how the checks of the last commit stand: the worst of failed, running and passed. The label for screen readers names all three numbers.
- A click opens the pull request in the browser. The title is in the tooltip.

## The list of a project

**Derived:**

- It is on the page of the project next to threads and actions: open or finished ones, newest first, at most 50. A button in the sidebar and the command palette lead there.
- Every question to GitHub takes about a second, of which half is `gh` and its new connection. So the window asks before the user does: for the open pull requests and issues of all projects every three minutes, and for the pages of the 25 of each that changed last, one after another and only if they changed. What is visible is asked for again every two minutes, and at the press of a button.
- One question to GitHub brings the whole list. Checks are only counted there, as each pull request may have dozens.
- The window writes the last answers, and the pages seen last, to `heard.json` in its data folder. The next window shows them at once and asks again.
- Description, checks and comments only come when one is expanded.
- Here Crucible says why it cannot show anything: no `gh`, no sign-in, no server at GitHub.
- What stands there may have been written by strangers. Only web pages open from the text, and only on a click.

## Creating and merging

**Decided** (Plan, 2 and 7.4): No contribution names an agent as an author. A merge is tied to the checked commit.

**Derived:**

- Below the changes of a thread there is always the next step: commit, push, create a pull request, mark it ready, merge. The box next to the chat offers the same one.
- The target is the branch the worktree branches off from, if the server has it, otherwise the usual branch of the server.
- "Create pull request" only appears if `gh` explicitly says that there is none. If the program or the sign-in is missing or it is another host, there is nothing to create.
- A single commit sets the title. Several stand as a list in the description, under the title of the thread.
- Before the merge, the window asks and names failed and running checks. They do not prevent the merge, the rules of the repository decide that. Conflicts do prevent it.
- `gh` gets the commit that was visible in the window (`--match-head-commit`). If something was added in the meantime, GitHub refuses.
- A squash commit only gets title and number. Otherwise GitHub enters the authors of all commits, agents too.
- The branch stays after the merge. Cleaning up belongs to the worktree.

## The merge queue

**Derived:**

- The queue is Crucible's own, one for each project. That of GitHub only exists for organizations. If a server has queued a pull request itself or merges it automatically, Crucible waits for that.
- The daemon works on it, also without a window and after a restart. It lies in `merging.json` in the data folder.
- They are merged one after another, in the order the user chose. The first that cannot be merged stops all behind it, since those may build on it.
- A merge stays tied to the checked commit: the one the user saw when they queued it. The only other one is what the queue itself made of it when it brought the branch up to date, which it knows by the titles of the commits. Anything else stops the queue.
- Failed checks stop it. The rules of the repository are not circumvented.
- A branch is only brought up to date if the server asks for it or the user has turned it on for the queue.
- The server is asked every 30 seconds while checks run, and only about the one that is next.

## Settling after the merge

**Decided** (Plan, 7.1): A thread is settled when its pull request is merged or closed ([#83](https://github.com/MosesCommitsFraud/Crucible/issues/83)). Pinning turns this off, and so does the time limit for settling after inactivity when it is off.

**Derived:**

- Only a thread with a branch of its own. On a shared branch, the pull request does not belong to it alone.
- Only an idle one: Nothing is running, no question and no message is waiting, and it is neither pinned nor snoozed.
- The daemon asks for this even without a window, at most every 30 minutes per thread.
- If someone has brought the thread back after the end of the pull request, it stays. For this, `gh` gives the time of the merge or closing.

## Open

- Review, files, filters and checks with logs from section 7.4. Reviewers, labels and auto-merge. Contributions from a fork. Issues from section 7.3.
