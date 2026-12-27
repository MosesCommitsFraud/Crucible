# 0010: Other computers

As of 20 December 2026. Reason: Projects and threads should also run on another computer, such as a server, and stand in the same window.

- **Decided** means: explicitly asked for.
- **Derived** means: concluded from that. May be adjusted without a new question of principle.

## The way there

**Decided** (Plan 7.8): over SSH, with a confirmed host key, under the user's own account, without another open port.

**Derived:**

- The system's `ssh` connects, with the settings, keys and names of the user. Crucible does not bring its own and never asks for a password. Whoever only gets in with a password sets up a key first.
- `crucibled relay` runs on the other computer. It starts the daemon if none is running and passes everything through between SSH and the daemon's socket. This way the window speaks the same protocol with every daemon, and the daemon keeps running when the connection ends.
- What a login shell prints beforehand is skipped up to a marker line.
- `relay` takes the search path for the agents from the user's login shell, because a command over SSH does not get it.
- If the connection breaks, it is retried at growing intervals, never more than 30 seconds apart.
- After a break, the window sends commands to the daemon, such as a message, once more, and the daemon runs each only once. It does not repeat anything else by itself, such as commit, push or merge. When the connection is back, a notice says what of that never went out and what may not have arrived. It stays until it is closed. This also applies to the daemon on this computer. The notice does not name interrupted queries.

## The key of the computer

**Derived:**

- SSH may never accept an unknown key by itself. Crucible fetches it, shows the fingerprint, and only after confirmation does exactly this one count.
- Confirmed keys are in a file of their own with Crucible's data. The user's file is read but not changed.
- If a computer shows a different key than before, Crucible does not connect and does not offer a button that overrides this either.
- If the way leads over another computer, only `ssh` itself can fetch the key. Then it is necessary to connect once in the terminal.

## The daemon on the other computer

**Derived:**

- Before the setup, it is checked: system, architecture, free space, whether a daemon is there, whether the sign-in is as root and whether the system ends everything on logout (`KillUserProcesses` without lingering).
- It goes to `~/.local/share/Crucible/bin`. The new file only replaces the old one once it could name its version there.
- Crucible can only put programs there that it has with it: its own for the same architecture, for others a file like `crucibled-linux-x86_64` next to the program. If it is missing, the page says to install Crucible there yourself.

## In the window

**Decided** (Plan 7.8): Projects and threads of the other computer stand in the same sidebar, with the icon of a computer.

**Derived:**

- The window talks to each daemon separately and puts everything together into one list. No daemon knows anything about another.
- Projects, threads and terminals have unique ids everywhere. From them the window knows which daemon is meant.
- Providers, accounts and models are those of the computer where the work happens. The pages "Providers", "Usage" and "Storage" only show this computer.
- What only works here is not offered there: opening folders and files in other programs, the recycle bin, local ports. Images can be attached, other files from here cannot.
- What lies in the folder of a thread there, the window fetches in pieces of at most 512 KB when it is to be shown or copied. The daemon there checks with every piece that the file is in the folder. If it changes in the meantime, it starts over. What is shown only stays as long as the thread is open.
- A folder there is picked in the window, because the system's dialog does not know it.
- Removing a computer only cuts the connection. Everything there stays as it is.

## Waking, shutting down, load

**Decided** (Plan 7.8): waking by Wake-on-LAN, shutdown and restart, with a warning if agents are running.

**Derived:**

- Every daemon reports its load and the addresses of its network cards. The window remembers them so that it can wake a sleeping computer.
- The window sends the packet itself, because the daemon there is asleep. It only reaches computers in the same network.
- Shutting down asks the system in its own words, with `sudo` only without a password. Crucible never asks for one.

## Handing over a thread

**Decided** (Plan 7.8): a logged change of responsibility, write access always on one side only, secrets stay at the origin.

**Derived:**

- The window carries the thread. No daemon talks to another. Every handover has an id that both sides keep.
- Four steps: The source locks the idle thread and packs it. The target checks the checksum and the repository, unpacks and creates the thread locked. Then the source gives it up and stays read-only. Only after that does the target release it.
- If it breaks off in between, both sides stay locked until the window has compared the id on both sides. Before giving it up, the source can take the thread back.
- What comes along: the commits from the state the server knows (as a `git bundle`), and everything uncommitted as a patch. What Git ignores, such as `.env`, stays.
- The target needs the same repository as a project. The addresses on the server are compared, SSH and HTTPS count as the same.
- The provider session does not move along. A new one starts at the target. With the first message, the agent there gets once what was said, as the user confirmed it. The old history and the checkpoints stay at the origin.
- In the window: choose target, project and account, then a preview shows branch, commits and files. The summary for the agent there can be shortened before handing over. The thread then shows "Goes on at …" and takes no more messages. An interrupted handover shows "Finish" if both sides are in sight, and "Take back" as long as the source has not given up the thread yet.

## The "Environments" page

- Map and list show this window and every computer with the way there. There are no links between computers, because no daemon knows another.
- Name, icon and "switched off" belong to the window. Switched off, it cuts the connection and shows nothing of the computer. Everything keeps running there.
- When adding, the window offers the names from `~/.ssh/config` and `~/.ssh/known_hosts`. It does not ask any computer for this.
- "Remote access" has no switch for the network, because the daemon opens no port. The page names the address for SSH.
- Load balancing is off until you turn it on. It applies to projects whose repository on the server is the same, and only to computers that are connected and have the chosen account. When a thread is opened, the window asks all computers for their load and calculates: preference times processors times free share of the CPU times free share of the memory. As soon as you choose something for the new thread, it stays where it is.

## VMs

**Decided** (Plan 7.9): libvirt, screen over VNC through SSH, permissions for agents per machine and VM off by default.

Since 27 December 2026, VMs from templates and machines with hypr-rdp show their screen over RDP, a VM of a machine is an environment with one press, and threads move there and back. Where that differs from what stands below, [the page on virtual machines](../vms.md) applies.

**Derived:**

- The daemon asks `virsh` and needs no library for it. Without anything specified, `qemu:///system` applies, `LIBVIRT_DEFAULT_URI` changes that. If `virsh` is not there, the window shows no VMs for this computer.
- Starting, shutting down, restarting and taking a snapshot work right away. Powering off hard, reverting and deleting a snapshot only work after a confirmation that says what will be lost.
- Snapshots are called `crucible-1`, `crucible-2` and so on, other existing names stay.
- The daemon does not accept names that `virsh` could take for an option.
- The daemon of the computer passes the screen byte by byte through its connection to the window, on a channel of its own like a terminal. This way it goes through the same SSH connection, and no port has to be open. The window speaks VNC itself: without a password, with raw and copied rectangles and a size that may change.
- "Work on it" adds a running VM as a computer of its own, over the computer it runs on: `server,anna@192.168.122.5`, like `ssh -J`. The same daemon goes there as to any computer, then there are Git, checkpoints and terminals. The computer in front asks for the VM's key, the user compares it as usual. The user writes the user name themselves, only the VM knows it.
- At first the screen is only shown. Pointer and keys only go to the VM when the user presses "Take control", and the picture then has a colored border.

## Rules of a computer

What a daemon does by itself (continue after a limit, settle, stay awake) applies per computer. The "Threads" page shows it for all connected computers or for one and only changes the rule that is touched. What new threads start with stays a setting of this computer and applies to everyone who uses its window.

## Machines

A machine is a server that the user looks after from one of their computers. Unlike an environment, it needs no daemon.

- The daemon of the computer it belongs to asks it with the system's `ssh`, with a key and without prompts. It opens no port for this and installs nothing there.
- It asks every four seconds as long as someone is looking at the page, otherwise every 30 seconds. What does not answer is tried every ten seconds. Without machines it never asks.
- Waking, starting and turning off only happen on a click. Before shutting down, restarting and powering off hard, the window asks and names the VMs that go off with it.
- Agents see nothing of a machine until the user allows it for this machine, separately for seeing, commands, turning on and off, and mouse and keyboard. The daemon checks this on every call. Before every shutdown, restart and hard power-off by an agent, it asks in the thread, and without an answer nothing happens.
- If the user has taken control of a screen in the window, input from agents is refused there.
- "Work on" sends the agent of a thread to a machine or one of its VMs. The agent keeps running on the computer of the daemon and is told with every message where it should work. If it may not run anything there or the machine no longer exists, it should say so and not continue here.
- Passwords for VNC stay with the daemon, in a file that only the user can read. The window only learns that there is one.
- The VMs that libvirt manages on the computers themselves are on the same page below.

## Open

- Reading threads of a computer that cannot be reached after the window has been restarted.
- Search in messages and in other projects on other computers.

- Packages that bring the daemon for Linux.
- Suggesting the matching project at the target by the address of the repository, instead of only when there is a single project.
- More economical encodings than raw pixels for VNC.
