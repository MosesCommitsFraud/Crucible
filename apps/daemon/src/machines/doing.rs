//! What was started on a machine and is not done yet, until a look at it says that it is.

use std::time::{Duration, Instant};

use crucible_proto::machine::{Answers, Doing, MachineSeen, MachineVm, VmRuns};

/// It is not shown for longer, however it went.
const MACHINE: Duration = Duration::from_secs(5 * 60);
const VM: Duration = Duration::from_secs(2 * 60);
const COPY: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Debug, PartialEq)]
pub struct Begun {
    pub what: Doing,
    at: Instant,
    until: Instant,
    /// A guest that starts again has stopped answering.
    down: bool,
}

impl Begun {
    pub fn machine(what: Doing, at: Instant) -> Self {
        Self { what, at, until: at + MACHINE, down: false }
    }

    pub fn vm(what: Doing, at: Instant) -> Self {
        let takes = if matches!(what, Doing::Creating | Doing::Deleting) { COPY } else { VM };
        Self { what, at, until: at + takes, down: false }
    }

    pub fn is_over(&self, now: Instant) -> bool {
        now >= self.until
    }

    /// Whether the machine still does it, after a look that began at `looked`.
    pub fn machine_goes_on(&self, seen: &MachineSeen, looked: Instant) -> bool {
        // A look from before says nothing about it.
        if looked < self.at {
            return true;
        }
        let up = seen.host.as_ref().map(|it| Duration::from_secs(it.up));
        !self.is_over(looked)
            && match self.what {
                Doing::Starting => seen.answers != Answers::Yes,
                Doing::Stopping => seen.answers != Answers::No,
                Doing::Restarting => {
                    seen.answers != Answers::Yes || up.is_none_or(|it| it >= looked - self.at)
                }
                Doing::Creating | Doing::Deleting => false,
            }
    }

    /// The same for one of its virtual machines. One that lets the daemon in is up once it does.
    pub fn vm_goes_on(&mut self, vm: &MachineVm, seen: &MachineSeen, looked: Instant) -> bool {
        if self.is_over(looked) || (looked >= self.at && seen.answers == Answers::No) {
            return false;
        }
        if looked < self.at || seen.answers != Answers::Yes {
            return true;
        }
        let now = seen.vms.iter().find(|it| it.id.as_ref() == Some(&vm.id));
        let runs = now.map(|it| it.runs).unwrap_or_default();
        let up =
            runs == VmRuns::Running && (vm.guest.is_none() || now.and_then(|it| it.let_in) == Some(true));
        match self.what {
            // Who does it says when it is done.
            Doing::Creating | Doing::Deleting => true,
            Doing::Starting => !up,
            Doing::Stopping => !matches!(runs, VmRuns::Off | VmRuns::Crashed),
            Doing::Restarting => {
                self.down |= !up;
                !(up && self.down)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::machine::{Guest, HostSeen, VmSeen};

    use super::*;

    fn seen(answers: Answers, up: u64) -> MachineSeen {
        let host = (answers == Answers::Yes).then(|| HostSeen { up, ..HostSeen::default() });
        MachineSeen { answers, host, ..MachineSeen::default() }
    }

    #[test]
    fn a_machine_is_done_once_a_later_look_says_so() {
        let start = Instant::now();
        let later = start + Duration::from_secs(60);
        let goes_on =
            |what, seen: MachineSeen, looked| Begun::machine(what, start).machine_goes_on(&seen, looked);
        assert!(goes_on(Doing::Starting, seen(Answers::No, 0), later));
        assert!(!goes_on(Doing::Starting, seen(Answers::Yes, 9), later));
        assert!(goes_on(Doing::Stopping, seen(Answers::Yes, 9), later));
        assert!(!goes_on(Doing::Stopping, seen(Answers::No, 0), later));
        // It answers, but has run for longer than that: it has not gone down yet.
        assert!(goes_on(Doing::Restarting, seen(Answers::Yes, 5000), later));
        assert!(!goes_on(Doing::Restarting, seen(Answers::Yes, 20), later));
        assert!(!goes_on(Doing::Restarting, seen(Answers::No, 0), start + MACHINE));
        if let Some(before) = start.checked_sub(Duration::from_secs(1)) {
            assert!(goes_on(Doing::Stopping, seen(Answers::No, 0), before));
        }
    }

    #[test]
    fn a_guest_that_lets_the_daemon_in_is_up_once_it_does() {
        let start = Instant::now();
        let later = start + Duration::from_secs(10);
        let vm = MachineVm { id: "a".into(), guest: Some(Guest::default()), ..MachineVm::default() };
        let look = |runs, let_in| MachineSeen {
            vms: vec![VmSeen { id: Some("a".into()), runs, let_in: Some(let_in), ..VmSeen::default() }],
            ..seen(Answers::Yes, 1)
        };
        let mut begun = Begun::vm(Doing::Starting, start);
        assert!(begun.vm_goes_on(&vm, &look(VmRuns::Running, false), later));
        assert!(!begun.vm_goes_on(&vm, &look(VmRuns::Running, true), later));
        // Starting again is only done after it was away.
        let mut begun = Begun::vm(Doing::Restarting, start);
        assert!(begun.vm_goes_on(&vm, &look(VmRuns::Running, true), later));
        assert!(begun.vm_goes_on(&vm, &look(VmRuns::Running, false), later));
        assert!(!begun.vm_goes_on(&vm, &look(VmRuns::Running, true), later));
        let mut begun = Begun::vm(Doing::Creating, start);
        assert!(begun.vm_goes_on(&vm, &look(VmRuns::Running, true), later));
        assert!(!begun.vm_goes_on(&vm, &look(VmRuns::Running, true), start + COPY));
        let mut begun = Begun::vm(Doing::Stopping, start);
        assert!(!begun.vm_goes_on(&vm, &look(VmRuns::Off, false), later));
        assert!(!begun.vm_goes_on(&vm, &seen(Answers::No, 0), later));
    }
}
