//! Virtual machines that are made from a template, given another size and deleted again. The machine does the work with a
//! script, one copy after the other. Then the copy gets a name and keys of its own from inside.

use std::time::{Duration, Instant, SystemTime};

use crucible_proto::machine::{
    AGENT_COPIES, Answers, CPUS, CopyOf, Doing, MEMORY, Machine, MachineSeen, MachineVm, Template, copy_name,
};
use crucible_proto::{Failure, FailureKind, Reason};

use super::{LOOK_SIZE, Machines, SCREEN, no_ssh, seen, ssh, tell, unreachable, ways};

/// The machine may have others to make first.
const MAKING: Duration = Duration::from_secs(180);
/// How long a copy may take to start, get its name and start again.
const SETTLING: Duration = Duration::from_secs(300);
const INSIDE: Duration = Duration::from_secs(20);

/// What a copy is to be. What is left out is chosen.
#[derive(Clone, Debug, Default)]
pub struct Wanted {
    pub template: String,
    pub name: Option<String>,
    pub memory: Option<u32>,
    pub cpus: Option<u32>,
    pub by_agent: bool,
}

fn conflict(said: String) -> Failure {
    Failure::new(FailureKind::Conflict, said)
}

fn size(memory: u32, cpus: u32) -> Result<(), Failure> {
    if MEMORY.contains(&memory) && CPUS.contains(&cpus) { Ok(()) } else { Err(Reason::BadVmSize.into()) }
}

/// One of the names that nobody has, by chance, or with a number once all are taken.
fn free_name(template: &Template, taken: &[&str], chance: usize) -> String {
    let free: Vec<&String> = template.names.iter().filter(|it| !taken.contains(&it.as_str())).collect();
    if !free.is_empty() {
        return free[chance % free.len()].clone();
    }
    let base = match template.names.get(chance % template.names.len().max(1)) {
        Some(it) => it.clone(),
        None => template.domain.to_lowercase(),
    };
    let base: String = base.chars().filter(|it| it.is_ascii_alphanumeric() || *it == '-').take(11).collect();
    let base = if copy_name(base.trim_end_matches('-')) { base.trim_end_matches('-') } else { "copy" };
    let numbered = (2..).map(|it| format!("{base}-{it}"));
    numbered.into_iter().find(|it| !taken.contains(&it.as_str())).unwrap_or_default()
}

fn shown(name: &str) -> String {
    name[..1].to_uppercase() + &name[1..]
}

/// The new entry for a copy. `seen` are the names that libvirt has there.
fn entry(machine: &Machine, seen: &MachineSeen, wanted: &Wanted) -> Result<MachineVm, Failure> {
    let template = machine.templates.iter().find(|it| it.id == wanted.template).ok_or(Reason::NoTemplate)?;
    if !template.guest.windows {
        return Err(conflict(format!("{} has to be a Windows for now", template.name)));
    }
    let (memory, cpus) = (wanted.memory.unwrap_or(template.memory), wanted.cpus.unwrap_or(template.cpus));
    size(memory, cpus)?;
    let mine = |it: &&MachineVm| it.copy.as_ref().is_some_and(|it| it.by_agent);
    let most = machine.agents.most_copies.unwrap_or(AGENT_COPIES);
    if wanted.by_agent && machine.vms.iter().filter(mine).count() >= most as usize {
        return Err(conflict(format!(
            "The user lets agents have at most {most} virtual machines of their own on {}. Delete one of them first.",
            machine.name
        )));
    }
    let taken = seen.vms.iter().map(|it| it.domain.as_str());
    let taken = taken.chain(machine.vms.iter().map(|it| it.domain.as_str()));
    let taken: Vec<&str> = taken.chain(machine.templates.iter().map(|it| it.domain.as_str())).collect();
    let name = wanted.name.as_ref().map(|it| it.trim().to_lowercase()).filter(|it| !it.is_empty());
    let name = match name {
        Some(name) if !copy_name(&name) => return Err(Reason::BadVmName.into()),
        Some(name) if taken.contains(&name.as_str()) => return Err(Reason::VmNameTaken.into()),
        Some(name) => name,
        None => {
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
            free_name(template, &taken, now.map_or(0, |it| it.subsec_nanos() as usize / 100))
        }
    };
    let mut id = name.clone();
    while machine.vms.iter().any(|it| it.id == id) {
        id.push_str("-2");
    }
    let copy = CopyOf {
        template: template.id.clone(),
        made: crate::engine::now(),
        memory,
        cpus,
        by_agent: wanted.by_agent,
        ready: false,
    };
    let guest = crucible_proto::machine::Guest { address: None, ..template.guest.clone() };
    let (guest, copy) = (Some(guest), Some(copy));
    Ok(MachineVm { id, name: shown(&name), domain: name, guest, screen: None, copy })
}

/// Lets the machine do one of the things in the script.
pub async fn order(machine: &Machine, vm: &MachineVm, what: &str) -> Result<(), Failure> {
    order_within(machine, vm, what, MAKING).await
}

pub async fn order_within(
    machine: &Machine,
    vm: &MachineVm,
    what: &str,
    patience: Duration,
) -> Result<(), Failure> {
    let script = ways::copies(machine, vm, what);
    let way = ways::machine(machine, 10);
    let said = ssh::run(&way, "sh -s", Some(script.as_bytes()), patience, LOOK_SIZE).await;
    let said = said.map_err(|it| no_ssh(&it))?;
    let reason = match said.code {
        Some(0) => return Ok(()),
        None => return Err(Reason::NoAnswer.into()),
        Some(61) => Reason::MachineFull,
        Some(62) => Reason::NoTemplate,
        Some(63) => Reason::VmNameTaken,
        Some(64) => Reason::VmNotOff,
        Some(65) => Reason::NoCopy,
        Some(_) => return Err(unreachable(&said.complaint())),
    };
    Err(Failure { message: seen::trouble(&said.complaint()), ..reason.into() })
}

/// Runs a script in a copy that is not known by its own key yet.
async fn inside(machine: &Machine, vm: &MachineVm, script: &str) -> Option<String> {
    let found = tell(machine, &ways::address_of(machine, vm), SCREEN).await.ok()?;
    let way = ways::new_guest(machine, vm, seen::address(&found).as_deref(), 5)?;
    let said = ssh::run(&way, &ways::powershell(script), None, INSIDE, LOOK_SIZE).await.ok()?;
    Some(said.text())
}

/// Gives a new copy its name and keys. Until then it has those of the template.
async fn settle(machine: &Machine, vm: &MachineVm) -> Result<(), Failure> {
    let end = Instant::now() + SETTLING;
    for (script, answer) in [ways::rename(&vm.domain), ways::renamed(&vm.domain)] {
        while !inside(machine, vm, &script).await.is_some_and(|it| it.contains(&answer)) {
            if Instant::now() > end {
                return Err(Reason::CopyUnfinished.into());
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }
    Ok(())
}

/// The folders in a copy with work that was not pushed. `None` if nobody can look.
async fn work(machine: &Machine, vm: &MachineVm) -> Option<Vec<String>> {
    let found = tell(machine, &ways::address_of(machine, vm), SCREEN).await.ok()?;
    let way = ways::guest(machine, vm, seen::address(&found).as_deref(), 5)?;
    let line = ways::powershell(ways::WORK);
    let said = ssh::run(&way, &line, None, Duration::from_secs(60), LOOK_SIZE).await.ok()?;
    let text = said.text();
    let folders = text.lines().filter_map(|it| Some(it.trim().strip_prefix("work|")?.to_owned())).collect();
    text.lines().any(|it| it.trim() == "looked").then_some(folders)
}

impl Machines {
    /// Changes what is written of a machine, all or nothing. What is known of it stays.
    pub(super) fn change<T>(
        &self,
        id: &str,
        how: impl FnOnce(&mut Machine) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let mut inner = self.lock();
        let mut all = inner.all.clone();
        let machine = all.iter_mut().find(|it| it.id == id).ok_or(Reason::NoMachine)?;
        let done = how(machine)?;
        self.write(&all)?;
        inner.all = all;
        Ok(done)
    }

    fn change_vm(&self, id: &str, vm: &str, how: impl FnOnce(&mut CopyOf)) -> Result<(), Failure> {
        self.change(id, |it| {
            let copy = it.vms.iter_mut().find(|it| it.id == vm).and_then(|it| it.copy.as_mut());
            copy.map(how).ok_or_else(|| Reason::NoMachine.into())
        })
    }

    fn drop_vm(&self, id: &str, vm: &str) -> Result<(), Failure> {
        self.change(id, |it| {
            it.vms.retain(|it| it.id != vm);
            Ok(())
        })
    }

    /// Makes a copy of a template and waits until it is ready.
    pub(super) async fn copy(&self, id: &str, wanted: Wanted) -> Result<MachineVm, Failure> {
        let (machines, id) = (self.clone(), id.to_owned());
        // It goes on when nobody waits for it any more.
        let work = tokio::spawn(async move { machines.make(&id, &wanted).await });
        work.await.unwrap_or_else(|it| Err(Failure::new(FailureKind::Internal, it.to_string())))
    }

    async fn make(&self, id: &str, wanted: &Wanted) -> Result<MachineVm, Failure> {
        // Somebody else may take the name that was chosen meanwhile. The next look knows it.
        for _ in 0..2 {
            let made = self.make_once(id, wanted).await;
            let taken = matches!(&made, Err(it) if it.reason == Some(Reason::VmNameTaken));
            if !taken || wanted.name.is_some() {
                return made;
            }
        }
        self.make_once(id, wanted).await
    }

    async fn make_once(&self, id: &str, wanted: &Wanted) -> Result<MachineVm, Failure> {
        let seen = self.look(self.get(id)?).await;
        if seen.answers != Answers::Yes {
            return Err(conflict(seen.why.unwrap_or_default()));
        }
        let (machine, vm) = self.change(id, |it| {
            let vm = entry(it, &seen, wanted)?;
            it.vms.push(vm.clone());
            Ok((it.clone(), vm))
        })?;
        self.begin(id, Some(&vm.id), Some(Doing::Creating));
        if let Err(failure) = order(&machine, &vm, "make").await {
            self.give_up(id, Some(&vm.id));
            self.drop_vm(id, &vm.id)?;
            return Err(failure);
        }
        let settled = settle(&machine, &vm).await;
        self.give_up(id, Some(&vm.id));
        settled?;
        self.change_vm(id, &vm.id, |it| it.ready = true)?;
        self.look(self.get(id)?).await;
        Ok(vm)
    }

    pub(super) async fn resize(&self, id: &str, vm: &str, memory: u32, cpus: u32) -> Result<(), Failure> {
        let (machine, mut vm) = self.copied(id, vm)?;
        size(memory, cpus)?;
        if let Some(copy) = &mut vm.copy {
            (copy.memory, copy.cpus) = (memory, cpus);
        }
        order(&machine, &vm, "resize").await?;
        self.change_vm(id, &vm.id, |it| (it.memory, it.cpus) = (memory, cpus))
    }

    pub(super) async fn delete(&self, id: &str, vm: &str, unsaved: bool) -> Result<(), Failure> {
        let (machine, vm) = self.copied(id, vm)?;
        if !unsaved && vm.copy.as_ref().is_some_and(|it| it.ready) {
            let left = work(&machine, &vm).await.ok_or(Reason::WorkUnseen)?;
            if !left.is_empty() {
                let failure = Failure::from(Reason::WorkLeft);
                let message = format!("{}:\n{}", failure.message, left.join("\n"));
                return Err(Failure { message, ..failure });
            }
        }
        let (machines, id) = (self.clone(), id.to_owned());
        let work = async move {
            machines.begin(&id, Some(&vm.id), Some(Doing::Deleting));
            let done = order(&machine, &vm, "delete").await;
            machines.give_up(&id, Some(&vm.id));
            done?;
            machines.drop_vm(&id, &vm.id)?;
            machines.look(machines.get(&id)?).await;
            Ok(())
        };
        let done = tokio::spawn(work).await;
        done.unwrap_or_else(|it| Err(Failure::new(FailureKind::Internal, it.to_string())))
    }

    /// A machine and a virtual machine of it that came from a template.
    fn copied(&self, id: &str, vm: &str) -> Result<(Machine, MachineVm), Failure> {
        let machine = self.get(id)?;
        let vm = machine.vms.iter().find(|it| it.id == vm).cloned().ok_or(Reason::NoMachine)?;
        if vm.copy.is_none() { Err(Reason::NoCopy.into()) } else { Ok((machine, vm)) }
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::machine::{AgentAccess, Guest, VmSeen};

    use super::*;

    fn bob(names: &[&str]) -> Template {
        let names = names.iter().map(|it| (*it).to_owned()).collect();
        let guest = Guest { windows: true, user: Some("bob".into()), ..Guest::default() };
        Template {
            id: "bob".into(),
            name: "Bob".into(),
            domain: "bob".into(),
            guest,
            names,
            memory: 8192,
            cpus: 4,
            renews: false,
            renewed: None,
        }
    }

    fn atlas(names: &[&str]) -> Machine {
        Machine {
            id: "atlas".into(),
            name: "Atlas".into(),
            templates: vec![bob(names)],
            ..Machine::default()
        }
    }

    fn wanted(name: &str) -> Wanted {
        Wanted { template: "bob".into(), name: Some(name.into()), ..Wanted::default() }
    }

    fn why(it: Result<MachineVm, Failure>) -> Option<Reason> {
        it.unwrap_err().reason
    }

    #[test]
    fn a_copy_gets_a_name_that_nobody_has() {
        let bob = bob(&["rob", "robin"]);
        assert_eq!(free_name(&bob, &["bob"], 3), "robin");
        assert_eq!(free_name(&bob, &["robin"], 3), "rob");
        assert_eq!(free_name(&bob, &["robin", "rob"], 0), "rob-2");
        assert_eq!(free_name(&bob, &["robin", "rob", "rob-2"], 0), "rob-3");
        let odd = Template { names: vec![], domain: "Win_11 with a long name".into(), ..bob };
        assert_eq!(free_name(&odd, &[], 7), "win11withal-2");
        assert_eq!(free_name(&Template { domain: "11".into(), ..odd }, &[], 7), "copy-2");
    }

    #[test]
    fn a_copy_is_like_its_template_unless_something_else_is_said() {
        let seen = MachineSeen {
            vms: vec![VmSeen { domain: "robin".into(), ..VmSeen::default() }],
            ..MachineSeen::default()
        };
        let machine = atlas(&["robin", "rob"]);
        let vm = entry(&machine, &seen, &wanted(" ")).unwrap();
        assert_eq!((vm.id.as_str(), vm.name.as_str(), vm.domain.as_str()), ("rob", "Rob", "rob"));
        let copy = vm.copy.unwrap();
        assert_eq!((copy.memory, copy.cpus, copy.ready, copy.by_agent), (8192, 4, false, false));
        assert_eq!(why(entry(&machine, &seen, &wanted("Robin"))), Some(Reason::VmNameTaken));
        assert_eq!(why(entry(&machine, &seen, &wanted("bob"))), Some(Reason::VmNameTaken));
        assert_eq!(why(entry(&machine, &seen, &wanted("a b"))), Some(Reason::BadVmName));
        let small = Wanted { memory: Some(5), ..wanted("x") };
        assert_eq!(why(entry(&machine, &seen, &small)), Some(Reason::BadVmSize));
        let other = Wanted { template: "eve".into(), ..Wanted::default() };
        assert_eq!(why(entry(&machine, &seen, &other)), Some(Reason::NoTemplate));
    }

    #[test]
    fn agents_have_no_more_copies_than_the_user_lets_them() {
        let mut machine = atlas(&[]);
        machine.agents = AgentAccess { copies: true, most_copies: Some(1), ..AgentAccess::default() };
        let seen = MachineSeen::default();
        let first = entry(&machine, &seen, &Wanted { by_agent: true, ..wanted("a") }).unwrap();
        machine.vms.push(first);
        let refused = entry(&machine, &seen, &Wanted { by_agent: true, ..wanted("b") }).unwrap_err();
        assert!(refused.message.contains("at most 1"), "{}", refused.message);
        assert!(entry(&machine, &seen, &wanted("b")).is_ok());
    }

    #[test]
    fn a_copy_that_was_entered_stays_when_a_window_saves_the_machine() {
        let folder = tempfile::tempdir().unwrap();
        let all = super::super::tests::machines(folder.path());
        let mut machine = atlas(&["rob"]);
        machine.ssh.target = "atlas".into();
        all.save(machine.clone()).unwrap();
        all.change("atlas", |it| {
            let vm = entry(it, &MachineSeen::default(), &wanted("rob"))?;
            it.vms.push(vm);
            Ok(())
        })
        .unwrap();
        all.save(machine).unwrap();
        all.change_vm("atlas", "rob", |it| it.ready = true).unwrap();
        assert!(all.copied("atlas", "rob").unwrap().1.copy.unwrap().ready);
        all.drop_vm("atlas", "rob").unwrap();
        assert!(all.get("atlas").unwrap().vms.is_empty());
    }
}
