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

This works for Linux, macOS and Windows. On Windows, turn on its **OpenSSH server** first.

Providers, accounts and models are those of the other computer, so sign in to your agents there as well. Open a thread there and choose **Sign in** in the note above the message field.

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

### Screens

**Screen** beside a machine or a VM shows its desktop. The arrow beside the name moves it into a window of its own, for another monitor or the whole one. It opens there again the next time.

- VMs from a template, and Linux machines with [hypr-rdp](https://github.com/MuNeNiCK/hypr-rdp), use RDP. The desktop then has the size of the window and takes the mouse and keyboard at once. You need no password for it.
- Text, pictures and files copied here can be pasted there, and the other way round. Files copied there come by themselves up to
  100 MB. For more, press **Get …** above the picture. They can be pasted for a day. Whatever runs there can read your clipboard
  while its screen is open and you use it.
- You hear what is played there.
- While it has the keyboard, the Windows key, Alt+Tab and similar shortcuts go there too. **Ctrl+Alt+Home**, or a click outside
  it, gives them back to your computer.
- Below the machines in the settings, **Screens over RDP** turns sound, the shared clipboard and these shortcuts off, makes things larger, or
  sends smaller pictures for a slow connection.
- For your own Windows, in a VM or as the machine itself, open **RDP sign-in** when you edit the machine, and enter the user and the
  password of the account. A PIN does not work. Remote Desktop must be on in that Windows, which its Home edition does not have. If
  you give no access to the guest over SSH, Crucible reaches it from the server.
- Windows sends 30 pictures a second to other computers. VMs from a template send up to 60. For your own Windows, run this there as an
  administrator, then restart it:
  `reg add "HKLM\SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations" /v DWMFRAMEINTERVAL /t REG_DWORD /d 15`
- With hypr-rdp on a graphics card of NVIDIA, `egfx_codec = "clearcodec"` in its `config.toml` gives 60 pictures a second instead
  of about 15, if the network is fast enough.
- All others use VNC, as soon as a server for it is found. There you first choose **Take control**.
- Agents cannot use the screen of a VM while you look at it over RDP.

### New VMs from a template

A template is a VM with Windows and everything you need installed. Crucible makes new VMs from it that are ready in about a minute and take little space at first. How to build one is described in [tools/vm-template](../../tools/vm-template).

1. Edit the machine and choose **Add template**. Enter its libvirt domain, the SSH user and names for new VMs.
2. Choose **New VM from …** below the machine. Leave the name empty to get one from your collection, and set memory and processors.
3. The menu of a VM changes its size, and deletes it with its disk. The most memory it can have and its processors only
   change while it is off.

- A VM only starts if enough memory is free. How much always stays free is set beside the templates. If other VMs could make
  room, Crucible asks first, see below.
- Before deleting, Crucible looks for Git work that was not pushed and asks again if there is any.
- Crucible only deletes VMs that were made from a template. The template itself stays off while there are any.
- Agents may create and delete VMs if you allow it, up to a number and size that you set. They only change those that an agent made, and you are asked before one is deleted.

### Threads in a VM

Open the menu of a running VM and choose **Add as an environment**. Threads can then run in it as on any other computer,
and they go on there while this one is off. Crucible finds the way by itself, also when the VM gets another address.

- New threads only start there when you choose it. **Load balancing** can change that.
- A new VM brings the programs of the agents, but no sign-ins. The dialog that hands a thread over lets you sign in there.
- When a VM is deleted, it leaves the environments as well.

### Continue a thread elsewhere

![The menu of a thread: a machine will be woken, a VM started, and a new one made](../images/continue-on.webp)

Right-click a thread and choose **Continue on**. The list shows your environments, and also the machines, VMs and templates
under **Machines** that are not ready yet. Beside those stands what happens first: a machine is woken, a VM is started, and
a new VM is made from a template. Crucible is set up there if it is missing.

This takes a minute or two. The thread goes on here meanwhile, and a note above the message field says how far it is. After
that you choose the project and the account, see which files go along, and hand the thread over.

- If the project is not there yet, **Add the project there** clones it. Then trust its folder in the same dialog.
- If you are at another thread by then, Crucible tells you and waits until you come back.
- If something goes wrong, the note says why. **Try again** goes on from what is there by then.
- Nobody is signed in to an agent on a new VM. The dialog says so, and **Sign in** starts the
  agent's own program there. Open the link that it shows in your browser here. For Codex, you type in the code beside it.
- A machine that is off is only listed if Crucible can wake it.

An agent can ask for this itself, for example when it needs Windows. A note then says where it wants to go and why, and
nothing happens until you choose **Continue there**. Once the thread has arrived, the agent there gets the task that the
first one wrote down. You see that task before you hand over. Agents may ask for machines on which you let them run
commands or make VMs.

When the agent is done there, it can ask to go back the same way. If the thread leaves a VM that was made from a template,
the dialog offers to **delete the VM afterwards**. This is on already if the VM was made for this thread and no other
thread is in it. Crucible first looks for other work in the VM that was not pushed, and asks you if there is any.

### Sharing memory between VMs

If there is not enough memory for a VM, Crucible looks which of the running ones have more than they need, and asks whether
they may give it up. Their programs keep running. They get it back once there is room again.

- Only VMs from a template take part. Each keeps what it uses, some room besides, and at least 4 GB. **Change size** sets
  another least for a VM, and the template one for new VMs.
- **Reserve its memory** keeps a VM out of it. A VM with a graphics card passed through gives up nothing either.
- **At most for now** makes a VM smaller by hand while it runs.
- If it does not fit even then, nothing changes, and Crucible says which VMs need their memory.
- What an agent starts only gets memory from VMs that agents made. **Your VMs may give up memory** lets it have some of yours too.

A VM that is made smaller has less room for the next large program until it gets its memory back.

### Keeping templates up to date

**Update** beside a template brings Windows, Git, GitHub CLI, CMake, Node.js, the C++ build tools, Rust, Claude Code, Codex
and Crucible up to date. What is not installed there stays away. Crucible itself comes from this computer, in the same
build, or from the newest release if this computer has no Windows.

- All of it happens in a copy. The copy has to start every program and build a small one with Rust. Only then the template
  takes over its disk. If anything fails, the template stays as it was, and the page says why.
- Copies that exist stay as they are. Those that run get Crucible and the agents too, unless somebody works in them.
- If the machine is off, **Update** wakes it and turns it off again afterwards. It stays on if the update failed, a VM runs
  there or somebody is signed in.
- **Update by itself** does this every week, and a day after this computer got a new Crucible. It never wakes the machine,
  and it waits while a VM runs.

An update needs as much memory as a VM from that template, and for a while the room of its disk once more. It takes a few
minutes, or up to an hour or two if Windows has large updates.
