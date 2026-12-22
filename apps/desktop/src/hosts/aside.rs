//! The machines at the bottom of the sidebar: one press away what each uses, its screen and its power, and a line for
//! whatever starts or stops there.

use crucible_kit::Look;
use crucible_proto::machine::{Doing, MachineNow};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Key, KeyEvent, LiveRegion, ScrollSpec, Tx, col, icon, row, spacer, text};
use rune_kit::{Placement, Popover};

use super::State;
use super::overview::{overview, state};
use crate::app::App;
use crate::handing::Home;
use crate::others::Reach;
use crate::settings::Page;

const WIDTH: f32 = 480.0;

impl App {
    /// The machines of this computer and of all that are connected.
    fn hosts_at_hand(&self) -> impl Iterator<Item = (&Home, &MachineNow)> {
        let known = self.hosts.known.iter();
        let known = known.filter(|(home, _)| home.is_none() || self.reach_of(home) == Reach::Connected);
        known.flat_map(|(home, all)| all.iter().map(move |it| (home, it)))
    }

    /// Whether there is anything to show, and whether any of it is on.
    pub fn hosts_on(&self) -> Option<bool> {
        let mut any = None;
        for (_, now) in self.hosts_at_hand() {
            let on = State::of(&now.machine, now.seen.as_ref(), now.doing) == State::Online;
            any = Some(any.unwrap_or(false) || on);
        }
        any
    }
}

/// `trigger` with the window that it opens.
pub fn popover(app: &App, trigger: El, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let open = app.hosts.shown;
    let trigger = if open { trigger.fill(look.theme.t.row_hover) } else { trigger };
    let trigger = trigger.expanded(open).on_press(|app: &mut App| {
        app.hosts.shown = !app.hosts.shown;
        app.hosts.asked = None;
    });
    let mut popover = Popover::new("hosts-aside")
        .trigger(trigger)
        .label(texts.machines)
        .open(open)
        .placement(Placement::TopStart)
        .boundary(crate::view::BELOW_BAR)
        .padding(0.0)
        .width(WIDTH)
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && std::mem::take(&mut app.hosts.shown)
        })
        .on_close(|app: &mut App| app.hosts.shown = false);
    // Their menus open above it.
    let mut above = Vec::new();
    if open {
        popover = popover.child(body(app, look, &mut above));
    }
    let trigger = popover.build(&look.theme.kit, layer);
    layer.extend(above);
    trigger
}

fn body(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = text(texts.machines).key("title").font(font::UI_MEDIUM).color(t.foreground);
    let way = row()
        .key("settings")
        .h(size::TARGET)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("link")
        .label(texts.host_settings)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .hover_group()
        .child(
            text(texts.host_settings).font(font::SMALL).color(t.muted_foreground).group_color(t.foreground),
        )
        .on_press(|app: &mut App| {
            app.hosts.shown = false;
            app.show_page(Page::Machines);
        });
    let head = row().key("head").w_full().gap(8.0).center_y().child(title).child(spacer()).child(way);
    let all = app.hosts_at_hand().map(|(home, now)| {
        // Two computers may look after machines of the same name.
        let key = format!("of-{}", home.as_deref().unwrap_or("here"));
        col()
            .key(format!("{key}-{}", now.machine.id))
            .w_full()
            .child(overview(app, home, now, None, look, layer))
    });
    let all: Vec<El> = all.collect();
    let list = col().key("list").w_full().gap(16.0).children(all);
    col()
        .key("body")
        .w_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .px(12.0)
        .py(8.0)
        .gap(12.0)
        .child(head)
        .child(list)
}

/// A line for each machine, virtual or not, that is starting, stopping or restarting.
pub fn changing(app: &App, look: &Look) -> Option<El> {
    let t = &look.theme.t;
    let line = |key: String, name: &str, doing: Doing| {
        let sign = icon(&icons::HARD_DRIVE, 14.0).key("sign").color(t.muted_foreground).a11y_hidden();
        let name = text(name.to_owned()).key("name").w(0.0).grow(1.0);
        let name = name.font(font::SMALL).color(t.sidebar_foreground).truncate();
        row()
            .key(key)
            .w_full()
            .gap(8.0)
            .center_y()
            .child(sign)
            .child(name)
            .child(state(State::Doing(doing), look))
    };
    let mut lines = Vec::new();
    for (home, now) in app.hosts_at_hand() {
        let key = format!("{}-{}", home.as_deref().unwrap_or("here"), now.machine.id);
        if let Some(doing) = now.doing {
            lines.push(line(key.clone(), &now.machine.name, doing));
        }
        for vm in &now.machine.vms {
            if let Some(doing) = now.vms_doing.get(&vm.id) {
                lines.push(line(format!("{key}-{}", vm.id), &vm.name, *doing));
            }
        }
    }
    let any = !lines.is_empty();
    any.then(|| {
        let list = col().key("hosts-changing").w_full().px(8.0).py(4.0).gap(4.0).children(lines);
        list.live_region(LiveRegion::Polite)
    })
}
