//! The settings beside the threads, in the place of the chat, and the usage there. The list of the pages stands beside
//! the page where there is room for both, and makes way for it elsewhere.

use crucible_kit::{Button, Kind, Look, Size, keycaps};
use crucible_theme::{font, icons, size};
use rune::{El, KeyEvent, ScrollSpec, Transition, Tx, col, icon, row, spacer, text};
use rune_kit::TextInput;

use super::lines::sign;
use super::pages::Group;
use super::search::{SEARCH, found, jump};
use super::{Page, restore, summary};
use crate::app::App;
use crate::{header, sidebar, usage};

/// From this width on the list stands beside the page, and from this one if the threads stand there as well.
const SPLIT: f32 = 1024.0;
const SPLIT_BESIDE_THREADS: f32 = 1280.0;
/// With less than this the threads make way.
const LEAST: f32 = 560.0;
const LIST: f32 = 240.0;
/// How wide the rows get: alone, and beside the list.
const ALONE: f32 = 640.0;
const BESIDE: f32 = 992.0;
/// Between the rows and the edges.
const SIDE: f32 = 16.0;
/// The row below the bar: the search, or what can be done with all of the page.
const SLOT: f32 = 36.0;
const GAP: f32 = 8.0;

/// Whether the settings need the room of the threads too.
pub fn takes_all(app: &App) -> bool {
    app.page.is_some() && app.wide.get() - sidebar::rail_width(app) - sidebar::wide(app) < LEAST
}

/// `wide` and `high` is the room of the chat, `lights` and `buttons` what the window's own buttons take at the left and
/// at the right. With `calm` nothing moves.
pub fn pane(
    app: &App,
    look: &Look,
    (wide, high): (f32, f32),
    (lights, buttons): (f32, f32),
    calm: bool,
    layer: &mut Vec<El>,
) -> Option<El> {
    let page = app.page?;
    let alone = page == Page::Usage;
    let split = !alone && wide >= if sidebar::shown(app) { SPLIT_BESIDE_THREADS } else { SPLIT };
    app.split.set(split);
    let listed = !alone && !split && app.page_list;
    // What opens from a row lies above the pane it is in.
    let mut above_all = Vec::new();
    let body = if listed {
        list(app, page, look, None)
    } else {
        let list = split.then(|| list(app, page, look, Some(LIST)));
        let room = if split { wide - LIST } else { wide };
        let shown = shown(app, page, look, (room, high, split), calm, &mut above_all);
        row().key("body").w_full().grow(1.0).min_h(0.0).children(list).child(shown)
    };
    let label = if alone { look.texts.usage } else { look.texts.settings };
    let bar = bar(app, page, look, (wide, split, listed), (lights, buttons), &mut above_all);
    let whole = look
        .theme
        .sheet
        .under(col().key("settings"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .role("dialog")
        .label(label)
        .transition(Transition::opacity())
        .child(bar)
        .child(body)
        .chain_on_key(App::settings_key)
        // The threads beside it stay in use.
        .modal(false, App::step_back)
        .modal_scope("card");
    layer.append(&mut above_all);
    restore::question(app, look, layer);
    Some(whole)
}

impl App {
    /// One step back: from what is open above the page to it, from a page to the list, and from there to the chat.
    pub fn step_back(&mut self) {
        let listed = self.split.get() || self.page_list;
        if self.agents.coloring.take().is_some() || self.popped.take().is_some() {
            return;
        }
        if listed && !self.page_search.text.is_empty() {
            self.stop_searching_settings();
        } else if listed || self.page == Some(Page::Usage) {
            self.close_settings();
        } else {
            self.go_back_in_settings();
        }
    }

    /// Back to the list, where it does not stand beside what is shown.
    fn go_back_in_settings(&mut self) {
        if self.shows_account() {
            self.agents.step = false;
            return;
        }
        self.binding = Default::default();
        self.picks.clear();
        self.jumped = None;
        self.page_list = true;
    }

    /// Whether a provider has the page for itself.
    fn shows_account(&self) -> bool {
        self.page == Some(Page::Agents) && self.agents.step && crate::agents::chosen(self).is_some()
    }
}

/// Says where one is and leads back.
fn bar(
    app: &App,
    page: Page,
    look: &Look,
    (wide, split, listed): (f32, bool, bool),
    (lights, buttons): (f32, f32),
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let start = if sidebar::shown(app) { SIDE } else { sidebar::signs(app, lights) };
    let end = header::inset(buttons);
    let close = Button::sign(&icons::X, texts.close)
        .kind(Kind::GhostMuted)
        .build(look, App::close_settings)
        .key("close");
    let word =
        |it: &str| text(it.to_owned()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate();
    let said = if page == Page::Usage {
        vec![usage::header(app, look, wide - start - end - size::STEP, layer)]
    } else if split || listed {
        vec![word(texts.settings).shrink().role("heading"), spacer()]
    } else {
        let from = if app.shows_account() { texts.providers } else { texts.settings };
        let back = row()
            .key("back")
            .h(size::STEP)
            .min_w(0.0)
            .shrink()
            .ml(-6.0)
            .pl(6.0)
            .pr(10.0)
            .gap(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover(t.foreground.alpha(0.05))
            .role("button")
            .label(texts.back_to.replacen("{}", from, 1))
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .child(icon(&icons::CHEVRON_LEFT, size::ICON).color(t.muted_foreground).a11y_hidden())
            .child(word(page.name(texts)).shrink())
            .on_press(App::go_back_in_settings);
        vec![back, spacer()]
    };
    row()
        .key("bar")
        .w_full()
        .h(look.bar)
        .pl(start)
        .pr(end)
        .gap(4.0)
        .center_y()
        .window_drag()
        .children(said)
        .child(close)
}

/// A page with what can be done with all of it.
fn shown(
    app: &App,
    page: Page,
    look: &Look,
    (room, high, split): (f32, f32, bool),
    calm: bool,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let widest = match page {
        Page::Usage => usage::WIDE,
        _ if split => BESIDE,
        _ => ALONE,
    };
    let rows = (room - 2.0 * SIDE).min(widest);
    let mut content = col().key("content").w(rows).children(page.rows(app, look, (rows, high), layer));
    jump::light_up(app, look, &mut content, calm);
    let restore = (page == Page::General).then(|| {
        Button::new(texts.restore_settings)
            .kind(Kind::Ghost)
            .size(Size::Xs)
            .glyph(&icons::ROTATE_CCW)
            .enabled(app.has_changed_settings())
            .build(look, |app: &mut App| app.restoring_settings = true)
            .key("restore")
    });
    // Beside the list nothing else says which page this is.
    let name = split.then(|| {
        text(page.name(texts))
            .key("title")
            .font(font::UI_MEDIUM)
            .color(t.foreground)
            .role("heading")
            .truncate()
    });
    let slot = (name.is_some() || restore.is_some()).then(|| {
        let slot = row().key("slot").w(rows).h(SLOT).px(SIDE).gap(GAP).center_y();
        let slot = slot.children(name.map(|it| it.shrink())).child(spacer()).children(restore);
        row().key("slot-place").w_full().pt(GAP).justify_center().child(slot)
    });
    let scrolled = col()
        .key("page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(row().key("place").w_full().pt(GAP).pb(3.0 * GAP).justify_center().child(content));
    col()
        .key("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .children(slot)
        // Every page begins at its top.
        .child(col().key(format!("{page:?}")).w_full().grow(1.0).min_h(0.0).child(scrolled))
}

/// All pages, or what the search found: `beside` the page and this wide, or alone with what is set on each.
fn list(app: &App, page: Page, look: &Look, beside: Option<f32>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let searching = !app.page_search.text.trim().is_empty();
    let entry = |it: Page| {
        let on = beside.is_some() && it == page;
        let ink = if on { t.foreground } else { t.foreground.alpha(0.88) };
        let name = text(it.name(texts)).key("name").font(font::LINE).color(ink).truncate();
        // Beside its page nobody has to be told what is set there.
        let ends = beside.is_none().then(|| {
            let says = text(summary::of(app, it, texts)).key("says").font(font::SMALL);
            let says = says.color(t.muted_foreground).truncate().shrink().pl(16.0);
            let sign = icon(&icons::CHEVRON_RIGHT, 14.0).color(t.muted_foreground).a11y_hidden();
            [says, sign]
        });
        let line = row()
            .key(format!("{it:?}"))
            .w_full()
            .h(32.0)
            .px(10.0)
            .gap(10.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover(t.foreground.alpha(0.05))
            .role("button")
            .label(it.name(texts))
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .child(sign(it.sign(), if on { t.foreground } else { t.muted_foreground }))
            .child(name.grow(1.0).min_w(0.0))
            .children(ends.into_iter().flatten())
            .on_press(move |app: &mut App| app.show_page(it));
        // The keyboard starts there, unless it is in the search, whose hits just made room for the pages, or went on
        // to what was found.
        let starts = it == page && !app.page_searching && app.jumped.is_none();
        let line = if starts { line.autofocus() } else { line };
        if on { line.fill(t.foreground.alpha(0.08)).a11y_selected(true) } else { line }
    };
    let groups = Group::ALL.into_iter().map(|group| {
        let pages = Page::ALL.into_iter().filter(|it| it.group() == group).map(entry);
        col().key(format!("group-{group:?}")).w_full().children(pages)
    });
    let body = if searching {
        hits(app, look)
    } else {
        // One stop for Tab, at the page that is shown. The arrows go on from there.
        col()
            .key("pages")
            .w_full()
            .gap(10.0)
            .role("list")
            .label(texts.settings)
            .focus_group()
            .focus_group_active(format!("{page:?}"))
            .children(groups)
    };
    let inside = |it: El| {
        let place = row().w_full().px(SIDE).justify_center();
        place.child(col().w_full().max_w(ALONE).child(it))
    };
    let scrolled = col()
        .key("scrolled")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(inside(body).key("place").pt(GAP).pb(3.0 * GAP));
    let list = col().key("list").min_h(0.0);
    let list = match beside {
        Some(wide) => {
            list.w(wide).h_full().border_sides([0.0, 1.0, 0.0, 0.0], t.border.alpha(t.border.a * 0.6))
        }
        None => list.w_full().grow(1.0),
    };
    list.child(inside(field(app, searching, look)).key("search-place").pt(GAP)).child(scrolled)
}

fn field(app: &App, searching: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let mut kit = look.theme.kit.clone();
    kit.c.text_faint = t.muted_foreground;
    let field = TextInput::new(&app.page_search)
        .plain()
        .label(texts.search_settings)
        .placeholder(texts.search)
        .width(None)
        .text_style(font::LINE)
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
        .h(SLOT)
        .pl(10.0)
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .radius(size::CARD_RADIUS)
        .fill(t.foreground.alpha(0.05))
        .hover(t.foreground.alpha(0.08))
        .child(sign(&icons::SEARCH, t.muted_foreground))
        .child(row().key("text").grow(1.0).min_w(0.0).ml(-10.0).child(field))
        .child(end)
}

/// What the search found, each with the page it is on.
fn hits(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let found = found(app, texts);
    if found.is_empty() {
        let words = text(texts.no_settings).key("nothing").font(font::SMALL).color(t.muted_foreground).wrap();
        return row().key("hits").w_full().px(10.0).py(24.0).justify_center().child(words);
    }
    let shown = app.page_hit.min(found.len() - 1);
    let hits = found.into_iter().enumerate().map(|(at, it)| {
        let (page, name, place) = (it.page, it.name.clone(), it);
        let words = col()
            .grow(1.0)
            .min_w(0.0)
            .child(text(name.clone()).font(font::LINE_MEDIUM).color(t.foreground).truncate())
            .child(text(page.name(texts)).font(font::TINY).color(t.muted_foreground).truncate());
        let it = row()
            .key(format!("hit-{at}"))
            .w_full()
            .min_h(40.0)
            .px(10.0)
            .py(4.0)
            .gap(10.0)
            .radius(size::CONTROL_RADIUS)
            .hover(t.foreground.alpha(0.05))
            .role("option")
            .label(name)
            .child(row().h(18.0).center_y().child(sign(page.sign(), t.muted_foreground)))
            .child(words)
            .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_setting(place.clone(), tx));
        if at == shown { it.fill(t.foreground.alpha(0.08)).a11y_selected(true) } else { it }
    });
    col().key("hits").w_full().role("listbox").label(texts.search_settings).children(hits)
}
