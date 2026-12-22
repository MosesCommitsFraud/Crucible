//! One computer as a line: its picture and name, how it is reached and what it says, a switch, and what else can be
//! done with it.

use std::sync::Arc;

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_theme::{font, icons, size};
use rune::{El, Icon, col, icon, row, text};
use rune_kit::{ControlSize, Menu, MenuEntry, MenuItem, Placement, Switch};

use super::{SHAPES, diagnosis, named, picture, reached, renew};
use crate::app::App;
use crate::handing::Home;
use crate::others::Reach;

/// How the computer is reached.
pub fn way(home: &Home, texts: &Texts) -> String {
    match home {
        None => texts.this_device.to_owned(),
        Some(address) => format!("SSH {address}"),
    }
}

/// How the computer is reached, whether it answers, and which version is there.
pub fn about(app: &App, home: &Home, look: &Look) -> String {
    let texts = look.texts;
    let version = match home {
        None => app.daemon.version.clone(),
        Some(address) => app.others.get(address).and_then(|it| it.version.clone()),
    };
    let reach = app.reach_of(home);
    let version = version.filter(|_| reach == Reach::Connected);
    // That it does not answer for a moment is part of it.
    let restarts = home.as_ref().and_then(|it| app.others.get(it)?.renewal.as_ref());
    let restarts = matches!(restarts, Some(renew::Renewal::Restarting { .. }));
    let said = match &reach {
        _ if restarts => texts.host_restarting.to_owned(),
        // Why stands below.
        Reach::Lost(_) => texts.machine_lost.to_owned(),
        it => reached(it, texts),
    };
    let parts = [Some(way(home, texts)), Some(said), version];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

pub fn line(app: &App, home: &Home, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let name = app.name_of(home);
    let reach = app.reach_of(home);
    let off = reach == Reach::Off;
    let dim = |it: El| if off { it.opacity(0.6) } else { it };
    let sign = icon(app.picture_of(home), 16.0).key("sign").color(t.muted_foreground).a11y_hidden();
    let about = about(app, home, look);
    let behind = home.as_ref().and_then(|it| app.behind(it));
    let help = std::iter::once(about.clone()).chain(behind.map(|it| renew::available(it, texts)));
    let help = help.collect::<Vec<_>>().join("\n");
    let renewal = home.as_ref().and_then(|it| app.others.get(it)?.renewal.as_ref());
    // While it gets a newer daemon, it is away for a good reason.
    let lost = home.as_ref().and_then(|it| app.others.get(it)).filter(|_| renewal.is_none());
    let why = lost.and_then(|it| diagnosis::below(app, it, look));
    let tall = why.is_some();
    let words = col()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .child(text(name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate())
        .child(
            text(about.clone())
                .key("about")
                .font(font::SMALL)
                .color(t.muted_foreground)
                .truncate()
                .help(help),
        )
        .children(renewal.map(|it| renew::progress(it, look)))
        .children(why);
    let switch = home.clone().map(|address| {
        Switch::new(!off)
            .key("switch")
            .label(if off { texts.switch_on } else { texts.switch_off }.replacen("{}", &name, 1))
            .hide_label()
            .control_size(ControlSize::Small)
            .on_toggle(move |app: &mut App| app.switch_environment(&address, off))
            .build(&look.theme.kit)
            .min_h(size::TARGET)
            .center_y()
    });
    let renew = home.as_ref().and_then(|it| renew::button(app, it, look));
    let ends = row()
        .key("ends")
        .gap(4.0)
        .center_y()
        .children(renew)
        .children(switch)
        .child(more(app, home, look, layer));
    let place = home.as_deref().map_or("this".to_owned(), |it| it.replace('/', "-"));
    // Next to what is said about it, the sign and the switch stay with the name.
    let line = row().key(format!("environment-{place}")).w_full().px(16.0).py(10.0).gap(12.0);
    let line = if tall { line.items_start() } else { line.center_y() };
    line.child(dim(sign)).child(dim(words)).child(ends)
}

/// The menu behind the three dots.
pub fn more(app: &App, home: &Home, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let state = app.environments.menus.get(home).cloned().unwrap_or_default();
    let name = app.name_of(home);
    let face = Button::sign(&icons::ELLIPSIS, texts.environment_more)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .on(state.is_open())
        .face(look);
    let item = |key: &str, glyph: &'static Icon, name: &str| {
        MenuItem::new(name.to_owned()).key(key.to_owned()).icon(glyph)
    };
    let (found, now) = (app.found_shape(home), app.shape_of(home));
    let shapes = SHAPES.into_iter().map(|it| {
        let of = home.clone();
        let entry = item(named(it, texts), picture(it), named(it, texts)).radio(it == now);
        let entry = if it == found { entry.badge(texts.shape_found) } else { entry };
        MenuEntry::item(entry.on_select(move |app: &mut App| app.choose_shape(&of, it)))
    });
    let (of, renamed) = (home.clone(), home.clone());
    let mut menu = Menu::new(format!("environment-menu-{}", home.as_deref().unwrap_or_default()))
        .label(format!("{}: {name}", texts.environment_more))
        .trigger(face)
        .placement(Placement::BottomEnd)
        .open_state(&state, move |app: &mut App| app.environments.menus.entry(of.clone()).or_default())
        .item(item("icon", picture(now), texts.environment_icon).submenu_entries(shapes.collect()))
        .item(
            item("rename", &icons::PENCIL, texts.rename_menu)
                .on_select_tx(move |app: &mut App, tx| app.rename_environment(renamed.clone(), tx)),
        );
    if let Some(address) = home {
        let of = |act: fn(&mut App, &Arc<str>)| {
            let address = address.clone();
            move |app: &mut App| act(app, &address)
        };
        let other = app.others.get(address);
        if other.is_some_and(|it| it.reach == Reach::Connected) {
            menu = menu
                .separator()
                .item(
                    item("restart", &icons::REFRESH_CW, texts.restart_menu)
                        .on_select(of(|app, it| app.others.powering = Some((it.clone(), true)))),
                )
                .item(
                    item("shut-down", &icons::POWER, texts.shut_down_menu)
                        .on_select(of(|app, it| app.others.powering = Some((it.clone(), false)))),
                );
        } else if other.and_then(App::wakeable).is_some() {
            menu = menu.separator().item(
                item("wake", &icons::POWER, texts.wake_machine)
                    .help(texts.wake_machine_detail)
                    .on_select(of(|app, it| app.wake(it))),
            );
        }
        menu = menu.separator().item(
            item("remove", &icons::TRASH_2, texts.remove_environment)
                .danger(true)
                .on_select(of(|app, it| app.others.removing = Some(it.clone()))),
        );
    }
    // The menu finds its place by the key of the button.
    row().key("more").child(menu.build(&look.theme.kit, layer))
}
