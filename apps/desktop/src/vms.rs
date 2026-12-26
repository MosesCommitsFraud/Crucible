//! The virtual machines of each computer, through libvirt: start and stop them, and keep and restore their state.

use std::collections::BTreeMap;
use std::sync::Arc;

use crucible_kit::{Look, button, icon_button, working};
use crucible_proto::{Failure, Vm, VmAct, VmState, Vms};
use crucible_theme::{font, icons};
use rune::{El, Tx, el, icon, text};

use crate::app::App;
use crate::hosts::overview::{dot, status};
use crate::others::Reach;
use crate::reason;
use crate::screen::Shown;
use crate::settings::{group, led, line};

/// A computer: `None` is this one.
pub type Home = Option<Arc<str>>;

#[derive(Default)]
pub struct Machines {
    /// What each computer said last.
    pub known: BTreeMap<Home, Result<Vms, Failure>>,
    /// The machine something is done to now, on its computer.
    pub acting: Option<(Home, String)>,
    /// What waits for a yes, because it cannot be undone.
    pub asking: Option<(Home, String, VmAct)>,
    /// Why the last order failed, on which computer.
    pub failed: Option<(Home, Failure)>,
}

impl App {
    /// This computer and every other that answers.
    pub fn ask_vms(&self) {
        let Some(link) = &self.link else { return };
        link.vms(None, None);
        for other in self.others.all.iter().filter(|it| it.reach == Reach::Connected) {
            link.vms(Some(&other.address), None);
        }
    }

    pub fn act_on_vm(&mut self, home: Home, vm: String, act: VmAct) {
        let Some(link) = &self.link else { return };
        link.vms(home.as_deref(), Some((vm.clone(), act)));
        self.vms.failed = None;
        self.vms.acting = Some((home, vm));
    }

    pub fn vms_known(&mut self, home: Home, answer: Result<Vms, Failure>, acted: bool) {
        if acted {
            self.vms.acting = None;
        }
        match answer {
            Ok(vms) => {
                self.vms.known.insert(home, Ok(vms));
            }
            // What was known stays. The list is asked again on the next visit.
            Err(failure) if acted => self.vms.failed = Some((home, failure)),
            Err(failure) => {
                self.vms.known.insert(home, Err(failure));
            }
        }
    }

    /// Adds the machine as a computer of its own, reached through the one it runs on. The user still writes the
    /// name to sign in with, which only the guest knows.
    pub fn work_on_vm(&mut self, home: Home, address: Option<String>, tx: &mut Tx) {
        let target = address.unwrap_or_default();
        let said = match home {
            Some(server) => format!("{server},{target}"),
            None => target,
        };
        self.join_written(said, tx);
    }

    fn do_asked(&mut self) {
        if let Some((home, vm, act)) = self.vms.asking.take() {
            self.act_on_vm(home, vm, act);
        }
    }
}

/// As libvirt counts it: 16 GB are 16 GiB.
fn gib(bytes: u64) -> String {
    let gib = bytes as f64 / (1u64 << 30) as f64;
    if gib.fract() == 0.0 { format!("{gib:.0} GB") } else { format!("{gib:.1} GB") }
}

/// The next free name for a snapshot.
fn next_snapshot(vm: &Vm) -> String {
    let taken = vm.snapshots.iter().filter_map(|it| it.strip_prefix("crucible-")?.parse::<u32>().ok());
    format!("crucible-{}", taken.max().unwrap_or(0) + 1)
}

/// A group for each computer with libvirt.
pub fn groups(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    if let Some((home, vm, act)) = &app.vms.asking {
        let (title, why, label) = match act {
            VmAct::PowerOff => (texts.vm_power_off, texts.vm_power_off_why, texts.vm_power_off),
            VmAct::Revert { .. } => (texts.vm_revert, texts.vm_revert_why, texts.vm_revert),
            _ => (texts.vm_delete_snapshot, texts.vm_delete_snapshot_why, texts.delete),
        };
        let place = app.name_of(home);
        let title = match act {
            VmAct::Revert { snapshot } | VmAct::DeleteSnapshot { snapshot } => {
                format!("{title}: {vm} · {snapshot} ({place})")
            }
            _ => format!("{title}: {vm} ({place})"),
        };
        crate::confirm::Confirm {
            key: "vm-act",
            title: &title,
            why,
            lines: Vec::new(),
            cancel: (texts.cancel, |app: &mut App| app.vms.asking = None),
            act: Some((label, App::do_asked)),
            harmless: false,
        }
        .show(look, layer);
    }
    let known = app.vms.known.iter().filter_map(|(home, it)| match it {
        Ok(Vms { libvirt: None }) => None,
        Ok(Vms { libvirt: Some(listed) }) => Some((home, listed.as_deref().map_err(String::as_str))),
        Err(failure) => Some((home, Err(failure.message.as_str()))),
    });
    known
        .map(|(home, listed)| {
            let title = match home {
                None => texts.vms.to_owned(),
                Some(_) => format!("{} · {}", texts.vms, app.name_of(home)),
            };
            let mut rows: Vec<El> = match listed {
                Ok([]) => vec![line(look, texts.no_vms, None).key("none")],
                Ok(vms) => {
                    vms.iter().enumerate().flat_map(|(at, vm)| machine(app, home, vm, at, look)).collect()
                }
                Err(said) => vec![line(look, said, None).key("failed")],
            };
            if let Some((_, failure)) = app.vms.failed.as_ref().filter(|(it, _)| it == home) {
                let said = reason::said(failure, texts);
                let said = text(said).key("vm-failed").font(font::SMALL).color(look.theme.attention).wrap();
                rows.push(said.px(14.0).py(10.0));
            }
            let key = match home {
                None => "vms-here".to_owned(),
                Some(address) => format!("vms-{}", address.replace('/', "-")),
            };
            group(look, &key, Some(&title), rows)
        })
        .collect()
}

/// A row for the machine, and one below it for each snapshot.
fn machine(app: &App, home: &Home, vm: &Vm, at: usize, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let mut about = Vec::new();
    if vm.cpus > 0 {
        about.push((texts.vm_cpus)(vm.cpus as usize));
    }
    if vm.memory > 0 {
        about.push(gib(vm.memory));
    }
    let quiet = theme.muted.alpha(theme.muted.a * 0.5);
    let (said, color) = match vm.state {
        VmState::Running => (texts.vm_running, theme.t.success),
        VmState::Paused => (texts.vm_paused, quiet),
        VmState::Off => (texts.vm_off, quiet),
        VmState::Other => (texts.vm_changing, quiet),
    };
    let state = status(dot(color), said, false, look);
    let busy = app.vms.acting.as_ref().is_some_and(|(it, name)| it == home && *name == vm.name);
    let free = app.vms.acting.is_none();
    let order = |act: VmAct| {
        let (home, name) = (home.clone(), vm.name.clone());
        move |app: &mut App| app.act_on_vm(home.clone(), name.clone(), act.clone())
    };
    let ask = |act: VmAct| {
        let (home, name) = (home.clone(), vm.name.clone());
        move |app: &mut App| app.vms.asking = Some((home.clone(), name.clone(), act.clone()))
    };
    let mut controls: Vec<El> = Vec::new();
    if busy {
        controls.push(working(look, theme.muted).key("busy"));
    } else if free {
        match vm.state {
            VmState::Off => {
                controls.push(button(look, texts.vm_start, false, true, order(VmAct::Start)).key("start"))
            }
            VmState::Running | VmState::Paused => controls.extend([
                icon_button(look, &icons::EYE, texts.vm_screen).key("screen").on_press({
                    let (home, name) = (home.clone(), vm.name.clone());
                    move |app: &mut App| app.open_screen(home.clone(), Shown::Vm(name.clone()))
                }),
                icon_button(look, &icons::REFRESH, texts.vm_reboot)
                    .key("reboot")
                    .on_press(order(VmAct::Reboot)),
                icon_button(look, &icons::POWER, texts.vm_shut_down)
                    .key("shut-down")
                    .on_press(order(VmAct::ShutDown)),
                icon_button(look, &icons::PLAYER_STOP_FILLED, texts.vm_power_off)
                    .key("power-off")
                    .on_press(ask(VmAct::PowerOff)),
            ]),
            VmState::Other => controls.push(
                icon_button(look, &icons::PLAYER_STOP_FILLED, texts.vm_power_off)
                    .key("power-off")
                    .on_press(ask(VmAct::PowerOff)),
            ),
        }
        if let Some(address) = vm.addresses.first().filter(|_| vm.state == VmState::Running) {
            let (home, address) = (home.clone(), address.clone());
            controls.insert(
                0,
                icon_button(look, &icons::TERMINAL_2, texts.vm_work_on).key("work-on").on_press(
                    move |app: &mut App, tx: &mut Tx| app.work_on_vm(home.clone(), Some(address.clone()), tx),
                ),
            );
        }
        let snapshot = VmAct::Snapshot { name: next_snapshot(vm) };
        controls.push(
            icon_button(look, &icons::HISTORY, texts.vm_snapshot).key("snapshot").on_press(order(snapshot)),
        );
    }
    let sign = icon(&icons::DEVICE_DESKTOP, 18.0).key("sign").color(theme.muted).a11y_hidden();
    let about = about.join(" · ");
    let detail = (!about.is_empty()).then_some(about.as_str());
    let mut rows =
        vec![led(sign, line(look, &vm.name, detail).child(state).children(controls)).key(format!("vm-{at}"))];
    rows.extend(vm.snapshots.iter().enumerate().map(|(index, snapshot)| {
        let below = el().key("none").size(18.0, 18.0);
        let acts = free.then(|| {
            let revert = VmAct::Revert { snapshot: snapshot.clone() };
            let delete = VmAct::DeleteSnapshot { snapshot: snapshot.clone() };
            [
                icon_button(look, &icons::ARROW_BACK_UP, texts.vm_revert).key("revert").on_press(ask(revert)),
                icon_button(look, &icons::TRASH, texts.vm_delete_snapshot)
                    .key("delete")
                    .on_press(ask(delete)),
            ]
        });
        led(below, line(look, snapshot, Some(texts.vm_snapshot_detail)).children(acts.into_iter().flatten()))
            .key(format!("vm-{at}-snapshot-{index}"))
    }));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_gets_a_name_that_is_free() {
        let mut vm = Vm {
            name: "b".into(),
            state: VmState::Off,
            cpus: 1,
            memory: 0,
            snapshots: Vec::new(),
            addresses: Vec::new(),
        };
        assert_eq!(next_snapshot(&vm), "crucible-1");
        vm.snapshots = vec!["clean".into(), "crucible-2".into(), "crucible-7".into()];
        assert_eq!(next_snapshot(&vm), "crucible-8");
        assert_eq!(gib(16 << 30), "16 GB");
        assert_eq!(gib(3 << 29), "1.5 GB");
    }
}
