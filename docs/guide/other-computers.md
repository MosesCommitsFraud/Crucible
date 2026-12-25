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

### New VMs from a template

A template is a VM with Windows and everything you need installed. Crucible makes new VMs from it that are ready in about a minute and take little space at first. How to build one is described in [tools/vm-template](../../tools/vm-template).

1. Edit the machine and choose **Add template**. Enter its libvirt domain, the SSH user and names for new VMs.
2. Choose **New VM from …** below the machine. Leave the name empty to get one from your collection, and set memory and processors.
3. The menu of a VM changes its size while it is off, and deletes it with its disk.

- A VM only starts if enough memory is free. How much always stays free is set beside the templates.
- Before deleting, Crucible looks for Git work that was not pushed and asks again if there is any.
- Crucible only deletes VMs that were made from a template. The template itself stays off while there are any.
- Agents may create and delete VMs if you allow it, up to a number and size that you set. They only change those that an agent made, and you are asked before one is deleted.
