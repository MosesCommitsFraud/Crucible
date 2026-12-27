//! The settings page with the machines each computer looks after, and what is asked before something ends there.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_proto::machine::{AgentAccess, Machine, MachineAct, MachineNow, VmPower, VmRuns};
use crucible_theme::{font, icons};
use rune::{El, row, spacer, text};
use rune_kit::MenuItem;

use super::overview::{More, overview};
use super::{Draft, copies, editor};
use crate::app::App;
use crate::confirm::Confirm;
use crate::handing::Home;
use crate::others::Reach;
use crate::settings::{card, headed, heading, rule};

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let mut reached = app.homes();
    reached.retain(|it| app.reach_of(it) == Reach::Connected || it.is_none());
    let several = reached.len() > 1;
    let mut all: Vec<El> = reached.iter().map(|it| group(app, it, several, look, layer)).collect();
    // What libvirt runs on the computers that are connected themselves.
    all.extend(crate::vms::groups(app, look, layer));
    all.push(crate::screen::group_of(app, look, layer));
    all
}

/// `several` says that other computers look after some too, so that each has to be named.
fn group(app: &App, home: &Home, several: bool, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    // The page is named after them, so only which computer knows them is left to say.
    let title = if several { vec![heading(look, app.name_of(home)), rule(look)] } else { vec![spacer()] };
    let of = home.clone();
    let add = Button::new(texts.host_add)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .glyph(&icons::PLUS)
        .build(look, move |app: &mut App| app.hosts.editing = Some(Draft::new(of.clone())))
        .key("add");
    let head = row().key("head").w_full().min_h(28.0).px(16.0).gap(8.0).center_y();
    let head = head.children(title).child(add);
    let known = app.hosts.known.get(home).map(Vec::as_slice).unwrap_or_default();
    let rows = if known.is_empty() {
        let none = text(texts.hosts_none).key("none").font(font::UI).color(t.muted_foreground);
        vec![none.w_full().wrap().px(16.0).py(12.0)]
    } else {
        known.iter().map(|it| line(app, home, it, look, layer)).collect()
    };
    let key =
        home.as_deref().map_or_else(|| "machines".into(), |it| format!("machines-{}", it.replace('/', "-")));
    headed(&key, head, card(look, rows))
}

fn line(app: &App, home: &Home, now: &MachineNow, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let (of, machine) = (home.clone(), now.machine.clone());
    let edit = Button::new(texts.edit)
        .kind(Kind::Outline)
        .size(Size::Xs)
        .build(look, move |app: &mut App| app.hosts.editing = Some(Draft::of(of.clone(), &machine)))
        .key("edit");
    let (of, id) = (home.clone(), now.machine.id.clone());
    let remove = MenuItem::new(texts.remove)
        .key("remove")
        .danger(true)
        .on_select(move |app: &mut App| app.hosts.removing = Some((of.clone(), id.clone())));
    let about = format!("{} · {}", now.machine.ssh.target, allowed(now.machine.agents, texts));
    let more = More { about, buttons: vec![edit], items: vec![remove] };
    let machine = overview(app, home, now, Some(more), look, layer);
    row().key(format!("line-{}", now.machine.id)).w_full().px(16.0).py(12.0).child(machine)
}

/// What agents may do with it, in a few words.
fn allowed(may: AgentAccess, texts: &Texts) -> String {
    let all = [
        (may.see, texts.host_sees),
        (may.run, texts.host_runs),
        (may.power, texts.host_powers),
        (may.control, texts.host_controls),
        (may.copies, texts.host_copies),
    ];
    let all: Vec<&str> = all.iter().filter(|it| it.0).map(|it| it.1).collect();
    if all.is_empty() {
        return texts.host_agents_none.to_owned();
    }
    texts.host_agents_may.replacen("{}", &all.join(", "), 1)
}

pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    if let Some(draft) = &app.hosts.editing {
        editor::dialog(app, draft, look, layer);
    }
    if let Some(making) = &app.hosts.making {
        copies::dialog(app, making, look, layer);
    }
    if let Some((home, id, act)) = &app.hosts.asking {
        // It may have been removed while the question was there.
        if let Some(now) = app.host(home, id) {
            ask(now, act, &app.hosts.left, look, layer);
        }
    }
    if let Some((home, id)) = &app.hosts.removing
        && let Some(now) = app.host(home, id)
    {
        let texts = look.texts;
        Confirm {
            key: "remove-host",
            title: &texts.host_remove_ask.replacen("{}", &now.machine.name, 1),
            why: texts.host_remove_why,
            lines: Vec::new(),
            cancel: (texts.cancel, |app| app.hosts.removing = None),
            act: Some((texts.remove, App::forget_host)),
            harmless: false,
        }
        .show(look, layer);
    }
}

/// The names of the virtual machines that run there.
fn running(now: &MachineNow) -> Vec<&str> {
    let seen = now.seen.iter().flat_map(|it| &it.vms).filter(|it| it.runs == VmRuns::Running);
    let name = |machine: &'_ Machine, id: &Option<String>| {
        machine.vms.iter().position(|it| Some(&it.id) == id.as_ref())
    };
    seen.map(|it| name(&now.machine, &it.id).map_or(&*it.domain, |at| &now.machine.vms[at].name)).collect()
}

fn ask(now: &MachineNow, act: &MachineAct, left: &[String], look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let running = running(now);
    let with_vms = || match running.as_slice() {
        [] => texts.host_ends.to_owned(),
        all => texts.host_ends_vms.replacen("{}", &all.join(", "), 1),
    };
    let own = &now.machine.name;
    // Nothing is lost when others give up what they do not need.
    let harmless = matches!(
        act,
        MachineAct::Copy { share: true, .. } | MachineAct::Vm { act: VmPower::StartSharing, .. }
    );
    let (title, why, act) = match act {
        _ if harmless => {
            let act = if matches!(act, MachineAct::Copy { .. }) { texts.copy_make } else { texts.vm_start };
            (texts.memory_ask.to_owned(), texts.memory_ask_why.to_owned(), act)
        }
        MachineAct::Vm { vm, act: VmPower::PowerOff } => {
            let name = now.machine.vms.iter().find(|it| it.id == *vm).map_or(vm, |it| &it.name);
            (
                texts.host_force_off_ask.replacen("{}", name, 1),
                texts.host_force_off_why.to_owned(),
                texts.host_force_off,
            )
        }
        MachineAct::Delete { vm, unsaved, .. } => {
            let name = now.machine.vms.iter().find(|it| it.id == *vm).map_or(vm, |it| &it.name);
            let why = match (unsaved, left.is_empty()) {
                (false, _) => texts.copy_delete_why,
                (true, true) => texts.copy_delete_unseen,
                (true, false) => texts.copy_delete_left,
            };
            (texts.copy_delete_ask.replacen("{}", name, 1), why.to_owned(), texts.copy_delete)
        }
        MachineAct::Restart => (texts.host_restart_ask.replacen("{}", own, 1), with_vms(), texts.vm_reboot),
        _ => (texts.host_shut_down_ask.replacen("{}", own, 1), with_vms(), texts.vm_shut_down),
    };
    let lines: Vec<String> = if harmless {
        left.iter().filter_map(|it| copies::other(&now.machine, it, texts.memory_gives, texts)).collect()
    } else {
        left.to_vec()
    };
    let ink = look.theme.t.muted_foreground;
    let folder = |(at, it): (usize, &String)| {
        text(it.clone()).key(format!("left-{at}")).font(font::SMALL).color(ink).wrap().wrap_anywhere()
    };
    Confirm {
        key: "ask-host",
        title: &title,
        why: &why,
        lines: lines.iter().enumerate().map(folder).collect(),
        cancel: (texts.cancel, |app| {
            app.hosts.asking = None;
            app.hosts.left.clear();
        }),
        act: Some((act, App::act_as_asked)),
        harmless,
    }
    .show(look, layer);
}
