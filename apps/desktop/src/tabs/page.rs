//! What the panel shows while it has no tabs: what there is to open, each with its letter.

use crucible_kit::{Button, Kind, Look, Size, keycaps};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::{Menu, MenuEntry, MenuItem, Placement};

use super::Surface;
use crate::app::App;
use crate::sidebar::menu_item;
use crate::terminals::Spot;

const WIDE: f32 = 320.0;

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let t = &look.theme.t;
    let title = text(look.texts.open_surface).key("title").font(font::UI_MEDIUM).color(t.foreground);
    let rows = Surface::ALL.map(|it| line(app, look, it, layer));
    let list = col()
        .key("list")
        .w_full()
        .max_w(WIDE)
        .py(24.0)
        .gap(12.0)
        .child(row().w_full().justify_center().child(title.role("heading")))
        .child(col().key("surfaces").w_full().gap(2.0).children(rows));
    let place = row().w_full().justify_center().child(list);
    let scrolled = col().key("scroll").w_full().min_h(0.0).shrink().scroll(ScrollSpec::default());
    col()
        .key("new-tab")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        // As far above the foot as the tabs are high, so that it is in the middle of the panel.
        .pb(look.bar)
        .justify_center()
        .role("group")
        .label(look.texts.open_surface)
        .focusable(true)
        .no_focus_ring()
        .on_key(App::surface_key)
        .child(scrolled.child(place))
}

fn line(app: &App, look: &Look, surface: Surface, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let name = surface.name(texts);
    let line = row()
        .key(format!("{surface:?}").to_lowercase())
        .w_full()
        .h(32.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .child(icon(surface.sign(), size::ICON).color(t.foreground).a11y_hidden())
        .child(text(name).font(font::UI).color(t.foreground).truncate().grow(1.0));
    let caps = keycaps(look, &[surface.letter().to_string()]).key("key").a11y_hidden();
    if !surface.works(app) {
        let line = line.child(caps).opacity(0.5).role("button").label(name).aria_disabled(true);
        return match surface.why_not(texts) {
            Some(why) => line.help(why),
            None => line,
        };
    }
    let choice = match surface {
        Surface::Terminal => Some(programs(app, look, layer)),
        Surface::Browser => profiles(app, look, layer),
        _ => None,
    };
    let line = line
        .child(row().key("end").gap(2.0).center_y().children(choice).child(caps))
        .role("button")
        .label(name)
        .cursor(Cursor::Pointer)
        .on_press(move |app: &mut App, tx: &mut Tx| app.open_surface(surface, tx))
        .on_hover_change(move |app: &mut App, inside, _| {
            if inside {
                app.strip.lit = Some(surface);
            } else {
                app.strip.lit.take_if(|it| *it == surface);
            }
        });
    if app.strip.lit == Some(surface) { line.fill(t.foreground.alpha(0.06)) } else { line }
}

/// With which logins a page is to be opened, where there is a choice.
fn profiles(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    // A thread's own browser has no logins, and none can be given to it.
    if app.browser_place()?.1.1.is_some() {
        return None;
    }
    let texts = look.texts;
    let sign = Button::sign(&icons::CHEVRON_DOWN, texts.browser_in_profile);
    let sign = sign.kind(Kind::GhostMuted).size(Size::Xs).sign_size(14.0).face(look);
    let menu = Menu::new("profiles")
        .label(texts.browser_in_profile)
        .trigger(sign)
        .placement(Placement::BottomEnd)
        .open_state(&app.strip.profiles, |app: &mut App| &mut app.strip.profiles);
    let menu = app.profiles_offered().into_iter().enumerate().fold(menu, |menu, (at, profile)| {
        let item = MenuItem::new(app.profile_name(profile, texts)).key(format!("profile-{at}"));
        menu.item(item.on_select(move |app: &mut App| {
            app.browse_as(profile);
            app.add_page();
        }))
    });
    Some(menu.build(&look.theme.kit, layer))
}

/// With what a terminal is to be opened.
fn programs(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let sign = Button::sign(&icons::CHEVRON_DOWN, look.texts.open_terminal_with)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .sign_size(14.0)
        .face(look);
    openings(app, look)
        .into_iter()
        .fold(
            Menu::new("programs")
                .label(look.texts.open_terminal_with)
                .trigger(sign)
                .placement(Placement::BottomEnd)
                .open_state(&app.strip.programs, |app: &mut App| &mut app.strip.programs),
            |menu, it| match it {
                MenuEntry::Item(it) => menu.item(*it),
                _ => menu.separator(),
            },
        )
        .build(&look.theme.kit, layer)
}

/// Everything a terminal can be opened with.
pub fn openings(app: &App, look: &Look) -> Vec<MenuEntry> {
    let texts = look.texts;
    let entry = |name: &str, key: &str, program: Option<String>| {
        let item = menu_item(look, &icons::SQUARE_TERMINAL, name, key);
        MenuEntry::item(item.on_select_tx(move |app: &mut App, tx: &mut Tx| {
            app.open_terminal(program.clone(), Spot::Beside, tx);
        }))
    };
    let mut all = vec![entry(texts.terminal, "own", None)];
    if let Some(place) = app.project_place() {
        let item: MenuItem = menu_item(look, &icons::FOLDER, texts.project_terminal, "project");
        all.push(MenuEntry::item(item.on_select_tx(move |app: &mut App, tx: &mut Tx| {
            _ = app.start_in(place, None, None, Spot::Beside, tx);
        })));
    }
    for agent in [false, true] {
        let mut some = app.programs.iter().filter(|it| it.agent == agent).peekable();
        if some.peek().is_some() {
            all.push(MenuEntry::Separator);
        }
        all.extend(some.map(|it| entry(&it.name, &it.id, Some(it.id.clone()))));
    }
    all
}
