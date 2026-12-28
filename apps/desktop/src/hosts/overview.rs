//! One machine: whether it is on, what it uses, its screen and its power, and the same for its virtual machines.

use crucible_kit::{Button, Kind, Look, Size, Texts, working};
use crucible_proto::machine::{
    Answers, Doing, FoundScreen, MachineAct, MachineNow, MachineVm, VmPower, VmRuns, VmSeen,
};
use crucible_theme::{font, icons};
use rune::{Color, El, col, el, row, text};
use rune_kit::{Menu, MenuItem, Placement};

use super::copies::gigabytes;
use super::{Making, State, place, used};
use crate::app::App;
use crate::handing::Home;
use crate::screen::Shown;
use crate::storage;
use crate::usage::span;

/// What the settings add to a machine.
pub struct More {
    /// A line below its name.
    pub about: String,
    pub buttons: Vec<El>,
    pub items: Vec<MenuItem>,
}

/// The machine, or one of its virtual ones, that something is about.
pub struct This<'a> {
    pub app: &'a App,
    pub home: &'a Home,
    pub now: &'a MachineNow,
}

fn named(state: State, texts: &Texts) -> &'static str {
    match state {
        State::Doing(Doing::Starting) => texts.host_starting,
        State::Doing(Doing::Stopping) => texts.host_stopping,
        State::Doing(Doing::Creating) => texts.copy_making,
        State::Doing(Doing::Deleting) => texts.copy_deleting,
        State::Doing(Doing::Restarting) => texts.host_restarting,
        State::Online => texts.host_online,
        State::Asleep => texts.host_asleep,
        State::Offline => texts.host_offline,
        State::Failed => texts.host_failed,
        State::Unknown => texts.host_unknown,
    }
}

pub fn dot(color: Color) -> El {
    el().key("dot").size(6.0, 6.0).radius(3.0).fill(color)
}

fn ring(look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    el().key("dot").size(6.0, 6.0).radius(3.0).border(1.0, muted.alpha(muted.a * 0.5))
}

pub fn status(mark: El, said: &str, bad: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let ink = if bad { t.destructive_foreground } else { t.muted_foreground };
    let said = text(said.to_owned()).key("said").font(font::SMALL).color(ink);
    row().key("state").gap(6.0).center_y().child(mark.a11y_hidden()).child(said)
}

/// A mark and a word: green while it answers, grey while it sleeps, red if it does not let the daemon in.
pub fn state(state: State, look: &Look) -> El {
    let t = &look.theme.t;
    let mark = match state {
        State::Doing(_) => working(look, t.muted_foreground).key("dot"),
        State::Online => dot(t.success),
        State::Asleep | State::Offline => dot(t.muted_foreground.alpha(t.muted_foreground.a * 0.5)),
        State::Failed => dot(t.destructive),
        State::Unknown => ring(look),
    };
    status(mark, named(state, look.texts), state == State::Failed, look)
}

fn vm_state(runs: VmRuns, doing: Option<Doing>, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    if let Some(doing) = doing {
        return state(State::Doing(doing), look);
    }
    let quiet = t.muted_foreground.alpha(t.muted_foreground.a * 0.5);
    let (mark, said) = match runs {
        VmRuns::Running => (dot(t.success), texts.vm_running),
        VmRuns::Paused => (dot(quiet), texts.vm_paused),
        VmRuns::Off => (dot(quiet), texts.vm_off),
        VmRuns::Stopping => (dot(quiet), texts.host_stopping),
        VmRuns::Crashed => (dot(t.destructive), texts.vm_crashed),
        VmRuns::Asleep => (dot(quiet), texts.vm_suspended),
        VmRuns::Unknown => (ring(look), texts.host_unknown),
    };
    status(mark, said, runs == VmRuns::Crashed, look)
}

pub fn small(words: &str) -> Button<'_> {
    Button::new(words).kind(Kind::Outline).size(Size::Xs)
}

impl This<'_> {
    pub fn id(&self) -> &str {
        &self.now.machine.id
    }

    pub fn act(&self, act: MachineAct) -> impl Fn(&mut App) + 'static {
        let (home, id) = (self.home.clone(), self.id().to_owned());
        move |app: &mut App| app.act_on_host(home.clone(), &id, act.clone())
    }

    /// Does it once the user says yes.
    fn ask(&self, act: MachineAct) -> impl Fn(&mut App) + 'static {
        let (home, id) = (self.home.clone(), self.id().to_owned());
        move |app: &mut App| app.hosts.asking = Some((home.clone(), id.clone(), act.clone()))
    }

    fn screen(&self, vm: Option<&MachineVm>, look: &Look) -> El {
        let texts = look.texts;
        let name = vm.map_or(&self.now.machine.name, |it| &it.name).clone();
        let said = texts.host_show_screen.replacen("{}", &name, 1);
        let shown = Shown::Host { machine: self.id().to_owned(), vm: vm.map(|it| it.id.clone()), name };
        let home = self.home.clone();
        small(texts.vm_screen)
            .glyph(&icons::MONITOR)
            .said(&said)
            .build(look, move |app: &mut App| app.open_screen(home.clone(), shown.clone()))
            .key("screen")
    }

    fn menu(
        &self,
        vm: Option<&MachineVm>,
        groups: Vec<Vec<MenuItem>>,
        enabled: bool,
        look: &Look,
        layer: &mut Vec<El>,
    ) -> El {
        let of = format!(
            "{}:{}",
            self.home.as_deref().unwrap_or_default(),
            place(self.id(), vm.map(|it| &*it.id))
        );
        let state = self.app.hosts.menus.get(&of).cloned().unwrap_or_default();
        let name = vm.map_or(&self.now.machine.name, |it| &it.name);
        let label = look.texts.more_for.replacen("{}", name, 1);
        let face = Button::sign(&icons::ELLIPSIS, &label)
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .enabled(enabled)
            .on(state.is_open())
            .face(look);
        if !enabled {
            return row().key("more").child(face);
        }
        let key = format!("host-menu-{}", of.replace('/', "-"));
        let menu = Menu::new(key)
            .label(label)
            .trigger(face)
            .placement(Placement::BottomEnd)
            .open_state(&state, move |app: &mut App| app.hosts.menus.entry(of.clone()).or_default());
        let parts = groups.into_iter().filter(|it| !it.is_empty()).enumerate();
        let menu = parts.fold(menu, |menu, (at, items)| {
            let menu = if at > 0 { menu.separator() } else { menu };
            items.into_iter().fold(menu, Menu::item)
        });
        // The menu finds its place by the key of the button.
        row().key("more").child(menu.build(&look.theme.kit, layer))
    }
}

pub fn overview(
    app: &App,
    home: &Home,
    now: &MachineNow,
    more: Option<More>,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let this = This { app, home, now };
    let (machine, seen) = (&now.machine, now.seen.as_ref());
    let shown = State::of(machine, seen, now.doing);
    let (busy, changing) = (app.is_host_busy(home, &machine.id, None), now.doing.is_some());
    let host = seen.and_then(|it| it.host.as_ref());
    let online = host.is_some();
    let free = !busy && !changing;
    let has_screen =
        machine.screen.as_ref().and_then(|it| it.port).or(host.and_then(|it| it.screen)).is_some();
    // A Windows cannot say what it is, but shows its desktop to who signs in.
    let signs_in = machine.rdp.is_some() && seen.is_some_and(|it| it.answers != Answers::No);
    let power = if online {
        Some(
            small(texts.vm_shut_down)
                .enabled(free)
                .build(look, this.ask(MachineAct::ShutDown))
                .key("shut-down"),
        )
    } else {
        let wake =
            || small(texts.wake_machine).enabled(free).build(look, this.act(MachineAct::Wake)).key("wake");
        machine.wake.is_some().then(wake)
    };
    let makes = more.is_some() && !machine.templates.is_empty();
    let (about, buttons, items) = match more {
        Some(More { about, buttons, items }) => (Some(about), buttons, items),
        None => (None, Vec::new(), Vec::new()),
    };
    let own = vec![
        MenuItem::new(texts.host_check).key("check").disabled(busy).on_select(this.act(MachineAct::Look)),
        MenuItem::new(texts.vm_reboot)
            .key("restart")
            .danger(true)
            .disabled(!free || !online)
            .on_select(this.ask(MachineAct::Restart)),
    ];
    let words = col()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .child(text(machine.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate())
        .children(
            about.map(|it| text(it).key("about").font(font::SMALL).color(t.muted_foreground).truncate()),
        );
    let head = row()
        .key("head")
        .w_full()
        .min_h(28.0)
        .gap(8.0)
        .center_y()
        .child(words)
        .children((busy && !changing).then(|| working(look, t.muted_foreground).key("busy")))
        .child(state(shown, look))
        .children((online && has_screen || signs_in).then(|| this.screen(None, look)))
        .children(power)
        .children(buttons)
        .child(this.menu(None, vec![own, items], true, look, layer));
    let trouble = |key: &str, said: &str| {
        let said =
            text(said.to_owned()).key(key.to_owned()).font(font::SMALL).color(t.destructive_foreground);
        said.w_full().wrap().wrap_anywhere().selectable(true)
    };
    let why = seen.filter(|_| shown == State::Failed).and_then(|it| it.why.as_deref());
    let no_vms = seen.filter(|_| online && !machine.vms.is_empty()).and_then(|it| it.no_libvirt.as_deref());
    let system = host.map(|it| {
        let up = span(it.up * 1000, texts);
        let said = format!("{} · {}", it.system, texts.host_up.replacen("{}", &up, 1));
        text(said).key("system").font(font::SMALL).color(t.muted_foreground).truncate()
    });
    let templates = makes.then(|| {
        let all = machine.templates.iter().map(|it| super::templates::line(&this, it, online, free, look));
        col().key("templates").w_full().pt(4.0).gap(12.0).children(all.collect::<Vec<_>>())
    });
    let vms = (!machine.vms.is_empty()).then(|| {
        let list = machine.vms.iter().map(|vm| {
            let seen = seen.and_then(|it| it.vms.iter().find(|it| it.id.as_ref() == Some(&vm.id)));
            line(&this, vm, seen, online, look, layer)
        });
        let edge = t.border.alpha(t.border.a * 0.6);
        let list = col().key("vms").w_full().pt(4.0).pl(13.0).gap(12.0).children(list);
        list.border_sides([0.0, 0.0, 0.0, 1.0], edge)
    });
    col()
        .key(format!("host-{}", machine.id))
        .w_full()
        .gap(8.0)
        .role("group")
        .label(machine.name.clone())
        .child(head)
        .children(why.map(|it| trouble("why", it)))
        .children(system)
        .children(host.and_then(|it| used::used(&it.used, look)))
        .children(no_vms.map(|it| trouble("no-vms", it)))
        .children(vms)
        .children(templates)
}

/// One of its virtual machines.
fn line(
    this: &This,
    vm: &MachineVm,
    seen: Option<&VmSeen>,
    online: bool,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let runs = seen.filter(|_| online).map(|it| it.runs).unwrap_or_default();
    let doing = this.now.vms_doing.get(&vm.id).copied();
    let running = runs == VmRuns::Running;
    let on = !matches!(runs, VmRuns::Off | VmRuns::Crashed | VmRuns::Unknown);
    let busy = this.app.is_host_busy(this.home, this.id(), Some(&vm.id));
    let act = |act: VmPower| MachineAct::Vm { vm: vm.id.clone(), act };
    let has_screen =
        vm.screen.is_some() || vm.rdp.is_some() || seen.is_some_and(|it| it.screen != FoundScreen::None);
    let name =
        text(vm.name.clone()).key("name").w(0.0).grow(1.0).font(font::UI).color(t.foreground).truncate();
    let mut head = row()
        .key("head")
        .w_full()
        .min_h(24.0)
        .gap(8.0)
        .center_y()
        .child(name)
        .children((busy && doing.is_none()).then(|| working(look, t.muted_foreground).key("busy")));
    if online {
        let (word, power) =
            if on { (texts.vm_shut_down, VmPower::ShutDown) } else { (texts.vm_start, VmPower::Start) };
        let mut groups = Vec::new();
        if let Some(copy) = &vm.copy {
            let (home, machine) = (this.home.clone(), this.now.machine.clone());
            let (id, copy) = (vm.id.clone(), copy.clone());
            let resize = move |app: &mut App| {
                app.hosts.making = Some(Making::resize(home.clone(), &machine, &id, &copy, on));
            };
            // Nobody can look into one that is off, so that is said right away.
            let looks = running && seen.is_some_and(|it| it.let_in == Some(true));
            let unfinished = vm.copy.as_ref().is_some_and(|it| !it.ready);
            let delete =
                MachineAct::Delete { vm: vm.id.clone(), unsaved: !looks && !unfinished, moved: None };
            groups.push(vec![
                MenuItem::new(texts.copy_resize).key("resize").on_select(resize),
                MenuItem::new(texts.copy_delete).key("delete").danger(true).on_select(this.ask(delete)),
            ]);
        }
        let items = vec![
            MenuItem::new(texts.vm_reboot)
                .key("restart")
                .disabled(!running)
                .on_select(this.act(act(VmPower::Reboot))),
            MenuItem::new(texts.host_force_off)
                .key("force-off")
                .danger(true)
                .disabled(!on)
                .on_select(this.ask(act(VmPower::PowerOff))),
        ];
        groups.insert(0, items);
        groups.extend(super::within::item(this, vm, running, texts).map(|it| vec![it]));
        let still = matches!(doing, Some(Doing::Creating | Doing::Deleting));
        let free = !busy && !still;
        head = head
            .child(vm_state(runs, doing, look))
            .children((running && has_screen).then(|| this.screen(Some(vm), look)))
            .child(small(word).enabled(free).build(look, this.act(act(power))).key("power"))
            .child(this.menu(Some(vm), groups, (on || vm.copy.is_some()) && free, look, layer));
    }
    let seen = seen.filter(|_| running);
    let copy = vm.copy.iter().flat_map(|it| {
        let template = this.now.machine.templates.iter().find(|of| of.id == it.template);
        let of = texts.cousin_of.replacen("{}", template.map_or(&it.template, |it| &it.name), 1);
        // It may have given some up for others, or the user wants it smaller.
        let has = seen.and_then(|it| it.used.memory);
        let size = match has.filter(|has| (has >> 20) + 256 <= u64::from(it.memory)) {
            Some(has) => texts.copy_size_now.replacen("{}", &storage::memory(has, texts), 1).replacen(
                "{}",
                &gigabytes(it.memory),
                1,
            ),
            None => texts.copy_size.replacen("{}", &gigabytes(it.memory), 1),
        };
        let reserved = it.reserved.then(|| texts.copy_is_reserved.to_owned());
        let agent = it.by_agent.then(|| texts.copy_by_agent.to_owned());
        let unfinished = (!it.ready && doing.is_none()).then(|| texts.copy_unfinished.to_owned());
        [Some(of), Some(size.replacen("{}", &it.cpus.to_string(), 1)), reserved, agent, unfinished]
            .into_iter()
            .flatten()
    });
    let found = seen.into_iter().flat_map(|it| {
        let cards = it.used.cards.iter().map(|it| it.name.clone());
        it.address.clone().into_iter().chain(cards)
    });
    let about = Some(copy.chain(found).collect::<Vec<_>>().join(" · ")).filter(|it| !it.is_empty());
    col()
        .key(format!("vm-{}", vm.id))
        .w_full()
        .gap(6.0)
        .child(head)
        .children(
            about.map(|it| text(it).key("about").font(font::SMALL).color(t.muted_foreground).truncate()),
        )
        .children(seen.and_then(|it| used::used(&it.used, look)))
}
