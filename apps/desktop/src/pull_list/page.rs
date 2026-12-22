//! The page around the list: the search, the filters, and what stands there while there is nothing to list.

use crucible_kit::{Button, EMPTY, Kind, Look, Size, centered, separator, spinner, well};
use crucible_theme::{font, icons, size};
use rune::{
    Color, El, Key, KeyEvent, LineCap, LoopSpec, Path, ScrollSpec, Shape, TextEdit, Tx, canvas_with, col, el,
    icon, row, spacer, text,
};
use rune_kit::TextInput;

use super::order::{Group, Kind as Why};
use super::{MOST, STEP, Shown, filters, row as rows};
use crate::app::App;
use crate::reason;
use crate::views;
use crate::way::Board;

/// Between the page and the edges of its place, and how wide it gets.
pub const SIDE: f32 = 30.0;
pub const WIDEST: f32 = 1164.0;
/// Below this width the search has a line of its own.
pub const NARROW: f32 = 512.0;
/// The field of the search on the page, and the one in the bar above it.
pub const SEARCH: &str = "pulls-search";
const ABOVE: &str = "pulls-search-above";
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
        let wide = room.min(WIDEST) - 2.0 * SIDE;
        let groups = shown.groups.iter().map(|it| group(app, it, &words, wide, look));
        col().key("groups").w_full().gap(12.0).children(groups)
    };
    let old = failed
        .filter(|_| !nothing)
        .map(|it| stale(texts.stale_pulls.replacen("{}", &it, 1), retry(app, look, Size::Xs), look));
    let body = col()
        .key("middle")
        .w_full()
        .max_w(WIDEST)
        .px(SIDE)
        .pt(24.0)
        .pb(48.0)
        .gap(16.0)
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
            .text_style(font::UI)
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
            spinner(look, size::ICON, t.foreground.alpha(0.8))
        } else {
            icon(&icons::SEARCH, size::ICON).color(t.foreground.alpha(0.8)).a11y_hidden()
        };
        well(look)
            .key("search")
            .h(34.0)
            .pl(10.0)
            .focus_within_ring(3.0, 0.0, t.ring.alpha(t.ring.a * 0.24))
            .child(sign)
            .child(row().key("text").ml(-5.0).grow(1.0).min_w(0.0).child(field))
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
    let busy = shown.asking && !app.pull_list.wanted.words.is_empty();
    let search =
        if app.searches_above() { el().key("search").h(34.0) } else { field(app, SEARCH, busy, look) };
    let search = if room < NARROW { search.w_full() } else { search.w(0.0).grow(1.0) };
    let again = (!app.pull_list.scrolled).then(|| again(app, Kind::Outline, Size::Usual, look));
    row()
        .key("tools")
        .w_full()
        .pb(1.0)
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(search)
        .child(filters::sort(app, look, layer))
        .child(filters::menu(app, look, layer))
        .child(views::menu::<super::Wanted>(app, look, layer))
        .child(filters::host(app, look, layer))
        .children(again)
}

fn again(app: &App, kind: Kind, size: Size, look: &Look) -> El {
    let busy = app.pull_list.refreshing;
    let sign = Button::sign(&icons::REFRESH, look.texts.refresh_pulls).kind(kind).size(size).enabled(!busy);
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
        field(app, ABOVE, false, look).h(28.0).w(224.0)
    } else {
        let sign = Button::sign(&icons::SEARCH, look.texts.search_pulls).kind(Kind::Ghost).size(Size::Sm);
        sign.build(look, App::search_pulls).key("search-pulls")
    };
    let again = again(app, Kind::Ghost, Size::Sm, look);
    Some(row().key("tools-above").gap(6.0).center_y().child(search).child(again))
}

fn group(app: &App, group: &Group, words: &str, wide: f32, look: &Look) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let heading = match group.kind {
        Why::Authored => Some((&icons::PEN_LINE, texts.pulls_authored)),
        Why::Asked => Some((&icons::EYE, texts.review_requested)),
        Why::Others => Some((&icons::USERS, texts.other_pulls)),
        Why::Only => None,
    };
    let heading = heading.map(|(glyph, name)| {
        let ink = |share: f32| muted.alpha(muted.a * share);
        let count =
            text(group.entries.len().to_string()).key("count").font(font::SMALL_MEDIUM).color(ink(0.5));
        row()
            .key("heading")
            .w_full()
            .px(12.0)
            .pb(4.0)
            .gap(8.0)
            .center_y()
            .child(icon(glyph, 14.0).color(ink(0.7)).a11y_hidden())
            .child(text(name).key("name").font(font::SMALL_MEDIUM).color(ink(0.7)).role("heading"))
            .child(count)
            .child(row().grow(1.0).child(separator(look)))
    });
    let wide = (wide, is_narrow(wide + 2.0 * SIDE));
    let lines = group.entries.iter().map(|it| rows::line(app, it, words, wide, look));
    let lines = apart(lines, look);
    col().key(format!("{:?}", group.kind)).w_full().children(heading).children(lines)
}

/// Whether the title of a line gets a line of its own in a list as wide as `room`.
pub fn is_narrow(room: f32) -> bool {
    room < 448.0
}

/// The lines of a list with a rule between two of them.
pub fn apart(lines: impl Iterator<Item = El>, look: &Look) -> Vec<El> {
    let rule = |at: usize| (at > 0).then(|| separator(look).key(format!("rule-{at}")));
    lines.enumerate().flat_map(|(at, line)| rule(at).into_iter().chain([line])).collect()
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
    const ABOUT: [f32; 7] = [0.4, 1.0 / 3.0, 0.4, 0.25, 1.0 / 3.0, 0.4, 1.0 / 3.0];
    let muted = look.theme.t.muted_foreground;
    let bar = |high: f32| el().h(high).radius(size::SMALL_RADIUS).fill(muted.alpha(muted.a * 0.15));
    let part = |high: f32, share: f32| {
        // What is left of the line stays empty.
        row().w_full().child(bar(high).w(0.0).grow(share)).child(el().w(0.0).grow(1.0 - share))
    };
    let line = |at: usize| {
        let words = col().grow(1.0).min_w(0.0).gap(6.0);
        let words = words.child(part(16.0, TITLES[at % 7])).child(part(14.0, ABOUT[at % 7]));
        row()
            .key(format!("ghost-{at}"))
            .w_full()
            .px(12.0)
            .py(10.0)
            .gap(8.0)
            .center_y()
            .child(bar(16.0).w(16.0).radius(8.0))
            .child(words)
            .child(col().items_end().gap(6.0).child(bar(12.0).w(48.0)).child(bar(12.0).w(64.0)))
    };
    let said = text(said.to_owned()).key("said").font(font::SMALL_MEDIUM).color(muted);
    let pulse = LoopSpec::opacity(2.0, 0.0, 0.5, 1.0);
    let lines = col().key("lines").w_full().gap(2.0).looping(pulse).children((0..lines).map(line));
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
    let filtered = app.pull_list.wanted.filters() > 0 || !app.pull_list.wanted.words.trim().is_empty();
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
