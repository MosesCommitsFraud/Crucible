//! The tools that agents get for the machines, as far as the user allows it for each machine.

use std::path::Path;
use std::time::{Duration, Instant};

use crucible_proto::machine::{
    AGENT_MEMORY, AgentAccess, Answers, CopyOf, Doing, FoundScreen, Machine, MachineAct, MachineNow,
    MachineVm, Template, Used, VmPower, VmRuns,
};
use crucible_proto::{Failure, FailureKind, Onward, OwnTool, Reason};
use serde::Deserialize;
use serde_json::{Value, json};

use super::copies::Wanted;
use super::input::{Action, plan};
use super::remote::{Edit, Place};
use super::sight::{Sight, scale, taken};
use super::{Machines, no_ssh, seen, ssh, tell, unreachable, ways};

pub const LIST: &str = "machine_list";
pub const LOOK: &str = "machine_look";
pub const RUN: &str = "machine_run";
pub const READ: &str = "machine_read_file";
pub const WRITE: &str = "machine_write_file";
pub const WAKE: &str = "machine_wake";
pub const POWER: &str = "machine_power";
pub const VM_POWER: &str = "machine_vm_power";
pub const CREATE: &str = "machine_vm_create";
pub const RESIZE: &str = "machine_vm_resize";
pub const DELETE: &str = "machine_vm_delete";
pub const SHOT: &str = "machine_screenshot";
pub const USE: &str = "machine_use_screen";
pub const CONTINUE: &str = "machine_continue_on";
/// Not one of [`ALL`], since it needs no machine: it is there for threads that came from another computer.
pub const BACK: &str = "machine_go_back";

pub const ALL: [&str; 14] =
    [LIST, LOOK, RUN, READ, WRITE, WAKE, POWER, VM_POWER, CREATE, RESIZE, DELETE, SHOT, USE, CONTINUE];

const MOST_RUN: u64 = 600;
const MOST_ACTIONS: usize = 50;
/// How long a screen has to show what an action did.
const AFTER: Duration = Duration::from_millis(700);
/// How long libvirt has for a picture, and how large that may be.
const TAKING: Duration = Duration::from_secs(60);
const PICTURE: usize = 64 * 1024 * 1024;

/// What the user has to allow for a tool, and how it is told when they did not.
fn needed(tool: &str, may: AgentAccess) -> (bool, &'static str) {
    match tool {
        LIST => (may.any(), "know of"),
        LOOK | SHOT => (may.see, "see"),
        RUN | READ | WRITE => (may.run, "run commands on"),
        WAKE | POWER | VM_POWER => (may.power, "turn on or off"),
        CREATE | RESIZE | DELETE => (may.copies, "make or delete virtual machines on"),
        CONTINUE => (may.run || may.copies, "work on"),
        _ => (may.control, "use the mouse and keyboard of"),
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Asked {
    machine: String,
    vm: Option<String>,
    command: String,
    folder: Option<String>,
    seconds: Option<u64>,
    path: String,
    from: Option<usize>,
    lines: Option<usize>,
    text: Option<String>,
    edits: Option<Vec<Edit>>,
    act: String,
    actions: Vec<Action>,
    template: Option<String>,
    name: Option<String>,
    memory: Option<u32>,
    cpus: Option<u32>,
    unsaved: bool,
    share: bool,
    why: String,
    first: String,
}

/// What the tools that need memory say of that.
const SHARE: &str = "Let virtual machines that run give up memory that they do not need. Say so once you were told that \
                     it only fits then";

/// Tells an agent in words who has the memory that is missing.
fn in_words(machine: &Machine, failure: Failure) -> Failure {
    let others = super::copies::told_of(&failure.message);
    if others.is_empty() {
        return failure;
    }
    let needs = failure.reason == Some(Reason::NeedsMemory);
    let of = |(domain, has, then): &(&str, u32, u32)| {
        let vm = machine.vms.iter().find(|it| it.domain == *domain);
        let name = vm.map_or(*domain, |it| &it.name);
        if needs {
            format!("{name} from {has} to {then} MB")
        } else {
            format!("{name} needs {then} of its {has} MB")
        }
    };
    let others: Vec<String> = others.iter().map(of).collect();
    let first = failure.message.lines().next().unwrap_or_default();
    let then = if needs { ". Ask for it again with share set to true for that." } else { "." };
    Failure { message: format!("{first}: {}{then}", others.join(", ")), ..failure }
}

fn invalid(said: impl Into<String>) -> Failure {
    Failure::new(FailureKind::Invalid, said)
}

fn read(arguments: &Value) -> Result<Asked, Failure> {
    if arguments.is_null() {
        return Ok(Asked::default());
    }
    serde_json::from_value(arguments.clone()).map_err(|it| invalid(it.to_string()))
}

/// What a thread that came from another computer has besides.
pub fn back() -> OwnTool {
    OwnTool {
        name: BACK.into(),
        description: "Ask the user to let this thread go back to the computer that it came from, with its branch and all \
             changes. For when what needed this system is done. The thread only goes when your turn has ended, so end it \
             after that."
            .into(),
        schema: json!({
            "type": "object",
            "properties": {
                "why": { "type": "string", "description": "Why it goes back, for the user: one short sentence in their language" },
                "first": { "type": "string", "description": "What to do there first. The agent there gets it as a message, and knows what was said here" },
            },
            "required": ["why", "first"],
        }),
    }
}

/// That an agent wants to go back.
pub fn wants_back(arguments: &Value) -> Result<Onward, Failure> {
    let asked = read(arguments)?;
    let (why, first) = reasons(&asked)?;
    Ok(Onward { back: true, why, first, ..Onward::default() })
}

fn reasons(asked: &Asked) -> Result<(String, String), Failure> {
    let (why, first) = (asked.why.trim(), asked.first.trim());
    if why.is_empty() || first.is_empty() {
        return Err(invalid("say why, and what to do there first"));
    }
    Ok((why.into(), first.into()))
}

/// The tools of which at least one machine allows the use.
pub fn tools(may: &[AgentAccess]) -> Vec<OwnTool> {
    all().into_iter().filter(|tool| may.iter().any(|it| needed(&tool.name, *it).0)).collect()
}

/// All of them, as the agent sees them.
pub fn all() -> Vec<OwnTool> {
    let tool = |name: &str, description: &str, more: Value, required: &[&str]| {
        let machine = json!({ "type": "string", "description": "Its id or name, from machine_list" });
        let mut properties = json!({ "machine": machine });
        if let (Some(all), Value::Object(more)) = (properties.as_object_mut(), more) {
            all.extend(more);
        }
        let required: Vec<&str> = ["machine"].iter().chain(required).copied().collect();
        OwnTool {
            name: name.into(),
            description: description.into(),
            schema: json!({ "type": "object", "properties": properties, "required": required }),
        }
    };
    let guest = json!({ "type": "string", "description": "Inside of this virtual machine instead" });
    let screen = json!({ "type": "string", "description": "The virtual machine; left out, the machine's own desktop" });
    let path = json!({ "type": "string", "description": "The path there, from the home folder on" });
    let place = json!({ "type": "number", "description": "In pixels of the last picture" });
    vec![
        OwnTool {
            name: LIST.into(),
            description:
                "List the user's servers that agents may use, with their virtual machines, whether they \
                          are on, and what the user allows there."
                    .into(),
            schema: json!({ "type": "object", "properties": {} }),
        },
        tool(
            LOOK,
            "Look at a machine now: whether it is on, what it uses, and how its virtual machines are.",
            json!({}),
            &[],
        ),
        tool(
            RUN,
            "Run a command on a machine or in one of its virtual machines, over SSH and without a terminal: for the \
             login shell on Linux, for Windows PowerShell 5.1 on Windows. Start what takes long so that it goes on by \
             itself, and look at it later.",
            json!({
                "command": { "type": "string" },
                "vm": guest,
                "folder": { "type": "string", "description": "Where to run it; the home folder if left out" },
                "seconds": { "type": "integer", "description": "How long it may take, 60 if left out, at most 600" },
            }),
            &["command"],
        ),
        tool(
            READ,
            "Read a text file on a machine or in one of its virtual machines.",
            json!({
                "vm": guest, "path": path,
                "from": { "type": "integer", "description": "The first line, from 1" },
                "lines": { "type": "integer", "description": "How many" },
            }),
            &["path"],
        ),
        tool(
            WRITE,
            "Write a text file on a machine or in one of its virtual machines, whole or by edits. Folders are made.",
            json!({
                "vm": guest, "path": path,
                "text": { "type": "string", "description": "The whole file" },
                "edits": {
                    "type": "array",
                    "description": "Instead of text. Each old text has to be there exactly once",
                    "items": {
                        "type": "object",
                        "properties": { "old": { "type": "string" }, "new": { "type": "string" } },
                        "required": ["old", "new"],
                    },
                },
            }),
            &["path"],
        ),
        tool(
            WAKE,
            "Turn a machine on over the network and wait until it answers, at most 3 minutes.",
            json!({}),
            &[],
        ),
        tool(
            POWER,
            "Shut a machine down or start it again, its virtual machines first. The user is asked each time.",
            json!({ "act": { "type": "string", "enum": ["shut_down", "restart"] } }),
            &["act"],
        ),
        tool(
            VM_POWER,
            "Start a virtual machine of a machine, shut it down, start it again or pull its plug. The user is asked \
             each time, except for a start and for one that an agent made.",
            json!({
                "vm": { "type": "string", "description": "Its id or name" },
                "act": { "type": "string", "enum": ["start", "shut_down", "reboot", "power_off"] },
                "share": { "type": "boolean", "description": SHARE },
            }),
            &["vm", "act"],
        ),
        tool(
            CREATE,
            "Make a new virtual machine on a machine from one of its templates, with everything that the template has \
             installed. It gets a name of its own. Waits until commands can run in it, about a minute. Delete it once \
             your work there is pushed and nobody needs it.",
            json!({
                "template": { "type": "string", "description": "Its id or name; may be left out if there is only one" },
                "name": {
                    "type": "string",
                    "description": "1 to 15 small letters, digits and hyphens; best left out, then it gets one",
                },
                "memory": { "type": "integer", "description": "In MB; that of the template if left out" },
                "cpus": { "type": "integer", "description": "How many processors; as the template if left out" },
                "share": { "type": "boolean", "description": SHARE },
            }),
            &[],
        ),
        tool(
            RESIZE,
            "Give a virtual machine that an agent made another size. It has to be off.",
            json!({
                "vm": { "type": "string", "description": "Its id or name" },
                "memory": { "type": "integer", "description": "In MB; as it is if left out" },
                "cpus": { "type": "integer", "description": "How many processors; as it is if left out" },
            }),
            &["vm"],
        ),
        tool(
            DELETE,
            "Delete a virtual machine that an agent made, with everything in it. The user is asked each time. It stays \
             if there is work in it that was not pushed.",
            json!({
                "vm": { "type": "string", "description": "Its id or name" },
                "unsaved": { "type": "boolean", "description": "Delete it although work in it may be lost" },
            }),
            &["vm"],
        ),
        tool(
            SHOT,
            "Take a picture of the screen of a machine or a virtual machine, of one that runs also where no screen is named. \
             Gives the path of a PNG file to look at.",
            json!({ "vm": screen }),
            &[],
        ),
        tool(
            USE,
            "Use the mouse and keyboard of the screen of a machine or a virtual machine, one action after the other. \
             Gives a picture of the screen after that, if you may see it.",
            json!({
                "vm": screen,
                "actions": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "type": {
                                "type": "string",
                                "enum": ["move", "click", "drag", "scroll", "type", "key", "wait"],
                            },
                            "x": place, "y": place,
                            "to_x": { "type": "number", "description": "Where a drag ends" },
                            "to_y": { "type": "number" },
                            "button": { "type": "string", "enum": ["left", "middle", "right"] },
                            "double": { "type": "boolean" },
                            "dx": { "type": "integer", "description": "Steps of the wheel to the right" },
                            "dy": { "type": "integer", "description": "Steps of the wheel down" },
                            "text": { "type": "string", "description": "To type; a new line presses Enter" },
                            "keys": { "type": "string", "description": "Such as enter, ctrl+c, alt+f4 or win+r" },
                            "ms": { "type": "integer", "description": "How long to wait, at most 10000" },
                        },
                        "required": ["type"],
                    },
                },
            }),
            &["actions"],
        ),
        tool(
            CONTINUE,
            "Ask the user to let this thread go on on a machine, in one of its virtual machines or in a new one from a \
             template, with its branch and all changes. For work that needs that system for longer, such as Windows; for \
             single commands use machine_run. Crucible turns it on or makes it once the user agrees. The thread only \
             goes when your turn has ended, so end it after that.",
            json!({
                "vm": { "type": "string", "description": "In this virtual machine; its id or name" },
                "template": { "type": "string", "description": "In a new virtual machine from this template; its id or name" },
                "why": { "type": "string", "description": "What it needs there, for the user: one short sentence in their language" },
                "first": { "type": "string", "description": "What to do there first. The agent there gets it as a message, and knows what was said here" },
            }),
            &["why", "first"],
        ),
    ]
}

/// What the user is asked before it happens.
#[derive(Debug, PartialEq, Eq)]
pub struct Question {
    pub title: String,
    pub input: Value,
}

fn machine_act(act: &str) -> Result<MachineAct, Failure> {
    match act {
        "shut_down" => Ok(MachineAct::ShutDown),
        "restart" => Ok(MachineAct::Restart),
        _ => Err(invalid("act is shut_down or restart")),
    }
}

fn vm_act(act: &str) -> Result<VmPower, Failure> {
    match act {
        "start" => Ok(VmPower::Start),
        "shut_down" => Ok(VmPower::ShutDown),
        "reboot" => Ok(VmPower::Reboot),
        "power_off" => Ok(VmPower::PowerOff),
        _ => Err(invalid("act is start, shut_down, reboot or power_off")),
    }
}

fn is_called(asked: &str, id: &str, name: &str) -> bool {
    asked == id || asked.eq_ignore_ascii_case(name)
}

fn find_vm<'a>(machine: &'a Machine, asked: &str) -> Result<&'a MachineVm, Failure> {
    let asked = asked.trim();
    let found = machine.vms.iter().find(|it| is_called(asked, &it.id, &it.name) || it.domain == asked);
    found.ok_or_else(|| invalid(format!("{} has no virtual machine \"{asked}\"", machine.name)))
}

fn wanted_vm<'a>(machine: &'a Machine, asked: &Asked) -> Result<Option<&'a MachineVm>, Failure> {
    let asked = asked.vm.as_deref().filter(|it| !it.trim().is_empty());
    asked.map(|it| find_vm(machine, it)).transpose()
}

/// One that an agent made, which agents may change and delete.
fn own_vm<'a>(machine: &'a Machine, asked: &Asked) -> Result<(&'a MachineVm, &'a CopyOf), Failure> {
    let vm = find_vm(machine, asked.vm.as_deref().unwrap_or_default())?;
    let own = vm.copy.as_ref().filter(|it| it.by_agent);
    let said = || format!("{} was not made by an agent, so only the user can change or delete it.", vm.name);
    own.map(|it| (vm, it)).ok_or_else(|| Failure::new(FailureKind::NotAllowed, said()))
}

/// The memory that was asked for, if the user lets agents have so much.
fn fair(machine: &Machine, memory: u32) -> Result<u32, Failure> {
    let most = machine.agents.most_memory.unwrap_or(AGENT_MEMORY);
    if memory <= most {
        return Ok(memory);
    }
    Err(invalid(format!(
        "The user lets agents use at most {most} MB for a virtual machine on {}.",
        machine.name
    )))
}

fn wanted_template<'a>(machine: &'a Machine, asked: &Asked) -> Result<&'a Template, Failure> {
    let wanted = asked.template.as_deref().map(str::trim).filter(|it| !it.is_empty());
    let found = match wanted {
        Some(wanted) => machine.templates.iter().find(|it| is_called(wanted, &it.id, &it.name)),
        None if machine.templates.len() == 1 => machine.templates.first(),
        None => None,
    };
    let names: Vec<&str> = machine.templates.iter().map(|it| it.name.as_str()).collect();
    let said = match names.as_slice() {
        [] => format!("The user set up no templates on {}.", machine.name),
        all => format!("The templates on {} are: {}.", machine.name, all.join(", ")),
    };
    found.ok_or_else(|| invalid(said))
}

impl Machines {
    /// What the user allows agents, for each machine.
    pub fn access(&self) -> Vec<AgentAccess> {
        self.lock().all.iter().map(|it| it.agents).collect()
    }

    /// The machine asked for, if the user allows agents to do that with it.
    fn allowed(&self, tool: &str, asked: &Asked) -> Result<Machine, Failure> {
        let wanted = asked.machine.trim();
        let inner = self.lock();
        let found = inner.all.iter().find(|it| is_called(wanted, &it.id, &it.name) && it.agents.any());
        let machine = found.ok_or_else(|| invalid(format!("machine_list knows no machine \"{wanted}\"")))?;
        let (may, what) = needed(tool, machine.agents);
        if may {
            return Ok(machine.clone());
        }
        let said = format!(
            "The user does not let agents {what} {}. They can allow it in Crucible's settings under Machines.",
            machine.name
        );
        Err(Failure::new(FailureKind::NotAllowed, said))
    }

    /// What the user has to agree to first, if this use of a tool needs that.
    pub fn question(&self, tool: &str, arguments: &Value) -> Result<Option<Question>, Failure> {
        if !matches!(tool, POWER | VM_POWER | DELETE) {
            return Ok(None);
        }
        let asked = read(arguments)?;
        let machine = self.allowed(tool, &asked)?;
        let name = &machine.name;
        if tool == POWER {
            let title = match machine_act(&asked.act)? {
                MachineAct::Restart => format!("Restart {name} and the virtual machines running on it"),
                _ => format!("Shut down {name} and the virtual machines running on it"),
            };
            return Ok(Some(Question { title, input: json!({ "machine": name, "act": asked.act }) }));
        }
        if tool == DELETE {
            let vm = own_vm(&machine, &asked)?.0;
            let lost = if asked.unsaved { ", even if work in it is lost" } else { "" };
            let title = format!("Delete the virtual machine {} on {name}{lost}", vm.name);
            let input = json!({ "machine": name, "vm": vm.name, "unsaved": asked.unsaved });
            return Ok(Some(Question { title, input }));
        }
        let vm = find_vm(&machine, asked.vm.as_deref().unwrap_or_default())?;
        let what = match vm_act(&asked.act)? {
            // What agents made is theirs to use.
            _ if vm.copy.as_ref().is_some_and(|it| it.by_agent) => return Ok(None),
            VmPower::Start | VmPower::StartSharing => return Ok(None),
            VmPower::ShutDown => "Shut down",
            VmPower::Reboot => "Restart",
            VmPower::PowerOff => "Force off",
        };
        let title = format!("{what} the virtual machine {} on {name}", vm.name);
        Ok(Some(Question { title, input: json!({ "machine": name, "vm": vm.name, "act": asked.act }) }))
    }

    /// Where an agent wants to go on, and what that is called.
    pub fn onward(&self, arguments: &Value) -> Result<(Onward, String), Failure> {
        let asked = read(arguments)?;
        let machine = self.allowed(CONTINUE, &asked)?;
        let (why, first) = reasons(&asked)?;
        let vm = wanted_vm(&machine, &asked)?;
        let new = asked.template.as_deref().is_some_and(|it| !it.trim().is_empty());
        let template = if new { Some(wanted_template(&machine, &asked)?) } else { None };
        let name = match (vm, template) {
            (Some(_), Some(_)) => return Err(invalid("give either vm or template")),
            (Some(vm), None) if vm.guest.is_none() => {
                let said = format!("Crucible has no way into {}, so no thread can go on there.", vm.name);
                return Err(Failure::new(FailureKind::Conflict, said));
            }
            (Some(vm), None) => format!("{} on {}", vm.name, machine.name),
            (None, Some(template)) => format!("a new copy of {} on {}", template.name, machine.name),
            (None, None) => machine.name.clone(),
        };
        let to = Onward {
            machine: machine.id.clone(),
            vm: vm.map(|it| it.id.clone()),
            template: template.map(|it| it.id.clone()),
            back: false,
            why,
            first,
        };
        Ok((to, name))
    }

    /// Uses one of [`ALL`]. Pictures are kept in `shots`.
    pub async fn tool(&self, tool: &str, arguments: &Value, shots: &Path) -> Result<String, Failure> {
        if tool == LIST {
            return Ok(self.told());
        }
        let asked = read(arguments)?;
        let machine = self.allowed(tool, &asked)?;
        let id = machine.id.clone();
        match tool {
            LOOK => {
                self.act(&id, MachineAct::Look).await?;
                let now = self.lock().now(Instant::now());
                let now = now.iter().find(|it| it.machine.id == id).ok_or(Reason::NoMachine)?;
                Ok(said(now))
            }
            RUN => {
                if asked.command.trim().is_empty() {
                    return Err(invalid("the command is empty"));
                }
                let time = Duration::from_secs(asked.seconds.unwrap_or(60).clamp(1, MOST_RUN));
                self.place(&machine, &asked).await?.run(&asked.command, asked.folder.as_deref(), time).await
            }
            READ | WRITE if asked.path.trim().is_empty() => Err(invalid("the path is empty")),
            READ => {
                let place = self.place(&machine, &asked).await?;
                place.read(&asked.path, asked.from.unwrap_or(1), asked.lines).await
            }
            WRITE => match (&asked.text, &asked.edits) {
                (Some(text), None) => self.place(&machine, &asked).await?.write(&asked.path, text).await,
                (None, Some(edits)) if !edits.is_empty() => {
                    self.place(&machine, &asked).await?.edit(&asked.path, edits).await
                }
                _ => Err(invalid("give either text or edits")),
            },
            WAKE => {
                if machine.wake.is_none() {
                    let said = "The user set up no way to turn it on. Ask them to do it.";
                    return Err(Failure::new(FailureKind::Conflict, said));
                }
                self.act(&id, MachineAct::Wake).await?;
                Ok(format!("{} is on.", machine.name))
            }
            POWER => {
                let act = machine_act(&asked.act)?;
                let what = if act == MachineAct::Restart { "starts again" } else { "shuts down" };
                self.act(&id, act).await?;
                Ok(format!("{} {what}.", machine.name))
            }
            VM_POWER => {
                let vm = find_vm(&machine, asked.vm.as_deref().unwrap_or_default())?;
                let act = match vm_act(&asked.act)? {
                    VmPower::Start if asked.share => VmPower::StartSharing,
                    act => act,
                };
                let act = MachineAct::Vm { vm: vm.id.clone(), act };
                self.act_for(&id, act, true).await.map_err(|it| in_words(&machine, it))?;
                Ok(format!("Done: {} {}. machine_look says how it is.", asked.act, vm.name))
            }
            CREATE => {
                let template = wanted_template(&machine, &asked)?;
                let memory = fair(&machine, asked.memory.unwrap_or(template.memory))?;
                let wanted = Wanted {
                    template: template.id.clone(),
                    name: asked.name.clone(),
                    memory: Some(memory),
                    cpus: asked.cpus,
                    by_agent: true,
                    share: asked.share,
                };
                let vm = self.copy(&id, wanted).await.map_err(|it| in_words(&machine, it))?;
                Ok(format!(
                    "{} ({}) is ready on {}: a copy of {} with {memory} MB of memory. Delete it once nobody needs it.",
                    vm.name, vm.id, machine.name, template.name
                ))
            }
            RESIZE => {
                let (vm, copy) = own_vm(&machine, &asked)?;
                let memory = fair(&machine, asked.memory.unwrap_or(copy.memory))?;
                let cpus = asked.cpus.unwrap_or(copy.cpus);
                let how = |it: &mut CopyOf| {
                    (it.memory, it.cpus) = (memory, cpus);
                    (it.least, it.now) = (it.least.map(|it| it.min(memory)), it.now.map(|it| it.min(memory)));
                };
                self.resize(&id, &vm.id, how).await?;
                Ok(format!(
                    "{} has {memory} MB of memory and {cpus} processors from its next start on.",
                    vm.name
                ))
            }
            DELETE => {
                let vm = own_vm(&machine, &asked)?.0;
                self.delete(&id, &vm.id, asked.unsaved, None).await?;
                Ok(format!("{} is deleted.", vm.name))
            }
            SHOT => {
                let vm = wanted_vm(&machine, &asked)?;
                self.sees(&machine, vm)?;
                keep(&self.picture(&machine, vm).await?, &machine, vm, shots)
            }
            _ => self.use_screen(&machine, &asked, shots).await,
        }
    }

    async fn use_screen(&self, machine: &Machine, asked: &Asked, shots: &Path) -> Result<String, Failure> {
        if asked.actions.is_empty() || asked.actions.len() > MOST_ACTIONS {
            return Err(invalid(format!("give 1 to {MOST_ACTIONS} actions")));
        }
        let vm = wanted_vm(machine, asked)?;
        let spot = (machine.id.clone(), vm.map(|it| it.id.clone()));
        self.sees(machine, vm)?;
        self.agent_uses(&spot)?;
        let mut sight = Sight::open(self.screen(&spot.0, spot.1.as_deref()).await?).await?;
        let size = sight.size();
        // Nothing happens if one of them cannot be done.
        let steps = asked.actions.iter().map(|it| plan(std::slice::from_ref(it), size, scale(size)));
        let steps = steps.collect::<Result<Vec<_>, _>>().map_err(invalid)?;
        for (at, steps) in steps.iter().enumerate() {
            let taken = self.agent_uses(&spot);
            taken
                .map_err(|it| Failure::new(it.kind, format!("{} Done so far: {at} actions.", it.message)))?;
            sight.act(steps).await?;
        }
        let done = format!("Did {} actions.", steps.len());
        if !machine.agents.see {
            return Ok(done);
        }
        Ok(format!("{done} {}", keep(&sight.picture(AFTER).await?, machine, vm, shots)?))
    }

    fn sees(&self, machine: &Machine, vm: Option<&MachineVm>) -> Result<(), Failure> {
        if vm.is_some_and(|it| self.is_locked(machine, it)) {
            let said = "The user is at this desktop right now, and its own screen only shows where to sign in \
                        meanwhile. Wait until they close it, or ask them.";
            return Err(Failure::new(FailureKind::Conflict, said));
        }
        Ok(())
    }

    /// A PNG of what a screen shows. Libvirt can take one of a virtual machine that shows itself in no other way.
    async fn picture(&self, machine: &Machine, vm: Option<&MachineVm>) -> Result<Vec<u8>, Failure> {
        let shown = async {
            let screen = self.screen(&machine.id, vm.map(|it| it.id.as_str())).await?;
            Sight::open(screen).await?.picture(Duration::ZERO).await
        };
        match (shown.await, vm) {
            (Err(why), Some(vm)) => {
                let has_none = why.reason == Some(Reason::NoMachineScreen);
                still(machine, vm).await.map_err(|it| if has_none { it } else { why })
            }
            (shown, _) => shown,
        }
    }

    /// Where commands and files go: the machine, or one of its guests.
    async fn place(&self, machine: &Machine, asked: &Asked) -> Result<Place, Failure> {
        let Some(vm) = wanted_vm(machine, asked)? else {
            return Ok(Place { way: ways::machine(machine, 10), windows: false, name: machine.name.clone() });
        };
        let no_way = |why: &str| Failure::new(FailureKind::Conflict, format!("{} {why}", vm.name));
        let guest = vm.guest.as_ref();
        let guest = guest.ok_or_else(|| {
            no_way(
                "has no guest access in Crucible's settings under Machines, so nothing can run inside of it",
            )
        })?;
        // It may have another address since the last start.
        let found = match &guest.address {
            Some(_) => None,
            None => {
                let said = tell(machine, &ways::address_of(machine, vm), super::SCREEN).await?;
                Some(seen::address(&said).ok_or_else(|| no_way("has no address: is it running?"))?)
            }
        };
        let way = ways::guest(machine, vm, found.as_deref(), 10).ok_or(Reason::NoMachine)?;
        Ok(Place { way, windows: guest.windows, name: vm.name.clone() })
    }

    /// What `machine_list` tells: only machines that the user lets agents use.
    fn told(&self) -> String {
        let all = self.all(false);
        let lines: Vec<String> = all.iter().filter(|it| it.machine.agents.any()).map(said).collect();
        if lines.is_empty() { "The user lets agents use no machine.".into() } else { lines.join("\n\n") }
    }
}

/// What libvirt sees of a virtual machine.
async fn still(machine: &Machine, vm: &MachineVm) -> Result<Vec<u8>, Failure> {
    let way = ways::machine(machine, 10);
    let said = ssh::run(&way, &ways::picture(machine, vm), None, TAKING, PICTURE + 1).await;
    let said = said.map_err(|it| no_ssh(&it))?;
    let failed = |why: String| Failure::new(FailureKind::Conflict, why);
    match said.code {
        Some(0) if said.out.len() > PICTURE => {
            Err(failed(format!("The picture of {} is too large.", vm.name)))
        }
        Some(0) => {
            let png = tokio::task::spawn_blocking(move || taken(&said.out)).await;
            let odd = || failed(format!("What libvirt sent for {} is no picture.", vm.name));
            png.ok().flatten().ok_or_else(odd)
        }
        Some(ssh::NO_WAY) => Err(unreachable(&said.complaint())),
        Some(_) => {
            let why = seen::trouble(&said.complaint());
            Err(failed(format!("There is no picture of {}: {why} Is it running?", vm.name)))
        }
        None => Err(Reason::NoAnswer.into()),
    }
}

/// Puts a picture where the agent can look at it, and says where.
fn keep(png: &[u8], machine: &Machine, vm: Option<&MachineVm>, shots: &Path) -> Result<String, Failure> {
    let failed = |it: std::io::Error| Failure::new(FailureKind::Internal, it.to_string());
    std::fs::create_dir_all(shots).map_err(failed)?;
    let path = shots.join(format!("machine-{}-{}.png", machine.id, crate::engine::now()));
    std::fs::write(&path, png).map_err(failed)?;
    let name = vm.map_or(&machine.name, |it| &it.name);
    Ok(format!("The picture of {name} is in {}. Look at it with your tool for images.", path.display()))
}

fn doing(it: Doing) -> &'static str {
    match it {
        Doing::Starting => "starting",
        Doing::Stopping => "shutting down",
        Doing::Creating => "being made",
        Doing::Deleting => "being deleted",
        _ => "restarting",
    }
}

fn runs(it: VmRuns) -> &'static str {
    match it {
        VmRuns::Running => "running",
        VmRuns::Paused => "paused",
        VmRuns::Off => "off",
        VmRuns::Stopping => "shutting down",
        VmRuns::Crashed => "crashed",
        VmRuns::Asleep => "asleep",
        VmRuns::Unknown => "not known",
    }
}

fn used(it: &Used) -> String {
    let mut parts = Vec::new();
    if let Some(cpu) = it.cpu {
        parts.push(format!("processors {cpu:.0} % of {}", it.cpus.unwrap_or(1)));
    }
    let bytes = crate::own::bytes;
    if let (Some(all), Some(free)) = (it.memory, it.memory_free) {
        parts.push(format!("{} of {} memory free", bytes(free), bytes(all)));
    }
    if let (Some(all), Some(free)) = (it.disk, it.disk_free) {
        parts.push(format!("{} of {} disk free", bytes(free), bytes(all)));
    }
    parts.extend(it.cards.iter().map(|card| match card.busy {
        Some(busy) => format!("{} at {busy:.0} %", card.name),
        None => card.name.clone(),
    }));
    parts.join(", ")
}

/// A machine in words, as far as the user lets agents see it.
fn said(it: &MachineNow) -> String {
    let (machine, may) = (&it.machine, it.machine.agents);
    let allowed = [
        (may.see, "see it"),
        (may.run, "run commands"),
        (may.power, "turn it on and off"),
        (may.control, "use mouse and keyboard"),
        (may.copies, "make and delete virtual machines"),
    ];
    let allowed: Vec<&str> = allowed.iter().filter(|it| it.0).map(|it| it.1).collect();
    let mut said = vec![format!("{} ({}). You may: {}.", machine.name, machine.id, allowed.join(", "))];
    let seen = it.seen.as_ref().filter(|_| may.see);
    if may.see {
        let state = match (it.doing, seen.map(|it| it.answers)) {
            (Some(what), _) => doing(what).to_owned(),
            (_, None) => "not looked at yet, use machine_look".into(),
            (_, Some(Answers::Yes)) => "on".into(),
            (_, Some(Answers::No)) => "does not answer, so it is off or away".into(),
            (_, Some(_)) => {
                let why = seen.and_then(|it| it.why.clone()).unwrap_or_default();
                format!("on, but does not let Crucible in: {why}")
            }
        };
        said.push(format!("State: {state}."));
        if let Some(host) = seen.and_then(|it| it.host.as_ref()) {
            said.push(format!("System: {}. In use: {}.", host.system, used(&host.used)));
            if host.screen.is_some() || machine.screen.is_some() {
                said.push("It has a desktop to see.".into());
            }
        }
    }
    for vm in &machine.vms {
        let mut line = format!("- Virtual machine {} ({})", vm.name, vm.id);
        let now = seen.and_then(|it| it.vms.iter().find(|it| it.id.as_ref() == Some(&vm.id)));
        if let Some(now) = now {
            let state = it.vms_doing.get(&vm.id).map_or(runs(now.runs), |it| doing(*it));
            line.push_str(&format!(": {state}"));
            if now.screen != FoundScreen::None || vm.screen.is_some() {
                line.push_str(", has a screen");
            }
        }
        line.push_str(match &vm.guest {
            Some(guest) if guest.windows => ", commands can run inside (Windows)",
            Some(_) => ", commands can run inside (Linux)",
            None => ", no commands inside",
        });
        if let Some(copy) = &vm.copy {
            let template = machine.templates.iter().find(|it| it.id == copy.template);
            let template = template.map_or(&copy.template, |it| &it.name);
            let who = if copy.by_agent { "made by an agent" } else { "made by the user" };
            line.push_str(&format!(
                ", a copy of {template} with {} MB and {} processors, {who}",
                copy.memory, copy.cpus
            ));
            // It may have given some up for others.
            let has = now.filter(|it| it.runs == VmRuns::Running).and_then(|it| it.used.memory);
            if let Some(has) = has.map(|it| it >> 20).filter(|it| *it < copy.memory.into()) {
                line.push_str(&format!(", {has} MB of them now"));
            }
        }
        said.push(line);
    }
    for it in machine.templates.iter().filter(|_| may.copies) {
        let size = format!("{} MB and {} processors", it.memory, it.cpus);
        said.push(format!("- Template {} ({}): a copy has {size} unless you say otherwise", it.name, it.id));
    }
    said.join("\n")
}

#[cfg(test)]
mod tests {
    use crucible_proto::machine::{Guest, SshWay};

    use super::*;

    #[test]
    fn an_agent_is_told_who_has_the_memory() {
        let vm = MachineVm { name: "Rob".into(), domain: "rob".into(), ..MachineVm::default() };
        let machine = Machine { vms: vec![vm], ..Machine::default() };
        let said = |reason: Reason, message: &str| {
            in_words(&machine, Failure { message: message.into(), ..reason.into() }).message
        };
        assert_eq!(
            said(Reason::NeedsMemory, "It fits then\nrob|16384|8448\neve|8192|4096"),
            "It fits then: Rob from 16384 to 8448 MB, eve from 8192 to 4096 MB. Ask for it again with share set to \
             true for that."
        );
        assert_eq!(
            said(Reason::MachineFull, "Too little\nrob|16384|9000"),
            "Too little: Rob needs 9000 of its 16384 MB."
        );
        assert_eq!(said(Reason::MachineFull, "Too little"), "Too little");
    }

    fn machines(agents: AgentAccess) -> Machines {
        let vm = MachineVm {
            id: "win".into(),
            name: "Windows".into(),
            domain: "win11".into(),
            ..MachineVm::default()
        };
        let all = Machines::in_memory();
        let ssh = SshWay { target: "nobody.invalid".into(), ..SshWay::default() };
        let atlas = Machine {
            id: "atlas".into(),
            name: "Atlas".into(),
            ssh,
            agents,
            vms: vec![vm],
            ..Machine::default()
        };
        all.save(atlas.clone()).unwrap();
        let hidden =
            Machine { id: "own".into(), name: "Own".into(), agents: AgentAccess::default(), ..atlas };
        all.save(hidden).unwrap();
        all
    }

    fn names(tools: &[OwnTool]) -> Vec<&str> {
        tools.iter().map(|it| it.name.as_str()).collect()
    }

    #[test]
    fn a_tool_is_there_once_a_machine_allows_it() {
        assert!(tools(&[AgentAccess::default()]).is_empty());
        let see = AgentAccess { see: true, ..AgentAccess::default() };
        assert_eq!(names(&tools(&[see])), [LIST, LOOK, SHOT]);
        let power = AgentAccess { power: true, ..AgentAccess::default() };
        assert_eq!(names(&tools(&[see, power])), [LIST, LOOK, WAKE, POWER, VM_POWER, SHOT]);
        let all = AgentAccess { see: true, run: true, power: true, control: true, copies: true, ..see };
        assert_eq!(names(&tools(&[all])), ALL);
    }

    #[test]
    fn a_thread_can_only_go_on_where_there_is_a_way_in() {
        let all = machines(AgentAccess { run: true, ..AgentAccess::default() });
        let to = |more: Value| {
            let mut asked = json!({ "machine": "Atlas", "why": "It needs Windows.", "first": "Build it." });
            asked.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            all.onward(&asked)
        };
        let (it, name) = to(json!({})).unwrap();
        assert_eq!((it.machine.as_str(), it.vm, it.template, name.as_str()), ("atlas", None, None, "Atlas"));
        assert!(to(json!({ "vm": "nowhere" })).is_err() && to(json!({ "template": "nothing" })).is_err());
        assert!(to(json!({ "why": " " })).is_err() && to(json!({ "machine": "own" })).is_err());
        let sees = machines(AgentAccess { see: true, ..AgentAccess::default() });
        let refused = sees.onward(&json!({ "machine": "Atlas", "why": "a", "first": "b" })).unwrap_err();
        assert_eq!(refused.kind, FailureKind::NotAllowed);
    }

    #[tokio::test]
    async fn only_what_the_user_allows_is_done() {
        let all = machines(AgentAccess { power: true, ..AgentAccess::default() });
        let folder = tempfile::tempdir().unwrap();
        for tool in [LOOK, RUN, READ, WRITE, SHOT, USE] {
            let refused = all.tool(tool, &json!({ "machine": "Atlas" }), folder.path()).await.unwrap_err();
            assert_eq!(refused.kind, FailureKind::NotAllowed, "{tool}");
        }
        // One without any access is not even known.
        let hidden = all.tool(WAKE, &json!({ "machine": "own" }), folder.path()).await.unwrap_err();
        assert!(hidden.message.contains("knows no machine"), "{}", hidden.message);
        let told = all.told();
        assert!(
            told.contains("Atlas (atlas). You may: turn it on and off.") && !told.contains("Own"),
            "{told}"
        );
        assert!(!told.contains("State"), "{told}");
    }

    #[test]
    fn the_user_is_asked_before_anything_goes_off() {
        let all = machines(AgentAccess { power: true, ..AgentAccess::default() });
        let title = |tool: &str, arguments: Value| {
            all.question(tool, &arguments).map(|it| it.map(|it| it.title)).map_err(|it| it.kind)
        };
        let off = title(POWER, json!({ "machine": "atlas", "act": "shut_down" })).unwrap().unwrap();
        assert_eq!(off, "Shut down Atlas and the virtual machines running on it");
        let vm = |act: &str| title(VM_POWER, json!({ "machine": "atlas", "vm": "win11", "act": act }));
        assert_eq!(vm("start"), Ok(None));
        assert_eq!(vm("power_off").unwrap().unwrap(), "Force off the virtual machine Windows on Atlas");
        assert_eq!(vm("explode"), Err(FailureKind::Invalid));
        assert_eq!(title(WAKE, json!({ "machine": "atlas" })), Ok(None));
        let none = machines(AgentAccess::default());
        let refused = none.question(POWER, &json!({ "machine": "atlas", "act": "restart" }));
        assert!(refused.is_err());
    }

    #[tokio::test]
    async fn agents_only_change_what_agents_made() {
        let may =
            AgentAccess { copies: true, power: true, most_memory: Some(8192), ..AgentAccess::default() };
        let all = machines(may);
        let mut atlas = all.get("atlas").unwrap();
        let copy = CopyOf { template: "bob".into(), memory: 4096, cpus: 2, ..CopyOf::default() };
        let vm = |id: &str, by_agent| MachineVm {
            id: id.into(),
            name: id.to_uppercase(),
            domain: id.into(),
            copy: Some(CopyOf { by_agent, ..copy.clone() }),
            ..MachineVm::default()
        };
        atlas.vms.extend([vm("rob", true), vm("eve", false)]);
        let guest = Guest { windows: true, ..Guest::default() };
        let bob = Template {
            id: "bob".into(),
            name: "Bob".into(),
            domain: "bob".into(),
            guest,
            ..Template::default()
        };
        atlas.templates = vec![Template { memory: 16384, cpus: 4, ..bob }];
        all.save(atlas).unwrap();
        let title = |vm: &str, unsaved: bool| {
            let asked = json!({ "machine": "atlas", "vm": vm, "unsaved": unsaved });
            all.question(DELETE, &asked).map(|it| it.unwrap().title).map_err(|it| it.kind)
        };
        assert_eq!(title("rob", false).unwrap(), "Delete the virtual machine ROB on Atlas");
        assert_eq!(
            title("rob", true).unwrap(),
            "Delete the virtual machine ROB on Atlas, even if work in it is lost"
        );
        assert_eq!(
            (title("eve", false), title("win", false)),
            (Err(FailureKind::NotAllowed), Err(FailureKind::NotAllowed))
        );
        let off = json!({ "machine": "atlas", "vm": "rob", "act": "power_off" });
        assert_eq!(all.question(VM_POWER, &off), Ok(None));
        let folder = tempfile::tempdir().unwrap();
        let tool = async |tool: &str, asked: Value| all.tool(tool, &asked, folder.path()).await.unwrap_err();
        let large = tool(CREATE, json!({ "machine": "atlas" })).await;
        assert!(large.message.contains("at most 8192 MB"), "{}", large.message);
        let none = tool(CREATE, json!({ "machine": "atlas", "template": "eve" })).await;
        assert_eq!(none.message, "The templates on Atlas are: Bob.");
        let large = tool(RESIZE, json!({ "machine": "atlas", "vm": "rob", "memory": 9000 })).await;
        assert!(large.message.contains("at most 8192 MB"), "{}", large.message);
        let told = all.told();
        assert!(
            told.contains(
                "ROB (rob), no commands inside, a copy of Bob with 4096 MB and 2 processors, made by an agent"
            ),
            "{told}"
        );
        assert!(told.contains("- Template Bob (bob): a copy has 16384 MB and 4 processors"), "{told}");
    }

    #[tokio::test]
    async fn an_agent_waits_while_the_user_has_control() {
        let all = machines(AgentAccess { control: true, ..AgentAccess::default() });
        let spot = ("atlas".to_owned(), None);
        let held = all.hold(spot.clone(), false);
        assert!(all.agent_uses(&spot).unwrap_err().message.contains("control"));
        assert!(all.agent_uses(&("atlas".into(), Some("win".into()))).is_ok());
        drop(held);
        assert!(all.agent_uses(&spot).is_ok());
        let machine = all.lock().all[0].clone();
        let vm = MachineVm {
            id: "win".into(),
            guest: Some(crucible_proto::machine::Guest { windows: true, ..Default::default() }),
            ..MachineVm::default()
        };
        let there = ("atlas".to_owned(), Some("win".to_owned()));
        let (plain, desktop) = (all.hold(there.clone(), false), all.hold(there.clone(), true));
        assert!(all.sees(&machine, Some(&vm)).unwrap_err().message.contains("sign in"));
        drop(desktop);
        assert!(all.sees(&machine, Some(&vm)).is_ok() && all.agent_uses(&there).is_err());
        drop(plain);
        let now = all.lock().now(Instant::now());
        assert_eq!(now[0].agent_uses, [None, Some("win".to_owned())]);
    }
}
