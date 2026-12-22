//! How far an update of everything is. The programs of the agents come first, because they could not be installed while
//! a daemon is replaced. Then this app starts anew if it has to, and at last the other computers get their daemon,
//! which comes with this app.

use std::sync::Arc;

use crucible_kit::Texts;
use crucible_proto::Time;
use rune::Tx;
use serde::{Deserialize, Serialize};

use super::plan::{Part, Plan, capital, named};
use crate::app::App;
use crate::daemon::OWN;
use crate::environments::renew::Renewal;
use crate::handing::Home;
use crate::others::Reach;
use crate::toasts::Tone;
use crate::updates::{Broken, Stage};

/// How long the user can still keep this app from starting anew.
const COUNTDOWN: Time = 5_000;
/// A computer that is not back after this does not come back by itself.
const LONGEST: Time = 10 * 60_000;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Daemon {
    /// Nothing is to do about it.
    Stays,
    Waits,
    Goes,
    Done,
}

/// The program of an agent, and how its update ended.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Program {
    provider: String,
    name: String,
    end: Option<Result<(), String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Machine {
    pub home: Home,
    pub name: String,
    pub begun: Time,
    /// Why its daemon is still the old one.
    failure: Option<String>,
    programs: Vec<Program>,
    daemon: Daemon,
    /// How much the user knows would end with the old daemon.
    breaks: usize,
}

/// Where a computer is with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Programs,
    Waits,
    Loading,
    Restarting,
    Done,
    Failed,
}

impl Step {
    pub fn ended(self) -> bool {
        matches!(self, Self::Done | Self::Failed)
    }

    pub fn goes(self) -> bool {
        !self.ended() && self != Self::Waits
    }
}

impl Machine {
    /// `renewal` is how far its daemon is.
    pub fn step(&self, renewal: Option<&Renewal>) -> Step {
        if self.programs.iter().any(|it| it.end.is_none()) {
            return Step::Programs;
        }
        match self.daemon {
            Daemon::Waits => Step::Waits,
            Daemon::Goes if matches!(renewal, Some(Renewal::Restarting { .. })) => Step::Restarting,
            Daemon::Goes => Step::Loading,
            _ if self.failures().next().is_some() => Step::Failed,
            _ => Step::Done,
        }
    }

    pub fn failures(&self) -> impl Iterator<Item = String> + '_ {
        let programs = self.programs.iter().filter_map(|it| match &it.end {
            Some(Err(why)) => Some(format!("{}: {why}", it.name)),
            _ => None,
        });
        self.failure.iter().cloned().chain(programs)
    }

    fn stop(&mut self, why: &str) {
        (self.daemon, self.failure) = (Daemon::Stays, Some(why.to_owned()));
    }
}

/// What the next window goes on with, because this app starts anew in between.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    at: Time,
    version: String,
    /// The computers that wait for the daemon of that version, and how much the user knows would end there.
    machines: Vec<(String, usize)>,
    /// How many programs of agents were updated, and what did not work.
    programs: usize,
    failures: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    /// The version this app is to start anew with.
    pub version: Option<String>,
    /// When it does.
    pub restart: Option<Time>,
    /// The window is about to close for that.
    pub leaving: bool,
    pub machines: Vec<Machine>,
    /// The new version of this app is the one that runs.
    renewed: bool,
    /// From before this app started anew.
    programs: usize,
    failures: Vec<String>,
    /// The user was told how it ended.
    told: bool,
}

impl Run {
    pub fn new(plan: &Plan, now: Time) -> Self {
        let machines = plan.rows.iter().filter(|it| !it.programs.is_empty() || it.part != Some(Part::App));
        let machines = machines.filter(|it| it.updates()).map(|row| Machine {
            home: row.home.clone(),
            name: row.name.clone(),
            begun: now,
            failure: None,
            programs: row
                .programs
                .iter()
                .map(|it| Program { provider: it.provider.clone(), name: it.name.clone(), end: None })
                .collect(),
            daemon: match row.part {
                None | Some(Part::App) => Daemon::Stays,
                Some(Part::Daemon | Part::DaemonAfter) => Daemon::Waits,
            },
            breaks: row.breaks.0 + row.breaks.1,
        });
        Self { version: plan.app.clone(), machines: machines.collect(), ..Self::default() }
    }

    /// Whether it is the one that waited for this program.
    pub fn installed(&mut self, home: &Home, provider: &str, problem: Option<String>, now: Time) -> bool {
        let Some(machine) = self.machines.iter_mut().find(|it| it.home == *home) else { return false };
        let program = machine.programs.iter_mut().find(|it| it.provider == provider && it.end.is_none());
        let Some(program) = program else { return false };
        program.end = Some(problem.map_or(Ok(()), Err));
        machine.begun = now;
        true
    }

    /// Whether it says itself what becomes of the daemon there.
    pub fn renews(&self, address: &str) -> bool {
        self.machines.iter().any(|it| it.home.as_deref() == Some(address) && it.daemon == Daemon::Goes)
    }

    fn installs(&self) -> bool {
        self.machines.iter().any(|it| it.programs.iter().any(|it| it.end.is_none()))
    }

    fn ends(&self) -> bool {
        let idle = |it: &Machine| matches!(it.daemon, Daemon::Stays | Daemon::Done);
        self.version.is_none() && !self.installs() && self.machines.iter().all(idle)
    }

    fn updated_programs(&self) -> usize {
        let all = self.machines.iter().flat_map(|it| &it.programs);
        self.programs + all.filter(|it| it.end == Some(Ok(()))).count()
    }

    fn failures(&self) -> Vec<String> {
        let own = self.machines.iter().flat_map(|it| it.failures().map(|why| format!("{}: {why}", it.name)));
        self.failures.iter().cloned().chain(own).collect()
    }

    fn kept(&self, version: &str, now: Time) -> Kept {
        let waits = self.machines.iter().filter(|it| it.daemon == Daemon::Waits);
        Kept {
            at: now,
            version: version.to_owned(),
            machines: waits.filter_map(|it| Some((it.home.as_deref()?.to_owned(), it.breaks))).collect(),
            programs: self.updated_programs(),
            failures: self.failures(),
        }
    }
}

impl App {
    pub(super) fn go_on_with_everything(&mut self, now: Time, tx: &mut Tx) {
        let Some(mut run) = self.everything.run.take() else { return };
        self.go_on_with_app(&mut run, now, tx);
        let texts = self.texts(self.language.as_deref());
        if run.version.is_none() {
            for machine in &mut run.machines {
                self.go_on_with(machine, now, texts);
            }
        }
        if !run.ends() {
            self.everything.run = Some(run);
            return;
        }
        if !std::mem::replace(&mut run.told, true) {
            self.say_everything(&run, texts);
        }
        // What did not work stays in sight until the user has seen it.
        if run.machines.iter().any(|it| it.failures().next().is_some()) {
            self.everything.run = Some(run);
        } else {
            self.everything.open = false;
        }
    }

    /// Starts this app anew once nothing else has to be waited for.
    fn go_on_with_app(&mut self, run: &mut Run, now: Time, tx: &mut Tx) {
        let Some(version) = run.version.clone().filter(|_| !run.installs() && !run.leaving) else { return };
        match self.updates.stage {
            Stage::Loading(..) => {}
            Stage::Loaded(..) => match run.restart {
                None => run.restart = Some(now + COUNTDOWN),
                Some(at) if now < at => {}
                Some(_) => {
                    self.everything.kept = Some(run.kept(&version, now));
                    self.install_update(tx);
                    run.leaving = self.updates.broken != Some(Broken::Installing);
                    if !run.leaving {
                        self.everything.kept = None;
                        self.go_on_without_app(run);
                    }
                }
            },
            // It could not be loaded, which was said already.
            _ => self.go_on_without_app(run),
        }
    }

    /// The other computers then get the daemon that is here now, if it is newer than theirs.
    fn go_on_without_app(&self, run: &mut Run) {
        (run.version, run.restart) = (None, None);
        for it in run.machines.iter_mut().filter(|it| it.daemon == Daemon::Waits) {
            if it.home.as_deref().is_none_or(|it| self.behind(it).is_none()) {
                it.daemon = Daemon::Stays;
            }
        }
        run.machines.retain(|it| !it.programs.is_empty() || it.daemon != Daemon::Stays);
    }

    fn go_on_with(&mut self, machine: &mut Machine, now: Time, texts: &Texts) {
        let Some(address) = machine.home.clone() else { return };
        let late = now.saturating_sub(machine.begun) >= LONGEST;
        let waits = machine.daemon == Daemon::Waits && machine.programs.iter().all(|it| it.end.is_some());
        if !waits && machine.daemon != Daemon::Goes {
            return;
        }
        let Some(other) = self.others.get(&address) else {
            return machine.stop(texts.newer_all_unreached);
        };
        if !waits {
            match &other.renewal {
                None => machine.daemon = Daemon::Done,
                Some(Renewal::Failed(why)) => machine.stop(&why.clone()),
                Some(_) if late => machine.stop(texts.newer_all_not_back),
                Some(_) => {}
            }
        } else if other.reach != Reach::Connected || other.version.is_none() {
            if late || other.reach == Reach::Off {
                machine.stop(texts.newer_all_unreached);
            }
        } else if self.behind(&address).is_none() {
            machine.daemon = Daemon::Done;
        } else if self.working_on(&address) + self.terminals_on(&address) > machine.breaks {
            // The user only agreed to what they were told.
            machine.stop(texts.newer_all_busy_now);
        } else {
            self.renew_at(&address);
            (machine.daemon, machine.begun) = (Daemon::Goes, now);
        }
    }

    /// Goes on where the window before this one stopped.
    pub(super) fn go_on_as_kept(&mut self, now: Time) {
        // A window that starts anew right now keeps it for the next one.
        if self.everything.run.is_some() {
            return;
        }
        let Some(kept) = self.everything.kept.take() else { return };
        if now.saturating_sub(kept.at) >= LONGEST {
            return;
        }
        let texts = self.texts(self.language.as_deref());
        if kept.version != OWN {
            let why = texts.newer_not_applied_why.replacen("{}", OWN, 1);
            let why = why.replacen("{version}", &kept.version, 1);
            return self.say(texts.newer_not_applied.to_owned(), Some(why), Tone::Warning);
        }
        let machines = kept.machines.into_iter().map(|(address, breaks)| {
            let home: Home = Some(Arc::from(address));
            Machine {
                name: self.name_of(&home),
                home,
                begun: now,
                failure: None,
                programs: Vec::new(),
                daemon: Daemon::Waits,
                breaks,
            }
        });
        let run = Run { machines: machines.collect(), renewed: true, ..Run::default() };
        self.everything.run = Some(Run { programs: kept.programs, failures: kept.failures, ..run });
    }

    fn say_everything(&mut self, run: &Run, texts: &Texts) {
        let daemons = run.machines.iter().filter(|it| it.daemon == Daemon::Done).count();
        let updated = named(run.renewed, daemons, run.updated_programs(), texts);
        let updated = updated.map(|it| capital(&texts.renewed.replacen("{}", &it, 1)));
        let failures = run.failures();
        let tone = if failures.is_empty() { Tone::Good } else { Tone::Warning };
        let about = (!failures.is_empty()).then(|| failures.join("\n"));
        match updated {
            Some(title) => self.say(title, about, tone),
            None if about.is_some() => self.say(texts.newer_all_broken.to_owned(), about, tone),
            None => {}
        }
    }

    /// This app does not start anew now. That is still offered.
    pub fn postpone_restart(&mut self) {
        let Some(mut run) = self.everything.run.take() else { return };
        self.go_on_without_app(&mut run);
        self.everything.run = Some(run);
    }

    /// Puts away what did not work.
    pub fn dismiss_everything(&mut self) {
        (self.everything.run, self.everything.open) = (None, false);
    }

    /// Asks again for what is still old, because by now more may end with it than before.
    pub fn retry_everything(&mut self) {
        self.dismiss_everything();
        for it in &mut self.others.all {
            it.renewal.take_if(|it| matches!(it, Renewal::Failed(_)));
        }
        self.ask_for_everything();
    }
}
