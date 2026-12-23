//! The row of the tabs above what the shown one holds.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, split_path};
use crucible_proto::{Issue, TerminalPlace};
use crucible_theme::{file_icon, font, icons, size};
use rune::{
    Color, Cursor, DragPayload, El, Icon, Mods, PayloadHover, Pixels, PointerEvent, ScrollPos, SurfaceFit,
    Tx, el, icon, row, spacer, text,
};
use rune_kit::{Menu, MenuItem, context_menu};

use super::{Surface, Tab, page};
use crate::app::App;
use crate::pull::signs;
use crate::shortcuts::Shortcut;
use crate::sidebar::menu_item;
use crate::subagents::Busy;
use crate::{aside, header, sidebar};

const TAB: f32 = 24.0;
/// The longest a tab gets.
const WIDEST: f32 = 144.0;
const SIGN: f32 = 12.0;
/// Where the row fades out while more of it is hidden there.
const FADE: f32 = 24.0;

/// `lights` and `buttons` is what the window's own buttons take beside it, and `end` what else stands at its end.
pub fn strip(app: &App, look: &Look, lights: f32, buttons: f32, end: Option<El>, layer: &mut Vec<El>) -> El {
    menu(app, look, layer);
    let bare = app.panel.maximized && !sidebar::shown(app);
    let start = if bare { sidebar::signs(app, lights) } else { 8.0 };
    let tabs = app.panel.tabs.iter().map(|it| tab(app, look, *it));
    let list = row()
        .key("list")
        .shrink()
        .min_w(0.0)
        .h_full()
        .gap(4.0)
        .center_y()
        .scroll_x()
        .scroll_x_wheel(true)
        .scroll_edge_fade(FADE)
        .on_scroll_offset_state(scrolled)
        .role("tablist")
        .children(tabs)
        .child(add(app, look, layer));
    let texts = look.texts;
    let full = header::Panel {
        glyph: if app.panel.maximized { &icons::MINIMIZE_2 } else { &icons::MAXIMIZE_2 },
        said: if app.panel.maximized { texts.restore_panel } else { texts.maximize_panel },
        help: if app.panel.maximized { texts.restore_panel } else { texts.maximize_panel },
        shortcut: Shortcut::MaximizeRight,
        on: Some(app.panel.maximized),
    };
    let full = full.build(app, look, App::toggle_maximized).key("maximize");
    row()
        .key("tabs")
        .w_full()
        .h(look.bar)
        .pl(start)
        .pr(header::inset(buttons))
        .gap(4.0)
        .center_y()
        .window_drag()
        .child(list)
        .child(spacer())
        .children(arrows(app, look))
        .child(
            row()
                .key("panels")
                .gap(4.0)
                .center_y()
                .child(full)
                .children(end)
                .children(header::panels(app, look)),
        )
}

fn scrolled(app: &mut App, at: ScrollPos, tx: &mut Tx) {
    let now = (at.offset[0], at.max[0], at.viewport[0]);
    let seen = |(at, most, _): (f32, f32, f32)| (most > 1.0, at > 1.0, at < most - 1.0);
    // Only the arrows depend on it.
    if seen(std::mem::replace(&mut app.strip.scrolled, now)) == seen(now) {
        tx.live_only();
    }
}

/// While not all tabs have room.
fn arrows(app: &App, look: &Look) -> Option<El> {
    let (at, most, seen) = app.strip.scrolled;
    if most <= 1.0 {
        return None;
    }
    let step = (seen * 0.75).max(120.0);
    let arrow = |key: &'static str, glyph, said, works, to: f32| {
        let button = Button::sign(glyph, said).size(Size::Xs).enabled(works);
        button.build(look, move |_: &mut App, tx: &mut Tx| tx.scroll_to("list", to, 0.0)).key(key)
    };
    let texts = look.texts;
    let left = arrow("left", &icons::CHEVRON_LEFT, texts.scroll_tabs_left, at > 1.0, at - step);
    let right = arrow("right", &icons::CHEVRON_RIGHT, texts.scroll_tabs_right, at < most - 1.0, at + step);
    let both = row().key("arrows").gap(2.0).center_y().role("group").label(texts.scroll_tabs);
    Some(both.child(left).child(right))
}

/// The menu of what there is to open beside the tabs.
fn add(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let said = look.texts.add_surface;
    let sign = Button::sign(&icons::PLUS, said).kind(Kind::GhostMuted).size(Size::Xs).sign_size(14.0);
    let menu = Menu::new("new-tab")
        .label(said)
        .trigger(sign.face(look))
        .show_access_keys(false)
        .open_state(&app.strip.adding, |app: &mut App| &mut app.strip.adding);
    let menu = Surface::ALL.into_iter().fold(menu, |menu, surface| {
        let key = format!("{surface:?}").to_lowercase();
        let item = menu_item(look, surface.sign(), surface.name(look.texts), &key)
            .shortcut(surface.letter())
            .access_key(surface.letter())
            .aria_disabled(!surface.works(app))
            .on_select_tx(move |app: &mut App, tx: &mut Tx| app.open_surface(surface, tx));
        let item = match surface.why_not(look.texts).filter(|_| !surface.works(app)) {
            Some(why) => item.help(why),
            None => item,
        };
        menu.item(match surface {
            Surface::Terminal => item.submenu_entries(page::openings(app, look)),
            _ => item,
        })
    });
    menu.build(&look.theme.kit, layer)
}

struct Face {
    key: String,
    sign: &'static Icon,
    /// Its colour, unless it is that of the words.
    ink: Option<Color>,
    name: String,
    help: Option<&'static str>,
    /// In place of the sign.
    picture: Option<Pixels>,
    /// Something in it is not saved.
    pending: bool,
    /// Someone works there.
    busy: Option<Busy>,
}

fn face(app: &App, look: &Look, tab: Tab) -> Face {
    let texts = look.texts;
    let of = |key: &str, surface: Surface| Face {
        key: key.to_owned(),
        sign: surface.sign(),
        ink: None,
        name: surface.name(texts).to_owned(),
        help: None,
        picture: None,
        pending: false,
        busy: None,
    };
    match tab {
        Tab::Changes => of("changes-tab", Surface::Changes),
        Tab::Files => Face { pending: app.files.is_edited(), ..of("files-tab", Surface::Files) },
        Tab::File(path) => {
            let (key, folder) = (format!("file-{}", path.text().replace('/', ":")), path.folder());
            let sign = file_icon(path.text());
            let (sign, ink) = if folder.is_some() {
                (&icons::FOLDER, None)
            } else {
                (&sign.icon, Some(sign.color(look.theme.dark)))
            };
            let name = split_path(folder.unwrap_or(path.text())).1.to_owned();
            Face { sign, ink, name, pending: app.files.is_edited_at(path.text()), ..of(&key, Surface::Files) }
        }
        Tab::Browser => of("browser-tab", Surface::Browser),
        Tab::Page(id) => {
            let face = of(&format!("page-{}", id.text()), Surface::Browser);
            let name = app.browser.name_of(id.text()).unwrap_or(&face.name).to_owned();
            Face { name, picture: app.icon_of_page(id.text()).cloned(), ..face }
        }
        Tab::New | Tab::Context => Face {
            sign: &icons::LIST_DETAILS,
            name: texts.context.to_owned(),
            ..of("context-tab", Surface::Files)
        },
        Tab::Pulls => of("pulls-tab", Surface::Pulls),
        Tab::Issues => of("issues-tab", Surface::Issues),
        Tab::Subagents => Face { busy: app.busy_helpers(), ..of("subagents-tab", Surface::Subagents) },
        Tab::Links => of("links-tab", Surface::Links),
        Tab::Pull(project, number) => {
            let signs = app.known_pull(project, number).map(|it| signs(it, look)).map(|it| (it.0, it.1));
            Face {
                sign: signs.map_or(Surface::Pull.sign(), |it| it.0),
                ink: signs.map(|it| it.1),
                name: format!("#{number}"),
                ..of(&format!("pull-{project}-{number}"), Surface::Pull)
            }
        }
        Tab::Issue(project, number) => {
            let issue = app.known_issue(project, number);
            let sign = issue.map(|it| crate::issue_list::row::sign(it, look));
            Face {
                sign: sign.map_or(Surface::Issues.sign(), |it| it.0),
                ink: sign.map(|it| it.1),
                name: issue.map_or_else(|| format!("#{number}"), Issue::called),
                ..of(&format!("issue-{project}-{number}"), Surface::Issues)
            }
        }
        Tab::Thread(id) => {
            let thread = app.state.threads.get(&id);
            let side = thread.is_none_or(|it| app.is_side_chat(it));
            Face {
                sign: if side { &icons::MESSAGES_SQUARE } else { &icons::AGENT },
                name: thread.map_or(texts.side_chat, |it| aside::title(app, it, look)).to_owned(),
                busy: thread.and_then(|it| app.sign_of(it)),
                ..of(&format!("thread-{id}"), Surface::Side)
            }
        }
        Tab::Helper(item) => Face {
            sign: &icons::AGENT,
            name: app.chat.agent(item, app.now).map_or(texts.subagent, |it| it.task).to_owned(),
            ..of(&format!("helper-{item}"), Surface::Side)
        },
        Tab::Terminal(id) => {
            let active = app.group_of(tab).map_or(id, |it| it.active);
            let place = app.own_terminals().find(|it| it.id == active).map(|it| it.place);
            let shared = matches!(place, Some(TerminalPlace::Project { .. }));
            Face {
                sign: if shared { &icons::FOLDER } else { &icons::SQUARE_TERMINAL },
                name: app.terminal_name(active, texts),
                help: shared.then_some(texts.project_terminal),
                ..of(&format!("tab-{id}"), Surface::Terminal)
            }
        }
    }
}

fn tab(app: &App, look: &Look, tab: Tab) -> El {
    let t = &look.theme.t;
    let Face { key, sign, ink: own, name, help, picture, pending, busy } = face(app, look, tab);
    let (shown, picked) = (app.panel.shown == tab, app.picked().contains(&tab));
    let ink = if shown || picked { t.foreground } else { t.muted_foreground };
    let drawn = match picture {
        Some(it) => {
            el().size(SIGN, SIGN).clip_rounded(SIGN * size::EMBLEM_ROUND).pixels_fit(&it, SurfaceFit::Fit)
        }
        None => icon(sign, SIGN).color(own.unwrap_or(ink)),
    };
    let help = help.map_or_else(|| name.clone(), |it| format!("{name}\n{it}"));
    let chip = row()
        .key(key.clone())
        .h(TAB)
        .max_w(WIDEST)
        .pl(6.0)
        .pr(8.0)
        .gap(2.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("tab")
        .label(busy.map_or_else(|| name.clone(), |it| format!("{name}, {}", it.name(look.texts))))
        .help(help)
        .a11y_selected(shown || picked)
        .focusable(true)
        .on_press(move |app: &mut App, tx: &mut Tx| app.show_tab(tab, tx))
        .on_press_with(Mods::SHIFT, move |app: &mut App| {
            app.strip.picked = Some(tab).filter(|it| *it != app.panel.shown);
        })
        .on_middle_press(move |app: &mut App| app.close_tabs(vec![tab]))
        .on_secondary_press(move |app: &mut App, at, _| app.strip.menu = Some((tab, at)))
        .child(ends(
            look,
            drawn,
            &name,
            dot(look, pending, busy, own.unwrap_or(ink)),
            move |app: &mut App| app.close_tabs(vec![tab]),
        ))
        .child(text(name).font(font::SMALL).color(ink).group_color(t.foreground).truncate().shrink());
    let chip = carried(app, tab, chip);
    if picked {
        let ring = t.primary.alpha(t.primary.a * 0.5);
        return chip.fill(t.primary.alpha(0.15)).hover_fill(t.primary.alpha(0.2)).border(1.0, ring);
    }
    if !shown {
        return chip.hover_fill(t.foreground.alpha(0.06));
    }
    chip.fill(t.foreground.alpha(0.10)).on_layout_tx(move |app: &mut App, [_, _, width, _], tx: &mut Tx| {
        // Not whenever it moves, because the user may want to see the others.
        if app.strip.seen.replace((tab, width)) != Some((tab, width)) {
            tx.scroll_into_view(key.clone());
        }
    })
}

/// At a corner of the sign, while something in the tab is not saved or someone works there.
fn dot(look: &Look, pending: bool, busy: Option<Busy>, ink: Color) -> Option<El> {
    let t = &look.theme.t;
    let (key, x, y, ink) = match busy {
        Some(it) => ("busy", 8.0, -2.0, if it == Busy::Works { t.muted_foreground } else { t.info }),
        None if pending => ("unsaved", 8.5, 8.5, ink),
        None => return None,
    };
    Some(el().key(key).absolute(x, y).size(6.0, 6.0).radius(3.0).fill(ink).a11y_hidden())
}

/// What the tab holds as a picture, which closes it while the pointer is on the tab.
fn ends(look: &Look, sign: El, name: &str, dot: Option<El>, close: impl Fn(&mut App) + 'static) -> El {
    let t = &look.theme.t;
    let face =
        row().key("sign").absolute(2.0, 2.0).group_opacity(1.0, 0.0).child(sign.a11y_hidden()).children(dot);
    let said = look.texts.close_thing.replace("{}", name);
    let cross = row()
        .key("cross")
        .size(16.0, 16.0)
        .center()
        .radius(size::SMALL_RADIUS)
        .hover_fill(t.muted)
        .child(icon(&icons::X, SIGN).color(t.foreground).a11y_hidden());
    // Easier to hit than it looks, but only to the left, as a short name begins right after it.
    let close = row()
        .key("close")
        .absolute(-6.0, -4.0)
        .size(size::TARGET, size::TARGET)
        .pl(6.0)
        .center_y()
        .group_opacity(0.0, 1.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said)
        .keeps_focus()
        .child(cross)
        .on_press(close);
    row().key("ends").size(16.0, 16.0).child(face).child(close)
}

/// It goes along the row with the pointer, together with those chosen with it.
fn carried(app: &App, tab: Tab, chip: El) -> El {
    let chip = if app.strip.dragged.contains(&tab) { chip.opacity(0.6) } else { chip };
    chip.drag_payload(tab)
        .drag_threshold(6.0)
        .on_payload_drag_start(move |app: &mut App, _, _| {
            let moved = app.with_picked(tab);
            if moved.len() == 1 {
                app.strip.picked = None;
            }
            app.strip.dragged = moved;
        })
        .on_payload_drag_end(|app: &mut App, _, _| app.strip.dragged.clear())
        .accepts_payload(move |app: &App, it: &DragPayload| {
            it.is::<Tab>() && !app.strip.dragged.contains(&tab)
        })
        .on_payload_hover(move |app: &mut App, hover: &PayloadHover, _| {
            if let Some(point) = hover.point().filter(|_| hover.over()) {
                app.carry_over(tab, point);
            }
        })
}

impl App {
    /// Past its middle, `tab` makes room at the side the dragged ones come from.
    fn carry_over(&mut self, tab: Tab, point: PointerEvent) {
        let from = self.strip.dragged.first().and_then(|it| self.panel.at(*it));
        let (Some(from), Some(at)) = (from, self.panel.at(tab)) else { return };
        let past = if from < at { point.x > point.w / 2.0 } else { point.x < point.w / 2.0 };
        // A fast pointer skips those on the way.
        let before = if from < at { at.checked_sub(1) } else { Some(at + 1) };
        let passed = if past { Some(tab) } else { before.and_then(|it| self.panel.tabs.get(it)).copied() };
        if let Some(passed) = passed {
            let moved = self.strip.dragged.clone();
            self.panel.carry(&moved, passed);
        }
    }
}

fn menu(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some((tab, at)) = app.strip.menu else { return };
    let Some(place) = app.panel.at(tab) else { return };
    let texts = look.texts;
    let entry = |key: &str, name: &str, gone: Vec<Tab>| {
        let item = MenuItem::new(name.to_owned()).key(key.to_owned()).aria_disabled(gone.is_empty());
        item.on_select(move |app: &mut App| {
            app.strip.menu = None;
            app.close_tabs(gone.clone());
        })
    };
    let (all, together) = (&app.panel.tabs, app.picked().contains(&tab));
    let others = all.iter().filter(|it| **it != tab).copied().collect();
    let own = match tab {
        Tab::File(path) if path.folder().is_none() => {
            let item = MenuItem::new(texts.copy_path).key("copy-path");
            Some(item.on_select_tx(move |app: &mut App, tx: &mut Tx| {
                app.strip.menu = None;
                tx.copy(app.whole_path(path.text()));
            }))
        }
        Tab::Page(id) => {
            let known = app.browser.page_of(id.text()).is_some();
            let item = MenuItem::new(texts.duplicate_page).key("duplicate").aria_disabled(!known);
            Some(item.on_select(move |app: &mut App| {
                app.strip.menu = None;
                app.duplicate_page(id);
            }))
        }
        _ => None,
    };
    let menu = context_menu("tab-menu", el(), Some(at))
        .label(texts.close)
        .on_close(|app: &mut App| app.strip.menu = None);
    own.into_iter()
        .fold(menu, |menu, it| menu.item(it))
        .item(entry("close", if together { texts.close_picked } else { texts.close }, app.with_picked(tab)))
        .item(entry("close-others", texts.close_others, others))
        .item(entry("close-right", texts.close_right, all[place + 1..].to_vec()))
        .item(entry("close-all", texts.close_all, all.clone()))
        .build_overlay(&look.theme.kit, layer);
}
