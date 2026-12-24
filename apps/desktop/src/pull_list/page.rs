//! The page around the list: the search, the filters, and what stands there while there is nothing to list.

use crucible_kit::{Button, EMPTY, Kind, Look, Segments, Size, centered, spinner};
use crucible_proto::LinkKey;
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, El, Key, KeyEvent, LineCap, LoopSpec, Path, ScrollSpec, Shape, TextEdit, Tx, canvas_with,
    col, el, icon, row, spacer, text,
};
use rune_kit::TextInput;

use super::order::{Entry, Group, Kind as Why, Part, place};
use super::{MOST, STEP, Shown, filters, row as rows};
use crate::app::App;
use crate::reason;
use crate::views;
use crate::way::Board;

/// Between the page and the edges of its place, also where there is little room.
const SIDE: f32 = 30.0;
const CLOSE: f32 = 16.0;
/// How wide the page gets.
pub const WIDEST: f32 = 1164.0;
/// Below this width the search has a line of its own, and how wide it gets with the buttons beside it.
const NARROW: f32 = 672.0;
const SEARCHES: f32 = 384.0;
/// The field of the search on the page, and the one in the bar above it.
pub const SEARCH: &str = "pulls-search";
const ABOVE: &str = "pulls-search-above";
/// How high the search is.
const HIGH: f32 = 28.0;
/// How far the list is scrolled when the bar above it takes over.
const TURN: f32 = 58.0;

impl App {
    /// Leads the keyboard to the search.
    pub fn search_pulls(&mut self, tx: &mut Tx) {
        self.pull_list.searching = self.pull_list.scrolled;
        tx.focus_when_shown(if self.pull_list.scrolled { ABOVE } else { SEARCH }, false);
    }

    fn scrolled_pulls(&mut self, scrolled: bool, tx: &mut Tx) {
        if self.pull_list.scrolled == scrolled {
            return;
        }
        // Typing narrows the list, which then may not scroll any more. The keyboard stays in the search.
        if !scrolled && tx.focus_within(ABOVE) {
            tx.focus_when_shown(SEARCH, false);
        }
        self.pull_list.scrolled = scrolled;
        self.pull_list.searching = false;
        if self.searches_above() && tx.focus_within(SEARCH) {
            tx.focus_when_shown(ABOVE, false);
        }
    }

    /// Whether the field for the search stands in the row above. It is only ever in one place: of two for the same
    /// text, the one without the keyboard takes it from the other.
    fn searches_above(&self) -> bool {
        self.pull_list.scrolled && (self.pull_list.searching || !self.pull_list.search.text.is_empty())
    }
}

/// The space beside the list on a page this wide.
pub fn side(room: f32) -> f32 {
    if room < 512.0 { CLOSE } else { SIDE }
}

/// `room` is how wide the page is.
pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Option<El> {
    if app.board != Some(Board::Pulls) {
        return None;
    }
    let shown = app.shown_pulls();
    let bar = tools(app, look, room, &shown, layer);
    let words = app.pull_list.wanted.asked().words;
    let nothing = shown.groups.is_empty();
    let failed = shown.failed.map(|it| reason::said(it, look.texts));
    let texts = look.texts;
    let no_projects = app.state.projects.is_empty();
    let list = if no_projects {
        empty(look, texts.no_projects_here, texts.no_projects_for_pulls, vec![add_project(look)])
    } else if nothing && shown.asking && !words.is_empty() {
        ghosts(look, 5, &texts.searching_hosts.replacen("{}", &short(&words), 1))
    } else if nothing && shown.asking {
        ghosts(look, 7, texts.loading_pulls)
    } else if let Some(failed) = failed.as_deref().filter(|_| nothing) {
        unavailable(app, failed, look)
    } else if nothing {
        none(app, look, &words, shown.more)
    } else {
        let wide = room.min(WIDEST) - 2.0 * side(room);
        let several = are_several(shown.groups.iter().flat_map(|it| &it.entries));
        let alone = shown.groups.len() == 1;
        let groups = shown.groups.iter().map(|it| group(app, it, alone, (&words, several, wide), look));
        col().key("groups").w_full().gap(8.0).children(groups)
    };
    let old = failed
        .filter(|_| !nothing)
        .map(|it| stale(texts.stale_pulls.replacen("{}", &it, 1), retry(app, look, Size::Xs), look));
    let body = col()
        .key("middle")
        .w_full()
        .max_w(WIDEST)
        .px(side(room))
        .pt(16.0)
        .pb(48.0)
        .gap(20.0)
        .child(bar)
        .child(list)
        .children(old)
        .children((shown.more && !nothing).then(|| more(app, &shown, look)));
    let page = col()
        .key("pulls-page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .on_scroll_offset_state(|app: &mut App, at, tx| app.scrolled_pulls(at.offset[1] > TURN, tx));
    views::dialog::<super::Wanted>(app, look, layer);
    Some(page.child(row().key("center").w_full().justify_center().child(body)))
}

/// The field for the search of a list.
pub struct Search<'a> {
    pub words: &'a TextEdit,
    pub key: &'static str,
    pub label: &'a str,
    pub example: &'a str,
    /// Somebody else is looking.
    pub busy: bool,
    pub edit: fn(&mut App) -> &mut TextEdit,
    pub typed: fn(&mut App),
    /// Does not wait until the user stops typing.
    pub ask: fn(&mut App),
}

impl Search<'_> {
    pub fn build(self, look: &Look) -> El {
        let t = &look.theme.t;
        let (edit, typed, ask) = (self.edit, self.typed, self.ask);
        let field = TextInput::new(self.words)
            .plain()
            .label(self.label)
            .placeholder(self.example)
            .text_style(font::SMALL)
            .width(None)
            .on_edit(edit)
            .on_change(move |app: &mut App, _| typed(app))
            .on_key_preview(move |app: &mut App, key: &KeyEvent, _: &mut Tx| match key.key {
                Key::Escape if !edit(app).text.is_empty() => {
                    *edit(app) = TextEdit::new("");
                    typed(app);
                    true
                }
                Key::Enter => {
                    ask(app);
                    true
                }
                _ => false,
            })
            .build(&look.theme.kit)
            .key(self.key);
        let sign = if self.busy {
            spinner(look, size::ICON, t.muted_foreground)
        } else {
            icon(&icons::SEARCH, size::ICON).color(t.muted_foreground).a11y_hidden()
        };
        let veil = |share: f32| t.foreground.alpha(t.foreground.a * share);
        row()
            .key("search")
            .h(HIGH)
            .pl(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .fill(veil(0.035))
            .hover(veil(0.06))
            .focus_within_ring(1.0, 0.0, t.input)
            .child(sign)
            .child(row().key("text").ml(-5.0).grow(1.0).min_w(0.0).child(field))
    }
}

/// The row above a list: whose they are, the search, and the signs beside it. `room` is how wide the list is.
pub fn bar(tabs: El, search: El, signs: Vec<El>, room: f32) -> El {
    let ends = row()
        .key("ends")
        .gap(8.0)
        .center_y()
        .child(search.w(0.0).grow(1.0))
        .child(row().key("signs").gap(2.0).center_y().children(signs));
    let tools = row().key("tools").w_full().center_y().flex_wrap().gap(8.0);
    if room < NARROW {
        tools.child(row().w_full().child(tabs)).child(ends.w_full())
    } else {
        tools.child(tabs).child(spacer()).child(ends.w(SEARCHES))
    }
}

fn field(app: &App, key: &'static str, busy: bool, look: &Look) -> El {
    let search = Search {
        words: &app.pull_list.search,
        key,
        label: look.texts.search_pulls,
        example: look.texts.search_pulls_or,
        busy,
        edit: |app| &mut app.pull_list.search,
        typed: App::typed_pulls,
        ask: App::look_at_pulls,
    };
    search.build(look)
}

fn tools(app: &App, look: &Look, room: f32, shown: &Shown, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let busy = shown.asking && !app.pull_list.wanted.words.is_empty();
    let search =
        if app.searches_above() { el().key("search").h(HIGH) } else { field(app, SEARCH, busy, look) };
    let names = [texts.filter_all, texts.pulls_reviewing, texts.pulls_authored];
    let at = Part::ALL.iter().position(|it| *it == app.pull_list.wanted.part);
    let tabs = Segments::new("pulls-part", texts.filter_part, &names, at).quiet();
    let tabs = tabs.build(look, |app: &mut App, at, _: &mut Tx| {
        app.want_pulls(|page| page.part = Part::ALL[at]);
    });
    let again = (!app.pull_list.scrolled).then(|| again(app, look));
    let signs = [
        filters::sort(app, look, layer),
        filters::menu(app, look, layer),
        views::menu::<super::Wanted>(app, look, layer),
    ];
    bar(tabs, search, signs.into_iter().chain(again).collect(), room.min(WIDEST) - 2.0 * side(room))
}

fn again(app: &App, look: &Look) -> El {
    let busy = app.pull_list.refreshing;
    let sign = Button::sign(&icons::REFRESH, look.texts.refresh_pulls).kind(Kind::GhostMuted).size(Size::Sm);
    let sign = sign.enabled(!busy);
    let sign = sign.build(look, App::refresh_pulls).key("again");
    if busy { sign.looping(LoopSpec::rotation(1.0)) } else { sign }
}

/// Whether the page is scrolled, so that the row above it holds what went out of sight.
fn is_above(app: &App) -> bool {
    app.board == Some(Board::Pulls) && app.pull_list.scrolled
}

/// What stands beside the title then.
pub fn above(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    is_above(app).then(|| row().key("filters").gap(6.0).center_y().children(filters::above(app, look, layer)))
}

/// What stands at the end of the row then.
pub fn at_end(app: &App, look: &Look) -> Option<El> {
    if !is_above(app) {
        return None;
    }
    let search = if app.searches_above() {
        field(app, ABOVE, false, look).w(224.0)
    } else {
        let sign =
            Button::sign(&icons::SEARCH, look.texts.search_pulls).kind(Kind::GhostMuted).size(Size::Sm);
        sign.build(look, App::search_pulls).key("search-pulls")
    };
    let again = again(app, look);
    Some(row().key("tools-above").gap(6.0).center_y().child(search).child(again))
}

impl App {
    /// Whether the lines below a heading are out of sight.
    fn folds_pulls(&self, kind: Why) -> bool {
        self.pull_list.folded.contains(&kind)
    }

    pub fn fold_pulls(&mut self, kind: Why) {
        let folded = &mut self.pull_list.folded;
        if !folded.remove(&kind) {
            folded.insert(kind);
        }
    }
}

/// Whether they are of more than one repository.
pub fn are_several<'a>(entries: impl IntoIterator<Item = &'a Entry<'a>>) -> bool {
    let mut places = entries.into_iter().map(|it| place(&it.pull.url));
    let first = places.next();
    places.any(|it| Some(it) != first)
}

/// `alone` says that there is no other group, so that nothing is won by folding it.
fn group(
    app: &App,
    group: &Group,
    alone: bool,
    (words, several, room): (&str, bool, f32),
    look: &Look,
) -> El {
    let texts = look.texts;
    let kind = group.kind;
    let name = match kind {
        Why::Needs => Some(texts.needs_you),
        Why::Authored => Some(texts.pulls_authored),
        Why::Asked => Some(texts.review_requested),
        Why::Others if !alone => Some(texts.other_pulls),
        Why::Others | Why::Only => None,
    };
    let open = alone || !app.folds_pulls(kind);
    let heading = name.map(|name| heading(name, group.entries.len(), (!alone).then_some(open), kind, look));
    let lines = open.then(|| lines(&group.entries, words, (kind, several, room), look));
    col().key(format!("{kind:?}")).w_full().children(heading).children(lines)
}

/// The lines of these pull requests, of which only those in sight are drawn.
pub fn lines(entries: &[Entry], words: &str, (under, several, room): (Why, bool, f32), look: &Look) -> El {
    let key = |it: &Entry| LinkKey { project: it.project, issue: false, number: it.pull.number };
    let words = words.to_owned();
    rows::lines(entries.iter().map(key).collect(), look, move |app: &App, key, look: &Look| {
        let pull = app.pull_list.pull(key.project, key.number)?;
        let shows = rows::Shows { words: &words, under, several, room };
        Some(rows::line(app, &Entry { project: key.project, pull }, shows, look))
    })
}

/// The name of a group with how many there are, which folds it if `open` says whether it is.
fn heading(name: &str, count: usize, open: Option<bool>, kind: Why, look: &Look) -> El {
    let t = &look.theme.t;
    let faint = t.muted_foreground.alpha(t.muted_foreground.a * 0.6);
    let title = text(name.to_owned()).key("name").font(font::SMALL_MEDIUM).color(t.muted_foreground);
    let count = text(count.to_string()).key("count").font(font::even(font::SMALL)).color(faint);
    let line = row().key("heading").h(32.0).px(12.0).gap(8.0).center_y().radius(6.0);
    let line = line.child(title.group_color(t.foreground)).child(count);
    let Some(open) = open else { return line.role("heading") };
    let arrow = canvas_with(move |_, _| {
        let corners =
            if open { [[1.0, 2.5], [8.0, 2.5], [4.5, 7.0]] } else { [[2.5, 1.0], [7.0, 4.5], [2.5, 8.0]] };
        let path = Path::new().move_to(corners[0]).line_to(corners[1]).line_to(corners[2]).close();
        Shape::new().fill_path(&path, faint)
    });
    let arrow = arrow.key("arrow").size(9.0, 9.0).a11y_hidden();
    line.hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(name.to_owned())
        .expanded(open)
        .focusable(true)
        .focus_ring(1.0, -1.0, look.focus)
        .child(arrow)
        .on_press(move |app: &mut App| app.fold_pulls(kind))
}

/// What is looked for, cut where it is long.
fn short(words: &str) -> String {
    if words.chars().count() <= 48 {
        return words.to_owned();
    }
    format!("{}…", words.chars().take(48).collect::<String>().trim_end())
}

pub fn ghosts(look: &Look, lines: usize, said: &str) -> El {
    const TITLES: [f32; 7] = [0.6, 0.4, 0.5, 2.0 / 3.0, 0.4, 0.6, 0.5];
    let muted = look.theme.t.muted_foreground;
    let bar = |high: f32| el().h(high).radius(size::SMALL_RADIUS).fill(muted.alpha(muted.a * 0.15));
    let line = |at: usize| {
        // What is left of the line stays empty.
        let title = row().w(0.0).grow(1.0).child(bar(12.0).w(0.0).grow(TITLES[at % 7]));
        let title = title.child(el().w(0.0).grow(1.0 - TITLES[at % 7]));
        row()
            .key(format!("ghost-{at}"))
            .w_full()
            .h(36.0)
            .px(12.0)
            .gap(12.0)
            .center_y()
            .child(bar(16.0).w(16.0).radius(8.0))
            .child(title)
            .child(bar(12.0).w(48.0))
    };
    let said = text(said.to_owned()).key("said").font(font::SMALL).color(muted);
    let pulse = LoopSpec::opacity(2.0, 0.0, 0.5, 1.0);
    let lines = col().key("lines").w_full().looping(pulse).children((0..lines).map(line));
    col()
        .key("ghosts")
        .w_full()
        .gap(2.0)
        .live_region(rune::LiveRegion::Polite)
        .child(row().px(12.0).pb(4.0).child(said))
        .child(lines.a11y_hidden())
}

/// A branch that does not get back to where it came from.
fn branches(look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    let ink = |share: f32| muted.alpha(muted.a * share);
    let (line, soft, dots, dot) = (ink(0.6), ink(0.3), ink(0.5), ink(0.45));
    canvas_with(move |[wide, _], _| {
        let scale = wide / 120.0;
        let at = |x: f32, y: f32| [x * scale, (y + 1.5) * scale];
        let stroke = |shape: Shape, path: &Path, color: Color| {
            shape.stroke_path(path, 2.0 * scale, LineCap::Round, color)
        };
        let ring = |x: f32, y: f32, radius: f32| {
            Path::arc(at(x, y), radius * scale, 0.0, std::f32::consts::TAU).close()
        };
        let mut shape =
            stroke(Shape::new(), &Path::new().move_to(at(10.0, 58.0)).line_to(at(110.0, 58.0)), soft);
        for x in [10.0, 110.0] {
            let ring = ring(x, 58.0, 5.0);
            shape = stroke(shape.fill_path(&ring, line.alpha(line.a * 0.25)), &ring, line);
        }
        let leaves = Path::new()
            .move_to(at(30.0, 58.0))
            .cubic_to(at(30.0, 40.0), at(38.0, 32.0), at(54.0, 32.0))
            .line_to(at(58.0, 32.0));
        shape = stroke(shape, &leaves, line);
        let back = Path::new()
            .move_to(at(90.0, 58.0))
            .cubic_to(at(90.0, 40.0), at(82.0, 32.0), at(66.0, 32.0))
            .line_to(at(62.0, 32.0));
        let mut from = 0.0;
        while from < back.length() {
            let ends = [from, (from + 2.0 * scale).min(back.length())].map(|it| back.sample_at(it));
            if let [Some(from), Some(to)] = ends {
                let dash = Path::new().move_to(from.point).line_to(to.point);
                shape = stroke(shape, &dash, dots);
            }
            from += 9.0 * scale;
        }
        stroke(shape, &ring(60.0, 32.0, 4.0), dot)
    })
    .key("branches")
    .size(128.0, 80.0)
    .a11y_hidden()
}

fn empty(look: &Look, title: &str, words: &str, buttons: Vec<El>) -> El {
    let t = &look.theme.t;
    let title = centered(title, font::TITLE, t.foreground, EMPTY).key("title");
    let said = centered(words, font::UI, t.muted_foreground, EMPTY).key("said");
    col()
        .key("empty")
        .w_full()
        .center()
        .gap(24.0)
        .padding(48.0)
        .child(branches(look))
        .child(col().key("words").max_w(EMPTY).center().gap(4.0).child(title).child(said))
        .child(row().key("buttons").gap(8.0).justify_center().flex_wrap().children(buttons))
}

fn add_project(look: &Look) -> El {
    let add = Button::new(look.texts.add_project).glyph(&icons::PLUS).sign_size(14.0).kind(Kind::Main);
    add.size(Size::Sm).build(look, |app: &mut App, tx: &mut Tx| app.add_project_from(tx)).key("add")
}

fn check_again(app: &App, look: &Look) -> El {
    let (texts, busy) = (look.texts, app.pull_list.refreshing);
    let words = if busy { texts.checking } else { texts.check_again };
    let button = Button::new(words).kind(Kind::Outline).size(Size::Sm).enabled(!busy);
    let button = if busy {
        button.before(spinner(look, 14.0, look.theme.t.foreground))
    } else {
        button.glyph(&icons::REFRESH).sign_size(14.0)
    };
    button.build(look, App::refresh_pulls).key("check")
}

fn none(app: &App, look: &Look, words: &str, more: bool) -> El {
    let texts = look.texts;
    if !words.is_empty() {
        let clear = Button::new(texts.clear_search).glyph(&icons::SEARCH).sign_size(14.0).kind(Kind::Outline);
        let clear = clear.size(Size::Sm).build(look, |app: &mut App| {
            app.want_pulls(|page| page.words = String::new());
        });
        let title = texts.nothing_matches.replacen("{}", &short(words), 1);
        let buttons = vec![clear.key("clear"), check_again(app, look)];
        return empty(look, &title, texts.nothing_matches_why, buttons);
    }
    let filtered = app.pull_list.wanted.is_narrowed() || !app.pull_list.wanted.words.trim().is_empty();
    let (title, said) = if filtered {
        (texts.nothing_filtered, texts.nothing_filtered_why)
    } else {
        (texts.no_pulls, texts.no_pulls_why)
    };
    let more = (more && STEP * (app.pull_list.more + 1) < MOST).then(|| load_more(true, look));
    empty(look, title, said, more.into_iter().chain([check_again(app, look)]).collect())
}

fn load_more(enabled: bool, look: &Look) -> El {
    let load = Button::new(look.texts.load_more_pulls).kind(Kind::Outline).size(Size::Sm).enabled(enabled);
    load.build(look, App::more_pulls).key("load")
}

/// What stands below a list that goes on.
fn more(app: &App, shown: &Shown, look: &Look) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let said = |words: &str| text(words.to_owned()).key("said").font(font::SMALL).color(muted);
    let line = row().key("more").w_full().py(12.0).gap(8.0).center();
    if shown.asking && app.pull_list.more > 0 {
        line.child(spinner(look, 14.0, muted)).child(said(texts.loading_more))
    } else if STEP * (app.pull_list.more + 1) < MOST {
        line.child(load_more(!shown.asking, look))
    } else {
        line.child(said(texts.narrow_search))
    }
}

fn retry(app: &App, look: &Look, size: Size) -> El {
    let busy = app.pull_list.refreshing;
    let button = Button::new(look.texts.retry).kind(Kind::Outline).size(size).enabled(!busy);
    let button = if size == Size::Sm { button.glyph(&icons::REFRESH).sign_size(14.0) } else { button };
    button.build(look, App::refresh_pulls).key("retry")
}

/// The last answer failed, and the list is older than it could be.
pub fn stale(said: String, retry: El, look: &Look) -> El {
    let t = &look.theme.t;
    row()
        .key("stale")
        .w_full()
        .px(13.0)
        .py(9.0)
        .gap(12.0)
        .center_y()
        .radius(8.0)
        .border(1.0, t.warning.alpha(t.warning.a * 0.3))
        .fill(t.warning_surface)
        .child(text(said).key("said").font(font::SMALL).color(t.foreground).wrap().shrink())
        .child(spacer())
        .child(retry)
}

fn unavailable(app: &App, failed: &str, look: &Look) -> El {
    unavailable_with(failed, retry(app, look, Size::Sm), look)
}

pub fn unavailable_with(failed: &str, retry: El, look: &Look) -> El {
    let (title, sign) = (look.texts.pulls_unavailable, &icons::GIT_PULL_REQUEST_ARROW);
    crucible_kit::empty(look, sign, title, failed, Some(retry))
}
