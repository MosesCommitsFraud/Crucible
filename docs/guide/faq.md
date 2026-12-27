# FAQ

### Does Crucible cost anything?

No. You only need the subscription or API key for your agent.

### Why does usage show a cost when I have a subscription?

It is an estimate at API prices, not a bill. [More about cost](usage.md#cost-and-tokens)

### Can I close the window while an agent is working?

Yes. The agents keep running in the [daemon](background.md). They pause when the computer goes to sleep.

### Can an agent go on while my computer is off?

Yes, on another computer or in a virtual machine there. You can [move a thread](other-computers.md#continue-a-thread-elsewhere) that has already begun.

### Why does Windows or macOS warn me on the first start?

The packages are not signed with a certificate from Microsoft or Apple. [What to do](install.md#warning-on-the-first-start)

### Crucible does not find my agent.

Open a new terminal and check whether the [command](agents.md) starts there. If it does, enter its path under Settings › Providers.

### No pull requests are shown.

Run `gh auth status` (or `glab auth status`) in a terminal. Then use "Scan" under Settings › Source control & issues.

### Can I bring over threads from Claude Code or Codex?

Yes. The welcome page imports projects together with their threads.

### An agent broke something. How do I go back?

Bring the files back to the [state before your message](changes.md#go-back-to-an-earlier-state).

### Is there a Crucible for phones or the browser?

No, only the desktop app.

### Whose work is in Crucible?

Settings › About › Open source licenses lists all libraries, fonts, icons and pictures with their license texts.

![The page with the open source licenses and a search field above them](../images/licenses.webp)

### Where do I report a bug?

In the [issues](https://github.com/MosesCommitsFraud/Crucible/issues). Copy the version under Settings › About and attach the end of `crucible logs`. Remove anything private first.
