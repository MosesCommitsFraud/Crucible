//! The window over the window that holds the settings, and the one of the usage. Their measures are those of T3 Code,
//! see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size, keycaps};
use crucible_theme::{font, icons, size};
use rune::{Color, El, Icon, KeyEvent, ScrollSpec, Shadow, Transition, Tx, col, el, row, spacer, text};
use rune_kit::TextInput;
use rune_kit::headless::Dialog;

use super::lines::sign;
use super::pages::Group;
use super::search::{Place, SEARCH, found};
use super::{Page, Settings};
use crate::app::App;
use crate::confirm::Confirm;
use crate::usage;

const LARGEST: (f32, f32) = (1280.0, 960.0);
/// From this width of the window on there is more room around it.
const ROOMY: f32 = 1024.0;
/// Below this width the list of the pages shows only their pictures.
const NARROW: f32 = 768.0;
const NAVIGATION: f32 = 240.0;
const RAIL: f32 = 56.0;
/// How wide the rows get, and the room beside them.
const ROWS: f32 = 848.0;
const BESIDE: f32 = 24.0;

/// `room` is the size of the window, and `bar` how high its own buttons reach where it has any.
pub fn window(app: &App, look: &Look, room: (f32, f32), bar: f32, layer: &mut Vec<El>) {
    let Some(page) = app.page else { return };
    let t = &look.theme.t;
    let around = if room.0 >= ROOMY { 40.0 } else { 24.0 };
    let above = bar.max(around);
    let wide = (room.0 - 2.0 * around).min(LARGEST.0);
    let high = (room.1 - around - above).min(LARGEST.1);
    let (alone, narrow) = (page == Page::Usage, room.0 < NARROW);
    let navigation = match (alone, narrow) {
        (true, _) => 0.0,
        (_, true) => RAIL,
        _ => NAVIGATION,
    };
    // What opens from a row lies above the window it is in.
    let mut above_all = Vec::new();
    let widest = if alone { usage::WIDE } else { ROWS };
    let rows = (wide - 2.0 - navigation - 2.0 * BESIDE).min(widest);
    let content = col().key("content").w(rows).children(page.rows(app, look, (rows, room.1), &mut above_all));
    let scrolled = col()
        .key("page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(row().key("place").w_full().pt(BESIDE).pb(BESIDE).justify_center().child(content));
    let main = col()
        .key("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(header(app, page, look, wide, &mut above_all))
        // Every page begins at its top.
        .child(col().key(format!("{page:?}")).w_full().grow(1.0).min_h(0.0).child(scrolled));
    let shade = Color::BLACK.alpha(0.4);
    let opening = || Transition::scale(0.985).combined(Transition::opacity());
    let surface = row()
        .w(wide)
        .h(high)
        .radius(size::DIALOG_RADIUS)
        .fill(t.background)
        .box_shadow(Shadow { y: 25.0, blur: 50.0, spread: -12.0, color: shade, ..Shadow::default() })
        .transition(opening());
    // Whatever is cut at the round corners has no shadow of its own.
    let inside = row()
        .key("inside")
        .w_full()
        .h_full()
        .padding(1.0)
        .clip_rounded(size::DIALOG_RADIUS)
        .radius(size::DIALOG_RADIUS)
        .border(1.0, t.border);
    let list = (!alone).then(|| list(app, page, narrow, look));
    // What covers the page comes after it, and the page keeps its place.
    let covers = narrow && (app.page_searching || !app.page_search.text.trim().is_empty());
    let (list, over) = if covers { (Some(el().w(RAIL)), list) } else { (list, None) };
    let dialog = Dialog::new("settings").open(true);
    // The editor of a theme lies above it and can be used at the same time.
    let dialog = if app.themes.draft.is_some() { dialog.modal_scope("window") } else { dialog };
    dialog
        .content_key("settings")
        .label(if alone { look.texts.usage } else { look.texts.settings })
        .on_close(App::leave_settings)
        .on_key(App::settings_key)
        .scrim(el().fill(t.backdrop).backdrop_blur(4.0).transition(Transition::opacity()))
        .layer_box(col().px(around).pt(above).pb(around).center())
        .content(surface.child(inside.children(list).child(main).children(over)))
        .build(layer);
    layer.append(&mut above_all);
    if app.restoring_settings {
        Confirm {
            key: "restore-settings",
            title: look.texts.restore_settings,
            why: look.texts.restore_settings_why,
            lines: Vec::new(),
            cancel: (look.texts.cancel, |app: &mut App| app.restoring_settings = false),
            act: Some((look.texts.reset, App::restore_settings)),
            harmless: false,
        }
        .show(look, layer);
    }
}

impl App {
    /// What is open above the page goes first.
    fn leave_settings(&mut self) {
        if self.agents.coloring.take().is_none() && self.popped.take().is_none() {
            self.close_settings();
        }
    }

    fn restore_settings(&mut self) {
        self.settings = Settings::default();
        (self.list.grouping, self.list.order, self.list.layout) = Default::default();
        self.details.order = Default::default();
        self.restoring_settings = false;
    }
}

/// Says where one is.
fn header(app: &App, page: Page, look: &Look, wide: f32, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let word = |key: &str, it: &str, ink| text(it.to_owned()).key(key).font(font::UI_MEDIUM).color(ink);
    let way = || {
        let slash = text("/").key("slash").font(font::UI).color(t.muted_foreground).a11y_hidden();
        let name = word("name", page.name(texts), t.foreground).truncate().shrink();
        vec![word("settings", texts.settings, t.muted_foreground), slash, name, spacer()]
    };
    // The one of the usage holds its choices too.
    let (said, gap) =
        if page == Page::Usage { (vec![usage::header(app, look, wide, layer)], 4.0) } else { (way(), 12.0) };
    let list = (app.list.grouping, app.list.order) != Default::default()
        || !app.list.layout.is_usual()
        || !app.details.order.is_usual();
    let changed = list || app.settings != Settings::default();
    let restore = (page == Page::General).then(|| {
        Button::new(texts.restore_settings)
            .kind(Kind::Ghost)
            .size(Size::Xs)
            .glyph(&icons::ROTATE_CCW)
            .enabled(changed)
            .build(look, |app: &mut App| app.restoring_settings = true)
            .key("restore")
    });
    let close = Button::sign(&icons::X, texts.close)
        .kind(Kind::GhostMuted)
        .build(look, App::close_settings)
        .key("close");
    row()
        .key("bar")
        .w_full()
        .h(size::HEADER)
        .pl(20.0)
        .pr(8.0)
        .gap(gap)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .children(said)
        .children(restore)
        .child(close)
}

/// All pages, or what the search found.
fn list(app: &App, page: Page, narrow: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let searching = !app.page_search.text.trim().is_empty();
    // In a narrow window it covers the page while something is looked for.
    let small = narrow && !(app.page_searching || searching);
    let faint = t.sidebar_muted.alpha(t.sidebar_muted.a * 0.8);
    let entry = |glyph: &'static Icon, name: &str, on: bool| {
        let ink = if on { t.sidebar_foreground } else { faint };
        let words =
            (!small).then(|| text(name.to_owned()).font(font::UI_MEDIUM).color(ink).truncate().shrink());
        let it = row()
            .w_full()
            .h(32.0)
            .px(if small { 0.0 } else { 10.0 })
            .gap(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover(look.theme.t.nav_selected)
            .role("button")
            .label(name.to_owned())
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .child(sign(glyph, ink))
            .children(words);
        let it = if small { it.justify_center().help(name.to_owned()) } else { it };
        if on { it.fill(look.theme.t.nav_selected).a11y_selected(true) } else { it }
    };
    let groups = Group::ALL.into_iter().enumerate().map(|(at, group)| {
        let heading = group.name(texts).filter(|_| !small).map(|it| {
            let words = text(it).font(font::SMALL_MEDIUM).color(faint);
            row().key("heading").w_full().h(16.0).px(8.0).center_y().child(words)
        });
        let line =
            (small && at > 0).then(|| el().key("line").w_full().h(1.0).fill(t.sidebar_border).a11y_hidden());
        let line = line.map(|it| row().w_full().pb(12.0).child(it));
        let pages = Page::ALL.into_iter().filter(|it| it.group() == group).map(|it| {
            let shown = entry(it.sign(), it.name(texts), it == page);
            // The keyboard starts there, unless it is in the search, whose hits just made room for the pages.
            let shown = if it == page && !app.page_searching { shown.autofocus() } else { shown };
            shown.key(format!("{it:?}")).on_press(move |app: &mut App| app.show_page(it))
        });
        col()
            .key(format!("group-{group:?}"))
            .w_full()
            .gap(4.0)
            .children(line)
            .children(heading)
            .children(pages)
    });
    let body = if searching {
        hits(app, look)
    } else {
        // One stop for Tab, at the page that is shown. The arrows go on from there.
        col()
            .key("pages")
            .w_full()
            .gap(16.0)
            .role("list")
            .label(texts.settings)
            .focus_group()
            .focus_group_active(format!("{page:?}"))
            .children(groups)
    };
    let top = if small {
        entry(&icons::SEARCH, texts.search_settings, false)
            .key("search")
            .on_press(|app: &mut App, tx: &mut Tx| app.search_settings(tx))
    } else {
        field(app, searching, look)
    };
    let list = col()
        .key("list")
        .h_full()
        .fill(look.theme.t.nav)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.sidebar_border)
        .child(
            col()
                .key("scrolled")
                .w_full()
                .h_full()
                .min_h(0.0)
                .padding(8.0)
                .gap(if small { 16.0 } else { 8.0 })
                .scroll(ScrollSpec::default())
                .child(top)
                .child(body),
        );
    match (narrow, small) {
        (true, false) => list.w(NAVIGATION + RAIL).absolute(0.0, 0.0),
        (_, true) => list.w(RAIL),
        _ => list.w(NAVIGATION),
    }
}

fn field(app: &App, searching: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = t.sidebar_muted;
    let field = TextInput::new(&app.page_search)
        .plain()
        .label(texts.search_settings)
        .placeholder(texts.search)
        .width(None)
        .text_style(font::UI_MEDIUM)
        .on_edit(|app: &mut App| {
            app.page_hit = 0;
            &mut app.page_search
        })
        .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| {
            app.settings_search_key(key, texts, tx)
        })
        .build(&kit)
        .key(SEARCH);
    let end = if searching {
        Button::sign(&icons::X, texts.clear_search)
            .kind(Kind::GhostMuted)
            .size(Size::Micro)
            .build(look, |app: &mut App, tx: &mut Tx| {
                app.stop_searching_settings();
                app.search_settings(tx);
            })
            .key("clear")
    } else {
        keycaps(look, &["/".to_owned()]).a11y_hidden()
    };
    row()
        .key("search")
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(look.theme.t.nav_selected)
        .child(sign(&icons::SEARCH, t.sidebar_muted.alpha(t.sidebar_muted.a * 0.8)))
        .child(row().key("text").grow(1.0).min_w(0.0).ml(-10.0).child(field))
        .child(end)
}

/// What the search found, each with the page it is on.
fn hits(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let found = found(app, texts);
    if found.is_empty() {
        let words = text(texts.no_settings).key("nothing").font(font::SMALL).color(t.sidebar_muted).wrap();
        return row().key("hits").w_full().px(8.0).py(24.0).justify_center().child(words);
    }
    let shown = app.page_hit.min(found.len() - 1);
    let faint = t.sidebar_muted.alpha(t.sidebar_muted.a * 0.8);
    let hits = found.into_iter().enumerate().map(|(at, it)| {
        let Place { page, name, line } = it;
        let words = col()
            .grow(1.0)
            .min_w(0.0)
            .child(text(name.clone()).font(font::UI_MEDIUM).color(t.sidebar_foreground).truncate())
            .child(text(page.name(texts)).font(font::TINY).color(faint).truncate());
        let it = row()
            .key(format!("hit-{at}"))
            .w_full()
            .min_h(40.0)
            .px(8.0)
            .py(4.0)
            .gap(8.0)
            .radius(size::CONTROL_RADIUS)
            .hover(look.theme.t.nav_selected)
            .role("option")
            .label(name)
            .child(row().h(20.0).center_y().child(sign(page.sign(), faint)))
            .child(words)
            .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_setting(page, line.clone(), tx));
        if at == shown { it.fill(look.theme.t.nav_selected).a11y_selected(true) } else { it }
    });
    col().key("hits").w_full().gap(4.0).role("listbox").label(texts.search_settings).children(hits)
}
