# Plan: virtual machines of any size, on demand

Status: the scripts of the first template are in [tools/vm-template](../tools/vm-template). Crucible can do steps 1 to 3,
5 and 6, and most of step 4. The graphics card is still missing. What Crucible can do with machines and VMs today is in
[Other computers](guide/other-computers.md) and in sections 7.8 and 7.9 of the [plan](plan.md).

## Goal

A second computer runs Linux all the time. On it, Windows and Linux VMs start when work needs them, with everything
installed already, and they share the hardware by need. Long-running servers, such as one for a game with friends, run
beside them and are never squeezed out. The user or an agent chooses where a thread works.

## Decisions

| Question | Choice | Why |
|---|---|---|
| Several systems on one computer | Linux with KVM, not dual boot | A reboot would end every agent and every server on it. Wake-on-LAN cannot choose a system. |
| Windows | VMs made from one template | Same tools everywhere, ready quickly |
| macOS | a Mac as an environment, or hosted CI runners | Apple's license ties macOS to Apple hardware, and macOS 27 runs only on Apple silicon |
| Memory of running VMs | the virtio balloon | Memory hot-unplug with virtio-mem has reported hangs and crashes in Windows guests |
| Long-running servers | a VM or container of their own with reserved memory | A build must not take memory from people who are playing |

## How memory is shared

Every VM has three numbers: a **minimum** it always keeps, what it has **now**, and a **maximum** fixed when it starts.

- Between minimum and maximum the size changes while the VM runs. Above the maximum it needs a restart.
- Before a new VM starts, Crucible works out whether it fits. If not, it proposes which VMs give up how much.
- A VM only gives up memory that it does not need. Crucible reads the use inside the guest first, shrinks in steps and
  checks that the memory really came back before it starts the next VM.
- If too little comes back, nothing new is started. Crucible says which VM is in the way.
- Reserved VMs are never shrunk. Linux itself keeps a reserve too.
- A VM with a graphics card passed through keeps all its memory until it ends. The card may write to any of it, so the
  balloon gives nothing back, although Windows then shows less. Crucible offers no resizing for it while it runs.
- When a VM ends, the others may grow again.

Example with 32 GB for VMs: one runs with 16 GB, and two more with 12 GB each are to start. That does not fit. The first
goes down to 8 GB if its programs allow it, and the new ones start with 12 GB each.

Processors need no such plan: VMs may share the cores, with a higher weight for reserved ones. Disks can grow while a VM
runs and are not shrunk. A graphics card that is passed through belongs to one VM at a time, and Linux has it only while no
VM does.

## Templates instead of entries

Today every VM is entered by hand under Machines. In future a machine has **templates**: how Windows is set up, which
programs are in it, and sizes to choose from, such as small, large, and large with the graphics card. The user prepares a
template once. "Work on" and "Continue on" then offer "Windows", and Crucible makes a copy, gives it a name, reads its
address from libvirt and adds its access. Copies are listed below their template while they exist.

A template has a name and a collection of names for its copies. The template is Bob, the original, and its copies are his
cousins: Rob, Bobby, Robin and so on. A new copy gets a random name that no other VM of the machine has, and keeps it until
it is deleted. Then the name is free again. When all are taken, a number follows, as in `rob-2`. The user can change the
collection and rename a copy. The name is also that of the computer in Windows, so it has at most 15 letters, digits and
hyphens. Lists show the template beside it, as in "Rob · Bob's cousin", and agents are told both.

A template does not change while copies of it exist, since they only hold what differs. To update it, Crucible makes a new
version, and old copies stay with theirs until they are deleted. VMs entered by hand keep working.

A desktop on Linux itself is fine beside all that. It must not hold the graphics card when a VM is to get it, so it runs on
a virtual screen, or its session ends first.

## What is in a template

Everything that work needs, so that a copy is ready when it answers:

- Windows 11 with all updates, the virtio drivers and the guest agent, the SSH server, long paths, no sleep.
- Git, GitHub CLI, Rust, the C++ build tools with the Windows SDK, CMake, Node, Python, and a browser.
- Crucible with its daemon, and the programs of the agents.
- **No sign-ins and no secrets.** Copies of one sign-in can lock each other out, and whoever gets the disk would have them.
  Agents can work in a copy from outside through "Work on", which needs no sign-in there.

A script builds the template from the installation medium, so that it can be made again and does not depend on what
somebody once clicked. A check at the end builds a small Rust program and starts Crucible.

## Keeping templates up to date

"Update all" in Crucible already takes the app, the agents and the other computers along. Templates and copies join it.

- **One press:** Crucible starts a new version of the template, updates it, runs the check and only then uses it for new
  copies. If the check fails, the version before stays and Crucible says what went wrong. Nobody has to open Windows.
- **What is updated:** Windows, Git, the build tools, Rust, Node, the agents and Crucible. The page shows for each what is there
  and what is new. Holding single ones at a
  version is still missing.
- **Crucible comes from the user's own installation,** in the same version, also when it is a build that was never released. So
  window and daemon always fit together, and nothing has to be downloaded again for each VM.
- **Copies that run** get Crucible and the agents right away, once no agent works in them. The big things stay as they are
  until the copy is made anew. Copies of an older version are marked.
- **A machine that is off stays off.** What is new waits, the page says so, and it is done after the next start, once the machine
  is on anyway and has memory to spare. Work that the user starts goes first.
- **Pressing "Update"** while the machine is off wakes it, updates everything and turns it off again. It stays on if in the
  meantime a VM was started, an agent or a reserved server works there, or somebody looks at its screen. It also stays on if
  the update failed and the user has to see why.
- Old versions go when no copy needs them any more.

## The computer itself

- **Ubuntu stays.** It is current, and virtual machines, graphics card and access already work there. Another
  distribution would bring the same KVM and libvirt and cost the whole setup again.
- **Hyprland** with the ready-made design Dux instead of Xfce, on a virtual screen. It needs the graphics card, so its session ends
  before a VM gets the card, and starts again afterwards. Xfce on the processor stays as the way in meanwhile.

## The screen from afar

The window shows it over RDP where there is a server for it, and over VNC elsewhere.

1. **RDP** for Windows and Linux: compressed pictures and a desktop that takes on the size and the scale of the window. Windows has a
   server for it. On Hyprland it is [hypr-rdp](https://github.com/MuNeNiCK/hypr-rdp), which needs Hyprland 0.54 or newer.
   `crates/rdp` draws it in the window with [IronRDP](https://github.com/Devolutions/IronRDP). The daemon only passes the bytes on.
2. It listens for the machine itself only, and no port is opened. Crucible comes in through SSH, so the key of SSH says which
   computer that is, and the certificate of the RDP server is not looked at. Windows makes itself a new one twice a year.
3. Nobody types a password. A copy of a template gets one when somebody looks at it for the first time, and the daemon keeps it
   in `machines.json`. On a machine with hypr-rdp, the daemon reads it from the settings of that server. For their own Windows, in
   a VM or as the machine itself, the user enters user and password once, or where a password manager has it. Nothing is changed
   there, so Remote Desktop must be on. A VM that lets nobody in over SSH is reached from its machine, if its firewall lets that
   through. If signing in fails, the window says why and shows VNC.
4. While somebody looks at a copy over RDP, Windows shows only its lock screen on VNC, which is the one that agents see. The
   daemon tells them so instead of taking a picture or using it. A task in the copy brings the desktop back there once nobody looks any more.
5. **VNC** stays for machines without RDP, and from libvirt for the time in which Windows installs itself or does not start. It
   sends raw pixels, about 8 MB for each full picture at 1920 × 1080.
6. A window of its own: the screen can be pulled out of Crucible and put on another monitor, one window for each VM, with full
   screen. Closing it does not end the VM. It opens again where it stood, and the first one of a new VM where the last one
   of any stood.
7. Text, pictures and files can be copied both ways. What was copied here is offered to the desktop once the user looks at it, and
   only goes over when somebody pastes there. What is copied there comes at once.
   Files from here are read when they are pasted. Files from there come at once up to 100 MB, and else once the user presses a
   button. They lie in the folder `copied` beside the settings for a day, as a clipboard only knows where files are.
8. What is played there is heard here, as plain samples, about 0.2 s later. Windows only sends sound to a client that also
   opens the channel for devices, so that one is open and offers none.
9. The shortcuts that the system here keeps for itself, such as those with the Windows key, go there while the desktop has the
   keyboard. Ctrl+Alt+Home gives it back.
10. Sound, the shared clipboard, these shortcuts, how large things are there and whether every pixel is sent are set on the
    page of the machines, and an open screen follows at once. hypr-rdp takes no notice of how large things are to be.
11. Up to 60 pictures a second. Windows sends 30 by itself, so a copy gets `DWMFRAMEINTERVAL` when it lets somebody in for the
    first time. hypr-rdp has no encoder for graphics cards of NVIDIA, and H.264 on the processor takes a whole core for 9 to 15
    pictures a second. So it is set to `egfx_codec = "clearcodec"` there, which sends what changed without loss. That takes more of
    the network: 26 Mbit/s for windows that move, and over 500 if every pixel changes all the time.

## Settings of a machine

Today they hold the ways to it (SSH, Wake-on-LAN, screen, libvirt), the VMs entered by hand and what agents may do. Added:

- **Overview:** processors, memory, disks, graphics card and who has it, system and pending updates.
- **Templates:** create, check, renew, delete. Sizes to choose from.
- **VMs:** create, resize, copy, delete, start with the machine, minimum and maximum of memory, graphics card.
- **Limits:** memory that Linux keeps, how many VMs agents may have and how large, when unused ones shut down.
- **Power:** when to turn the machine off by itself, never while a VM, an agent or a reserved server runs.

## Steps

### 1. The template

- The script above, a VM made by it, and the check.

**Done when:** a copy builds Crucible without anything being installed by hand.

### 2. VMs from templates in Crucible

- Templates, copies, sizes and updates in the daemon and in the settings of the machine. Deleting asks, and names work that was not
  pushed.
- Agents get tools to create, resize and delete copies, with one permission that is off by default, and within the limits.
  They may change and delete only what an agent created.
- Every copy gets its own name and SSH host key, and needs its own Windows license.

**Done when:** an agent creates three Windows VMs, builds in all of them at the same time and removes them again.

### 3. Sharing memory while running

**Built.** The part on the machine is in `apps/daemon/src/machines/copies.sh`: `fits` finds room for one more, `balance` gives
memory back after a look. Both work under the lock that all changes to copies take.

- Minimum, maximum and "reserved" for each VM, and the rules above. The page of the machine shows who has how much.

**Done when:** the example above works, and a VM that needs its memory is left alone and named.

### 4. The better screen

**Built in part**, see [above](#the-screen-from-afar) for what is missing. The part of the daemon is in
`apps/daemon/src/machines/desktop.rs`.

**Done when:** writing in an editor on the remote desktop feels close to working locally, and copying works both ways.

### 5. "Continue on", with Windows as an environment

- **Built:** the menu of a thread lists computers, VMs and templates directly. What is off is woken, started or made first,
  and Crucible is set up there. Then the dialog of the handover opens (`apps/desktop/src/handing/fetch.rs`).
- **Built:** the daemon is found, set up and updated over SSH on Windows as well, also through the computer that a VM runs
  on. It goes on when the connection ends.
- **Built:** a VM of this computer's machines is an environment with one press. Its address is `@machine/vm`, and the window
  asks the daemon for the way there (`way_in`) before each new attempt.
- **Built:** the dialog of the handover signs the user in to an agent there. Its own program runs in a terminal on the copy, and
  the user opens its link in the browser here. Codex shows a code for that (`--device-auth`), since its usual way comes back to
  a server on the copy itself. The sign-in goes with the copy when that is deleted.

**Done when:** a thread moves into a Windows VM and goes on there while the first computer is off.

### 6. Agents choose the system

- **Built:** agents see the machines, VMs and templates that you let them use, and make copies for single commands.
- **Built:** an agent asks to move its own thread with `machine_continue_on`: where, why, and what comes first there. The
  user agrees with one press, since files and the conversation leave the computer.
- **Built:** an agent whose thread came from another computer asks to go back with `machine_go_back`. The dialog of the
  handover then offers to delete the VM once the thread has arrived (`apps/desktop/src/handing/left.rs`). That is chosen
  already if the VM was made for this thread. Work of others in it is found first, and then the user decides.

**Done when:** an agent on Linux notices that it needs Windows, gets a VM, builds there and gives it back.

## Check before building

- **Speed:** the same build in one large, well set up Windows VM and on Windows directly. If the VM is far slower, step 2
  has to be thought over.
- **Template:** whether a copy needs `sysprep`, or a new name and host key are enough. Which license the copies use.

## Measured

On 25 December 2026 on a computer with 8 cores and 32 GB, libvirt 12.0 and QEMU 10.2, with an idle Windows 11:

| What | Result |
|---|---|
| Thin copy of an installed Windows, from start to SSH | 14 s, 50 MB on the disk at first |
| Shrink from 16 to 8 GB without a graphics card | all 8 GB back, about 600 MB/s |
| Shrink from 16 to 10 GB while a program uses 6 GB of it all the time | 12 s, the program does not get slower, its longest pause is 0.1 s |
| Then ask for 7 GB | Windows stops at 9.1 GB by itself, the program goes on as before |
| Start a program with 4.5 GB in a VM that was shrunk to 3.5 GB | it runs, but some 300 times slower. Windows takes nothing back by itself, so the machine is safe |
| Give 6 GB back to a VM | about 120 MB/s, so it is done in parts of 20 s |
| Then start a second copy with 8 GB beside it | works, ready after 14 s |
| Shrink from 16 to 8 GB with the graphics card passed through | nothing back |
| Hand the graphics card from the desktop to a VM and back | 3 s there; the desktop is back by itself after the VM ends |
| Install the template: Windows, then all programs | about 31 min and 7 min |
| Build Crucible from nothing in the template, 12 processors and 16 GB | 6 min 16 s |
| Update a template that is current already, checks and new disk of 37 GB included | 2 min 35 s |
| Five updates of Windows, one of them the monthly one | about 16 min |
| First picture over RDP: Hyprland, a copy with Windows | 0.4 s, about 1 s |
| From a key to the picture that answers it, in a copy with Windows | 0.17 s in the middle |
| Pictures a second while things move, in a copy with Windows, 1920 × 1080 | 25 as Windows comes, 53 to 62 with `DWMFRAMEINTERVAL` |
| The same with 2560 × 1440 | 26 as Windows comes, 31 to 39 after it |
| The same on Hyprland, 1920 × 1080 and 2560 × 1440 | 15 and 9 with H.264, 59 and 60 with ClearCodec |
| Three copies with 8 GB each at the same time, each with its own name and SSH key | ready after 45 s, under 200 MB each |

Templates and sizes are for libvirt only. Both daemons, Rust and Blood, need every change to the protocol.
