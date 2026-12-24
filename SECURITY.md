# Security

Crucible starts agents that run commands and change files on your computer. We take security problems seriously.

## Report a vulnerability

Please do **not** open a public issue. Open the [Security and quality](https://github.com/MosesCommitsFraud/Crucible/security) tab of the repository and choose "Report a vulnerability". Only you and the maintainers can see the report.

If the button is missing, open an [issue](https://github.com/MosesCommitsFraud/Crucible/issues/new) that only asks for a private contact and gives no details.

It helps to include:

- the version and system (Settings › About, one click on the version copies both)
- the steps that show the problem
- what someone could do with it

Leave credentials and private content out of logs. Crucible is a small project without fixed response times and without bounties. Please do not publish the problem until there is a release that fixes it.

## Which versions get fixes

Only the [latest release](https://github.com/MosesCommitsFraud/Crucible/releases/latest).

## What counts as a vulnerability

- An agent gets around the permissions you chose, or works in a folder you did not trust.
- Another user of the computer, or a website, reaches the daemon.
- Credentials or secrets end up in logs, in the chat or with an outside service.
- An update can be forged or rolled back to an older version.
- Content from issues, pull requests, websites or files triggers an action without a click.

Not a vulnerability in Crucible:

- what an agent does with **Full access**. It may then do everything your user may do.
- bugs in the agents' own programs. Report them to the provider.
- the warning Windows and macOS show on the first start. The packages are [not signed with a certificate from Microsoft or Apple](docs/guide/install.md#warning-on-the-first-start).

[Data and security](docs/guide/data-and-security.md) explains how Crucible handles permissions, data and updates.
