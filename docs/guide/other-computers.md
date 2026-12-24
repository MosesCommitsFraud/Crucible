# Other computers

Threads can run on another computer, such as a server. They still appear in the same window.

![Three computers and how new threads are spread across them](../images/environments.webp)

## Add a computer

You need SSH access with a key. Crucible uses your system's `ssh` with your settings and never asks for a password.

1. Open Settings › Environments and choose **Add environment**.
2. Enter the address, for example `anna@server`.
3. If Crucible does not know the computer yet, it shows its fingerprint. Compare it and confirm.
4. Crucible checks the computer and sets up the daemon there.

If the other computer has a different system or processor, install Crucible there yourself. The page tells you when that is needed.

Providers, accounts and models are those of the other computer, so sign in to your agents there as well.

## What is different there

- The agents keep working when the connection drops. Crucible reconnects by itself.
- After a drop, a notice says which actions may not have arrived, such as a commit or push.
- Crucible opens no port. Everything runs over SSH.
- If a computer suddenly shows a different key, Crucible does not connect.

Removing a computer only ends the connection. Everything on it stays as it is.

## Load balancing

If a project exists on several computers, Crucible can start new threads where the most capacity is free. For each computer you set whether it is preferred or only works when you choose it.

## Machines and VMs

![A server with its load and its virtual machines](../images/machines.webp)

Settings › Machines shows the load and state of your servers. You can wake them with Wake-on-LAN, shut them down and start their virtual machines. Agents have no access to this until you allow it for each machine.
