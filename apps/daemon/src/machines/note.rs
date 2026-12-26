//! What the agent of a thread is told when the user wants its work done on a machine.

use crucible_proto::WorkOn;
use crucible_proto::machine::Machine;

use super::Machines;
use super::agents::{READ, RUN, SHOT, USE, VM_POWER, WAKE, WRITE};

/// After the user brought the work back.
const BACK: &str =
    "(Note from the app: work on this computer again, not on a machine chosen earlier in this conversation.)";

impl Machines {
    /// What goes along with each message, so that no summary and no change of the agent loses it. `was_away` says that
    /// the agent may still think of a machine.
    pub fn note(&self, on: Option<&WorkOn>, was_away: bool) -> Option<String> {
        match on {
            Some(on) => Some(away(on, &self.lock().all)),
            None => was_away.then(|| BACK.to_owned()),
        }
    }
}

fn away(on: &WorkOn, all: &[Machine]) -> String {
    let machine = all.iter().find(|it| it.id == on.machine);
    let vm = on.vm.as_ref().map(|id| machine.and_then(|it| it.vms.iter().find(|it| it.id == *id)));
    let name = match (machine, vm) {
        (_, Some(Some(vm))) => &vm.name,
        (Some(machine), _) => &machine.name,
        _ => &on.machine,
    };
    let stop = |why: String| {
        format!(
            "(Note from the app: the user chose to work on {name}, but {why}. Tell them and stop. Do not do the work \
             on this computer instead.)"
        )
    };
    let (Some(machine), false) = (machine, matches!(vm, Some(None))) else {
        return stop("it is not in Crucible's settings under Machines any more".into());
    };
    if !machine.agents.run {
        let machine = &machine.name;
        return stop(format!(
            "agents may not run commands on {machine}, which the settings under Machines allow"
        ));
    }
    let vm = vm.flatten();
    let guest = vm.and_then(|it| it.guest.as_ref());
    if vm.is_some() && guest.is_none() {
        return stop("it has no guest access in the settings under Machines".into());
    }
    let windows = guest.is_some_and(|it| it.windows);
    let (target, named) = match vm {
        None => (format!("the machine {name}"), format!("machine \"{}\"", machine.id)),
        Some(vm) => (
            format!(
                "{name}, a virtual machine with {} on {}",
                if windows { "Windows" } else { "Linux" },
                machine.name
            ),
            format!("machine \"{}\" and vm \"{}\"", machine.id, vm.id),
        ),
    };
    let start = match (machine.agents.power, vm) {
        (false, _) => "If it is off, ask the user to start it.".to_owned(),
        (true, None) => format!("If it is off, start it with {WAKE}."),
        (true, Some(_)) => format!("If it is off, start it with {WAKE} and {VM_POWER}."),
    };
    let screen = if machine.agents.control {
        format!(" Use {SHOT} and {USE} when the work needs its screen, for example to try a program.")
    } else {
        String::new()
    };
    let (shell, long) = if windows {
        ("Windows PowerShell", "Invoke-CimMethod Win32_Process Create")
    } else {
        ("its login shell", "nohup")
    };
    format!(
        "(Note from the app: the user wants the work of this conversation done on {target}. Treat it as your computer: \
         run every command with {RUN}, which uses {shell}, and read and edit files with {READ} and {WRITE}, always with \
         {named}. Use the folder on this computer only to read the remote and the branch of its repository, and change \
         nothing in it. Clone or pull that repository there, and commit and push from there when the user wants that. \
         If a program that the work needs is missing there, ask the user before you install it. {start} A command may \
         take 60 seconds, or up to 600 if you say so. Start longer ones with {long}, writing to a file, so that they go \
         on by themselves.{screen} If you do not have these tools, tell the user and stop.)"
    )
}

#[cfg(test)]
mod tests {
    use crucible_proto::machine::{AgentAccess, Guest, MachineVm, SshWay};

    use super::*;

    fn note(on: (&str, Option<&str>), agents: AgentAccess) -> String {
        let vm = |id: &str, guest| MachineVm {
            id: id.into(),
            name: id.to_uppercase(),
            domain: id.into(),
            guest,
            ..MachineVm::default()
        };
        let guest = Guest { windows: true, user: Some("anna".into()), ..Guest::default() };
        let machine = Machine {
            id: "atlas".into(),
            name: "Atlas".into(),
            ssh: SshWay { target: "atlas".into(), ..SshWay::default() },
            vms: vec![vm("win", Some(guest)), vm("bare", None)],
            agents,
            ..Machine::default()
        };
        let all = Machines::in_memory();
        all.save(machine).unwrap();
        let on = WorkOn { machine: on.0.into(), vm: on.1.map(str::to_owned) };
        all.note(Some(&on), false).unwrap()
    }

    #[test]
    fn the_agent_works_where_the_user_wants_it() {
        let run = AgentAccess { run: true, ..AgentAccess::default() };
        let said = note(("atlas", None), run);
        assert!(said.contains("the machine Atlas") && said.contains("ask the user to start it"), "{said}");
        assert!(said.contains("nohup") && !said.contains(USE), "{said}");
        let all = AgentAccess { see: true, run: true, power: true, control: true, ..AgentAccess::default() };
        let said = note(("atlas", Some("win")), all);
        assert!(said.contains("WIN, a virtual machine with Windows on Atlas"), "{said}");
        assert!(said.contains("vm \"win\"") && said.contains(VM_POWER) && said.contains(USE), "{said}");
    }

    #[test]
    fn it_stops_where_it_may_not_work() {
        let run = AgentAccess { run: true, ..AgentAccess::default() };
        for (on, agents, why) in [
            (("gone", None), run, "gone, but it is not in"),
            (("atlas", Some("gone")), run, "not in Crucible's settings"),
            (("atlas", Some("bare")), run, "BARE, but it has no guest access"),
            (("atlas", None), AgentAccess::default(), "may not run commands on Atlas"),
        ] {
            let said = note(on, agents);
            assert!(said.contains(why) && said.contains("Tell them and stop"), "{said}");
        }
    }

    #[test]
    fn it_is_told_that_it_came_back() {
        let all = Machines::in_memory();
        assert_eq!(all.note(None, false), None);
        assert!(all.note(None, true).unwrap().contains("this computer again"));
    }
}
