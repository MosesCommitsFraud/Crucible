//! Where the agent of a thread does its work: on this computer, on a machine the user looks after, or on one of its
//! virtual ones. It can be changed at any time and holds from the next message on.

use crucible_kit::Look;
use crucible_proto::machine::MachineNow;
use crucible_proto::{Command, WorkOn};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Icon, Key, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::{Placement, Popover};

use crate::app::App;
use crate::info::lines::{line as detail, select};
use crate::strip::quiet;

/// How high a line of the list is.
const HIGH: f32 = 29.0;
/// Room for a name and for why it cannot be chosen.
const WIDTH: f32 = 380.0;
/// How long a name gets beside that.
const NAME: f32 = 160.0;

struct Place {
    on: Option<WorkOn>,
    name: String,
    /// The name with that of the machine a virtual one runs on.
    path: String,
    sign: &'static Icon,
    /// The first virtual machine stands right below its machine.
    first: bool,
    /// Why it cannot be chosen.
    blocked: Option<&'static str>,
}

impl Place {
    fn key(&self) -> String {
        key(self.on.as_ref())
    }
}

fn key(on: Option<&WorkOn>) -> String {
    match on {
        None => "work-here".into(),
        Some(WorkOn { machine, vm: None }) => format!("work-on-{machine}"),
        Some(WorkOn { machine, vm: Some(vm) }) => format!("work-on-{machine}-{vm}"),
    }
}

/// This computer, then each machine with its virtual ones below it. What was chosen and is gone stays to be seen.
fn places(app: &App, look: &Look) -> Vec<Place> {
    let texts = look.texts;
    let home = app.elsewhere().map(|it| it.address.clone());
    let known: &[MachineNow] = app.hosts.known.get(&home).map(Vec::as_slice).unwrap_or_default();
    let place = |on, name: &str, sign| Place {
        on,
        name: name.to_owned(),
        path: name.to_owned(),
        sign,
        first: false,
        blocked: None,
    };
    let mut all = vec![place(None, texts.this_machine, &icons::LAPTOP)];
    for machine in known.iter().map(|it| &it.machine) {
        let blocked = (!machine.agents.run).then_some(texts.work_on_not_allowed);
        let on = WorkOn { machine: machine.id.clone(), vm: None };
        all.push(Place { blocked, ..place(Some(on.clone()), &machine.name, &icons::HARD_DRIVE) });
        all.extend(machine.vms.iter().enumerate().map(|(at, vm)| {
            let sign = match &vm.guest {
                None => &icons::MONITOR,
                Some(guest) if guest.windows => &icons::WINDOWS,
                Some(_) => &icons::LINUX,
            };
            let on = WorkOn { vm: Some(vm.id.clone()), ..on.clone() };
            Place {
                path: format!("{} › {}", machine.name, vm.name),
                first: at == 0,
                blocked: blocked.or(vm.guest.is_none().then_some(texts.work_on_no_guest)),
                ..place(Some(on), &vm.name, sign)
            }
        }));
    }
    let chosen = app.works_on();
    if !all.iter().any(|it| it.on.as_ref() == chosen) {
        all.push(place(chosen.cloned(), texts.work_on_gone, &icons::HARD_DRIVE));
    }
    all
}

impl App {
    fn works_on(&self) -> Option<&WorkOn> {
        self.thread().map_or(self.work_on.as_ref(), |it| it.work_on.as_ref())
    }

    fn work_on(&mut self, on: Option<WorkOn>) {
        self.choosing_place = None;
        match self.open {
            Some(thread) if self.works_on() != on.as_ref() => self.run(Command::WorkOn { thread, on }),
            Some(_) => {}
            None => self.work_on = on,
        }
    }
}

/// Where the work is done, in the words of the button. `None` without a machine to choose.
pub fn chosen(app: &App, look: &Look) -> Option<(String, &'static Icon)> {
    let all = places(app, look);
    let chosen = app.works_on();
    let now = all.iter().find(|it| it.on.as_ref() == chosen)?;
    (all.len() > 1).then(|| (now.path.clone(), now.sign))
}

/// The button below the field of a new thread.
pub fn button(app: &App, look: &Look, short: bool, layer: &mut Vec<El>) -> Option<El> {
    let (path, sign) = chosen(app, look)?;
    let trigger = quiet(sign, &path, short, look);
    Some(menu(app, "work-on", (trigger, &path), Placement::BottomStart, look, layer))
}

/// The line in the card about an open thread.
pub fn line(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (path, sign) = chosen(app, look)?;
    let open = app.choosing_place == Some("details-work-on");
    let trigger = select(detail(sign, &path, look), look.texts.work_on.to_owned(), open, look);
    Some(menu(app, "details-work-on", (trigger, &path), Placement::BottomEnd, look, layer))
}

fn menu(
    app: &App,
    key: &'static str,
    (trigger, path): (El, &str),
    placement: Placement,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let texts = look.texts;
    let open = app.choosing_place == Some(key);
    let trigger = trigger
        .key(key)
        .label(texts.work_on)
        .description(path.to_owned())
        .help(texts.work_on_place.replacen("{}", path, 1))
        .expanded(open)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.choosing_place = (!open).then_some(key);
            tx.focus_when_shown(self::key(app.works_on()), tx.focus_visible());
        });
    let mut popover = Popover::new(format!("{key}-menu"))
        .trigger(trigger)
        .label(texts.work_on)
        .open(open)
        .placement(placement)
        .boundary(crate::view::BELOW_BAR)
        .gutter(4.0)
        .padding(4.0)
        .width(WIDTH)
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && app.choosing_place.take().is_some()
        })
        .on_close(|app: &mut App| app.choosing_place = None);
    if open {
        popover = popover.child(list(app, look));
    }
    popover.build(&look.theme.kit, layer)
}

fn list(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = text(texts.work_on).font(font::SMALL_MEDIUM).color(t.muted_foreground);
    let chosen = app.works_on();
    let all = places(app, look).into_iter().map(|it| {
        let on = it.on.as_ref() == chosen;
        entry(it, on, look)
    });
    let all = col()
        .key("all")
        .w_full()
        .role("menu")
        .label(texts.work_on)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Both)
        .children(all);
    col().w_full().child(row().key("title").h(28.0).px(8.0).center_y().child(title)).child(all)
}

fn entry(place: Place, on: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let vm = place.on.as_ref().is_some_and(|it| it.vm.is_some());
    // Up to the sign of the machine it runs on.
    let elbow = vm.then(|| {
        let up = if place.first { 16.0 } else { HIGH };
        let ink = t.muted_foreground.alpha(t.muted_foreground.a * 0.6);
        el().key("elbow")
            .absolute(14.0, HIGH / 2.0 - up)
            .size(12.0, up)
            .border_sides([0.0, 0.0, 1.0, 1.0], ink)
            .a11y_hidden()
    });
    let sign = icon(place.sign, 12.0).key("sign").color(t.muted_foreground).a11y_hidden();
    let name = text(place.name.clone()).key("name").font(font::UI).color(t.foreground).truncate();
    let name = if place.blocked.is_some() { name.max_w(NAME) } else { name.shrink() };
    let why = place
        .blocked
        .map(|it| text(it).key("why").font(font::UI).color(t.muted_foreground).truncate().shrink());
    let line = row()
        .key(place.key())
        .w_full()
        .h(HIGH)
        .pl(if vm { 28.0 } else { 8.0 })
        .pr(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .role("menuitemradio")
        .checked(on)
        .label(place.path.clone())
        .children(elbow)
        .child(sign)
        .child(name)
        .children(why);
    if let Some(why) = place.blocked {
        return line.opacity(size::OFF).cursor(Cursor::NotAllowed).disabled(true).description(why);
    }
    let lit = t.foreground.alpha(0.08);
    let to = place.on;
    line.fill(if on { lit } else { Color::TRANSPARENT })
        .hover(lit)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, -2.0, t.ring)
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.work_on(to.clone());
            app.write(tx);
        })
}
