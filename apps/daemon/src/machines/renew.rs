//! Updates of templates. All of it happens in a copy: it gets the updates, shows that everything still works, and only
//! then the template takes over its disk. If anything fails, the template stays as it was.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crucible_proto::machine::{
    Answers, CopyOf, Guest, Machine, MachineAct, MachineSeen, MachineVm, RenewStep, Renewed, Template, VmRuns,
};
use crucible_proto::{Failure, FailureKind, Reason, Time};

use super::copies::{order, order_within};
use super::{LOOK_SIZE, Machines, SCREEN, no_ssh, seen, ssh, tell, unreachable, ways};

const SCRIPT: &str = include_str!("renew.ps1");
/// Where everything for an update lies in the copy, as `scp` and PowerShell write it.
const FOLDER: &str = "C:/ProgramData/Crucible/renew";
const PROGRAMS: [&str; 3] = ["crucible.exe", "crucibled.exe", "crucible-desktop.exe"];
const UPLOAD: Duration = Duration::from_secs(20 * 60);
const PART: Duration = Duration::from_secs(40 * 60);
const SHORT: Duration = Duration::from_secs(60);
/// How long a copy may take to let the daemon in, also while Windows finishes updates at a start.
const COMING: Duration = Duration::from_secs(20 * 60);
const SYSTEM: Duration = Duration::from_secs(2 * 60 * 60);
const KEEPING: Duration = Duration::from_secs(60 * 60);
/// Updates of Windows bring others, and it starts again in between.
const ROUNDS: usize = 6;

const DAY: Time = 24 * 60 * 60 * 1000;
/// How old an update is before the next one comes by itself, and how long after it at least another try waits.
const OLD: Time = 7 * DAY;
/// So long a machine has been on before anything starts there by itself, in seconds.
const SETTLED: u64 = 5 * 60;

/// The programs of this Crucible, if they fit a Windows.
fn own() -> Option<(PathBuf, Time)> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return None;
    }
    // An installed daemon runs from a copy, without the window beside it.
    let origin = std::env::var_os(crucible_client::ORIGIN).map(PathBuf::from);
    let beside = std::env::current_exe().ok().and_then(|it| Some(it.parent()?.to_path_buf()));
    let whole = |folder: &PathBuf| PROGRAMS.iter().all(|it| folder.join(it).is_file());
    let folder = [origin, beside].into_iter().flatten().find(whole)?;
    let built = crucible_client::built(&folder.join("crucibled.exe"))?;
    Some((folder, built))
}

/// Whether a template is to be updated without anybody asking for it.
fn is_due(template: &Template, built: Option<Time>, now: Time) -> bool {
    if !template.renews || !template.guest.windows {
        return false;
    }
    let Some(last) = &template.renewed else { return true };
    let age = now.saturating_sub(last.at);
    age >= OLD || (age >= DAY && (last.why.is_some() || (built.is_some() && built != last.built)))
}

/// Nothing runs there that an update would take memory from.
fn is_free(seen: &MachineSeen) -> bool {
    let settled = seen.host.as_ref().is_some_and(|it| it.up >= SETTLED);
    let vms = seen.vms.iter().all(|it| matches!(it.runs, VmRuns::Off | VmRuns::Crashed));
    seen.answers == Answers::Yes && seen.no_libvirt.is_none() && settled && vms
}

/// What the script in the copy said.
#[derive(Debug, Default, PartialEq, Eq)]
struct Said {
    news: Vec<String>,
    failed: Vec<String>,
    busy: bool,
    restart: bool,
    /// The updates of Windows could not begin, because it was about to start again.
    early: bool,
}

fn read(text: &str) -> Said {
    let mut said = Said::default();
    for line in text.lines() {
        let mut parts = line.trim().trim_start_matches('\u{feff}').split('|');
        let (kind, what) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let (first, second) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        match kind {
            "new" if second.is_empty() => said.news.push(what.to_owned()),
            "new" if first == second => said.news.push(format!("{what} {second}")),
            "new" => said.news.push(format!("{what} {first} → {second}")),
            "failed" if first == "its updates ended early" => said.early = true,
            "failed" => said.failed.push(format!("{what}: {first}")),
            "busy" => said.busy = true,
            "restart" => said.restart = true,
            _ => {}
        }
    }
    said
}

fn part(name: &str) -> String {
    let file = FOLDER.replace('/', "\\");
    format!("powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File {file}\\renew.ps1 {name}")
}

async fn run(way: &ways::Way, line: &str, patience: Duration) -> Result<String, Failure> {
    let said = ssh::run(way, line, None, patience, LOOK_SIZE).await.map_err(|it| no_ssh(&it))?;
    match said.code {
        Some(0) => Ok(said.text()),
        Some(_) => Err(unreachable(&said.complaint())),
        None => Err(Reason::NoAnswer.into()),
    }
}

/// A copy of a template while it gets the updates.
struct Inside<'a> {
    machine: &'a Machine,
    vm: &'a MachineVm,
    /// Whether it has the key of its template.
    new: bool,
}

impl Inside<'_> {
    async fn way(&self) -> Result<ways::Way, Failure> {
        let found = tell(self.machine, &ways::address_of(self.machine, self.vm), SCREEN).await?;
        let found = seen::address(&found);
        let way = if self.new { ways::new_guest } else { ways::guest };
        way(self.machine, self.vm, found.as_deref(), 10).ok_or_else(|| Reason::NoAnswer.into())
    }

    /// Says that the update goes on, so that nobody else begins one.
    async fn beat(&self) {
        let _ = order(self.machine, self.vm, "beat").await;
    }

    async fn run(&self, line: &str, patience: Duration) -> Result<String, Failure> {
        run(&self.way().await?, line, patience).await
    }

    /// When it started, once it lets the daemon in, and later than `before`.
    async fn up(&self, before: Option<&str>) -> Result<String, Failure> {
        let line = ways::powershell("'up|'+(Get-CimInstance Win32_OperatingSystem).LastBootUpTime.Ticks");
        let end = Instant::now() + COMING;
        loop {
            if let Ok(said) = self.run(&line, SHORT).await
                && let Some(at) = said.lines().find_map(|it| it.trim().strip_prefix("up|"))
                && Some(at) != before
            {
                return Ok(at.to_owned());
            }
            if Instant::now() > end {
                return Err(Reason::CopyUnfinished.into());
            }
            tokio::time::sleep(Duration::from_secs(4)).await;
        }
    }

    /// Brings the script and the programs of this Crucible.
    async fn bring(&self, own: Option<&Path>) -> Result<(), Failure> {
        let internal =
            |it: std::io::Error| Failure::new(FailureKind::Internal, format!("cannot send the update: {it}"));
        let line = ways::powershell(&format!(
            "Remove-Item {FOLDER} -Recurse -Force -ErrorAction SilentlyContinue\nNew-Item -ItemType Directory \
             -Force {FOLDER}{} | Out-Null",
            if own.is_some() { "/crucible" } else { "" }
        ));
        self.run(&line, SHORT).await?;
        let here = tempfile::tempdir().map_err(internal)?;
        std::fs::write(here.path().join("renew.ps1"), SCRIPT).map_err(internal)?;
        let programs = own.map(|it| (it, &PROGRAMS[..], "/crucible"));
        for (from, files, to) in [(here.path(), &["renew.ps1"][..], "")].into_iter().chain(programs) {
            let way = self.way().await?;
            let said = ssh::send(&way, from, files, &format!("{FOLDER}{to}/"), UPLOAD).await;
            let said = said.map_err(internal)?;
            if said.code != Some(0) {
                return Err(unreachable(&said.complaint()));
            }
        }
        Ok(())
    }

    /// Lets Windows update itself until there is nothing more, and starts it again as often as it wants.
    async fn system(&self) -> Result<Said, Failure> {
        let mut all = Said::default();
        for _ in 0..ROUNDS {
            let up = self.up(None).await?;
            let mut said = Said { early: true, ..Said::default() };
            if self.run(&part("system"), SHORT).await.is_ok() {
                let end = Instant::now() + SYSTEM;
                loop {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    self.beat().await;
                    // It may start again while it is asked.
                    said = match self.run(&part("system-said"), SHORT).await {
                        Ok(it) => read(&it),
                        Err(_) => Said { early: true, ..Said::default() },
                    };
                    if !said.busy || Instant::now() > end {
                        break;
                    }
                }
            }
            all.news.append(&mut said.news);
            all.failed = said.failed;
            if said.busy {
                all.failed.push("Windows: its updates take too long".into());
                return Ok(all);
            }
            if said.early {
                tokio::time::sleep(Duration::from_secs(20)).await;
                continue;
            }
            if !said.restart {
                return Ok(all);
            }
            // The connection may end before it says anything.
            let _ = self.run("shutdown /r /t 0", SHORT).await;
            self.up(Some(&up)).await?;
        }
        all.failed.push("Windows: its updates do not end".into());
        Ok(all)
    }
}

impl Machines {
    /// Starts to update a template. The one that is on it already goes on.
    pub(super) fn renew(&self, id: &str, template: &str) -> Result<(), Failure> {
        let machine = self.get(id)?;
        let of = machine.templates.iter().find(|it| it.id == template).ok_or(Reason::NoTemplate)?;
        if !of.guest.windows {
            let said = format!("{} has to be a Windows for now", of.name);
            return Err(Failure::new(FailureKind::Conflict, said));
        }
        let key = (id.to_owned(), template.to_owned());
        {
            let mut inner = self.lock();
            if inner.renewing.contains_key(&key) {
                return Ok(());
            }
            inner.renewing.insert(key.clone(), RenewStep::Waiting);
        }
        let machines = self.clone();
        tokio::spawn(async move { machines.renew_in_turn(&key).await });
        Ok(())
    }

    /// Starts what is due on a machine that is on and has nothing else to do.
    pub(super) fn renew_due(&self, machine: &Machine, seen: &MachineSeen) {
        let busy = {
            let inner = self.lock();
            let known = inner.known.get(&machine.id);
            known.is_some_and(|it| it.begun.is_some() || !it.vms.is_empty())
                || inner.renewing.keys().any(|it| it.0 == machine.id)
        };
        if busy || !is_free(seen) {
            return;
        }
        let (built, now) = (own().map(|it| it.1), crate::engine::now());
        if let Some(it) = machine.templates.iter().find(|it| is_due(it, built, now)) {
            let _ = self.renew(&machine.id, &it.id);
        }
    }

    pub(super) fn is_renewing(&self, machine: &Machine, domain: &str) -> bool {
        let inner = self.lock();
        let mut of = machine.templates.iter().filter(|it| it.domain == domain);
        of.any(|it| inner.renewing.contains_key(&(machine.id.clone(), it.id.clone())))
    }

    fn step(&self, key: &(String, String), step: RenewStep) {
        if let Some(it) = self.lock().renewing.get_mut(key) {
            *it = step;
        }
    }

    async fn renew_in_turn(&self, key: &(String, String)) {
        // One after the other, since each needs the memory of a virtual machine.
        loop {
            {
                let mut inner = self.lock();
                let others = inner.renewing.iter().filter(|it| it.0.0 == key.0 && it.0 != key);
                if others.into_iter().all(|it| *it.1 == RenewStep::Waiting) {
                    inner.renewing.insert(key.clone(), RenewStep::Copying);
                    break;
                }
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        let built = own();
        let done = self.renew_awake(key, built.as_ref().map(|it| it.0.as_path())).await;
        let mut renewed = Renewed { at: crate::engine::now(), ..Renewed::default() };
        match done {
            Ok(said) => {
                (renewed.news, renewed.failed, renewed.built) =
                    (said.news, said.failed, built.map(|it| it.1));
            }
            Err(failure) => renewed.why = Some(failure.message),
        }
        let fine = renewed.why.is_none();
        let _ = self.change(&key.0, |it| {
            if let Some(it) = it.templates.iter_mut().find(|it| it.id == key.1) {
                it.renewed = Some(renewed);
            }
            Ok(())
        });
        let last = {
            let mut inner = self.lock();
            inner.renewing.remove(key);
            let last = !inner.renewing.keys().any(|it| it.0 == key.0);
            // It stays on if something failed, so that the user can look.
            last && inner.woken.remove(&key.0) && fine
        };
        if last && let Ok(machine) = self.get(&key.0) {
            let vm = MachineVm { domain: "-".into(), ..MachineVm::default() };
            if order(&machine, &vm, "idle").await.is_ok() {
                let _ = self.act(&key.0, MachineAct::ShutDown).await;
            }
        }
    }

    /// Wakes the machine if it is off and updates the template there.
    async fn renew_awake(&self, key: &(String, String), own: Option<&Path>) -> Result<Said, Failure> {
        let machine = self.get(&key.0)?;
        let seen = self.look(machine.clone()).await;
        match seen.answers {
            Answers::Yes => {}
            Answers::No if machine.wake.is_some() => {
                self.step(key, RenewStep::Waking);
                self.lock().woken.insert(key.0.clone());
                self.wake(machine.clone()).await?;
                self.step(key, RenewStep::Copying);
            }
            _ => {
                let why = seen.why.unwrap_or_else(|| Failure::from(Reason::NoAnswer).message);
                return Err(Failure::new(FailureKind::Conflict, why));
            }
        }
        let template = machine.templates.iter().find(|it| it.id == key.1).ok_or(Reason::NoTemplate)?;
        let copy = CopyOf {
            template: template.id.clone(),
            made: crate::engine::now(),
            memory: template.memory,
            cpus: template.cpus,
            ..CopyOf::default()
        };
        let vm = MachineVm {
            id: format!("{}-renewal", template.id),
            name: template.name.clone(),
            domain: format!("{}-renewal", template.domain),
            guest: Some(Guest { address: None, ..template.guest.clone() }),
            screen: None,
            rdp: None,
            copy: Some(copy),
        };
        order(&machine, &vm, "renewal").await?;
        let done = self.renew_inside(key, &machine, &vm, own).await;
        if done.is_err() {
            let _ = order(&machine, &vm, "abandon").await;
        }
        let said = done?;
        self.step(key, RenewStep::Copies);
        self.renew_copies(&key.0, &key.1, own).await;
        Ok(said)
    }

    async fn renew_inside(
        &self,
        key: &(String, String),
        machine: &Machine,
        vm: &MachineVm,
        own: Option<&Path>,
    ) -> Result<Said, Failure> {
        let inside = Inside { machine, vm, new: true };
        inside.up(None).await?;
        self.step(key, RenewStep::Programs);
        inside.bring(own).await?;
        let way = inside.way().await?;
        let (programs, agents, crucible) = (part("programs"), part("agents"), part("crucible"));
        let (programs, agents, crucible) =
            tokio::join!(run(&way, &programs, PART), run(&way, &agents, PART), run(&way, &crucible, PART));
        inside.beat().await;
        let mut all = Said::default();
        for it in [read(&crucible?), read(&agents?), read(&programs?)] {
            all.news.extend(it.news);
            all.failed.extend(it.failed);
        }
        self.step(key, RenewStep::System);
        let system = inside.system().await?;
        all.news.extend(system.news);
        all.failed.extend(system.failed);
        self.step(key, RenewStep::Checking);
        let checked = inside.run(&part("check"), PART).await?;
        let wrong = read(&checked).failed;
        if !wrong.is_empty() || !checked.lines().any(|it| it.trim() == "checked") {
            let said = if wrong.is_empty() { checked } else { wrong.join("\n") };
            return Err(Failure::new(FailureKind::Conflict, said));
        }
        let _ = inside.run("shutdown /s /t 0", SHORT).await;
        order_within(machine, vm, "until_off", PART).await?;
        inside.beat().await;
        self.step(key, RenewStep::Keeping);
        order_within(machine, vm, "adopt", KEEPING).await?;
        Ok(all)
    }

    /// The copies that run and in which nobody works get Crucible and the agents. The rest comes with the next copy.
    async fn renew_copies(&self, id: &str, template: &str, own: Option<&Path>) {
        let Ok(machine) = self.get(id) else { return };
        let seen = self.look(machine.clone()).await;
        let runs = |vm: &&MachineVm| {
            let of = vm.copy.as_ref().is_some_and(|it| it.ready && it.template == template);
            let mut seen = seen.vms.iter().filter(|it| it.id.as_ref() == Some(&vm.id));
            of && seen.any(|it| it.runs == VmRuns::Running)
        };
        for vm in machine.vms.iter().filter(runs) {
            let inside = Inside { machine: &machine, vm, new: false };
            if inside.bring(own).await.is_ok() {
                let _ = inside.run(&part("agents -Idle"), PART).await;
                let _ = inside.run(&part("crucible -Idle"), PART).await;
                let clear = format!("Remove-Item {FOLDER} -Recurse -Force -ErrorAction SilentlyContinue");
                let _ = inside.run(&ways::powershell(&clear), SHORT).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::machine::{HostSeen, VmSeen};

    use super::*;

    #[test]
    fn what_a_copy_says_is_put_into_words() {
        let said = read(
            "\u{feff}same|Git|2.56.1\r\nnew|Node.js|24.1.0|24.2.0\r\nnew|Security update (KB1)||\r\n\
             new|Crucible|0.2.4|0.2.4\r\nfailed|CMake|no way\r\nrestart\r\n",
        );
        assert_eq!(said.news, ["Node.js 24.1.0 → 24.2.0", "Security update (KB1)", "Crucible 0.2.4"]);
        assert_eq!(said.failed, ["CMake: no way"]);
        assert!(said.restart && !said.busy && !said.early);
        assert!(read("busy|install 2").busy && read("failed|Windows|its updates ended early").early);
    }

    #[test]
    fn a_template_is_due_after_a_week_or_a_day_after_something_changed() {
        let now = 100 * DAY;
        let guest = Guest { windows: true, ..Guest::default() };
        let bob = Template { renews: true, guest, ..Template::default() };
        let after = |age, why: Option<&str>| {
            let why = why.map(str::to_owned);
            let renewed = Renewed { at: now - age, why, built: Some(5), ..Renewed::default() };
            Template { renewed: Some(renewed), ..bob.clone() }
        };
        assert!(is_due(&bob, None, now));
        assert!(!is_due(&Template { renews: false, ..bob.clone() }, None, now));
        assert!(is_due(&after(OLD, None), Some(5), now) && !is_due(&after(OLD - 1, None), Some(5), now));
        // A new Crucible or a failure waits for a day, so that nothing runs again and again.
        assert!(is_due(&after(DAY, None), Some(6), now) && !is_due(&after(DAY - 1, None), Some(6), now));
        assert!(is_due(&after(DAY, Some("no")), Some(5), now) && !is_due(&after(DAY, None), None, now));
    }

    #[test]
    fn a_machine_that_works_is_left_alone() {
        let host = HostSeen { up: SETTLED, ..HostSeen::default() };
        let vm = |runs| VmSeen { runs, ..VmSeen::default() };
        let idle = MachineSeen {
            answers: Answers::Yes,
            host: Some(host),
            vms: vec![vm(VmRuns::Off)],
            ..MachineSeen::default()
        };
        assert!(is_free(&idle));
        assert!(!is_free(&MachineSeen { vms: vec![vm(VmRuns::Off), vm(VmRuns::Running)], ..idle.clone() }));
        assert!(!is_free(&MachineSeen { answers: Answers::No, ..idle.clone() }));
        let fresh = HostSeen { up: SETTLED - 1, ..HostSeen::default() };
        assert!(!is_free(&MachineSeen { host: Some(fresh), ..idle }));
    }
}
