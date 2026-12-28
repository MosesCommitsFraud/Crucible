//! The bottom of the sidebar: what the program has to say, and the ways to what is not about a single thread.

use crucible_kit::{Look, Texts};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, col, el, icon, row, text};
use serde::{Deserialize, Serialize};

use super::notice::notice;
use super::{Tone, asks, button, dock, ends, sentence};
use crate::app::{App, Connection};
use crate::daemon;
use crate::hosts;
use crate::others::Reach;
use crate::settings::Page;
use crate::strain;
use crate::updates::sign::sign;
use crate::way::Board;

const SIDE: f32 = 32.0;

/// A link that need not be there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Pulls,
    Issues,
    Usage,
}

impl Way {
    pub const ALL: [Self; 3] = [Self::Pulls, Self::Issues, Self::Usage];

    fn key(self) -> &'static str {
        match self {
            Self::Pulls => "pulls",
            Self::Issues => "issues",
            Self::Usage => "usage",
        }
    }

    pub fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Pulls => texts.pull_requests,
            Self::Issues => texts.issues,
            Self::Usage => texts.usage,
        }
    }

    pub fn glyph(self) -> &'static Icon {
        match self {
            Self::Pulls => &icons::GIT_PULL_REQUEST_ARROW,
            Self::Issues => &icons::CIRCLE_DOT,
            Self::Usage => &icons::USAGE,
        }
    }
}

/// Which of them are there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ways {
    pulls: bool,
    issues: bool,
    usage: bool,
}

impl Default for Ways {
    fn default() -> Self {
        Self { pulls: true, issues: true, usage: true }
    }
}

impl Ways {
    pub fn has(self, way: Way) -> bool {
        match way {
            Way::Pulls => self.pulls,
            Way::Issues => self.issues,
            Way::Usage => self.usage,
        }
    }

    pub fn set(&mut self, way: Way, on: bool) {
        *match way {
            Way::Pulls => &mut self.pulls,
            Way::Issues => &mut self.issues,
            Way::Usage => &mut self.usage,
        } = on;
    }
}

/// What there is to say stands above the line with what was put away. It comes and goes below the list, whose rows stay
/// where they are. Of several only the first is there until the others are asked for.
pub fn foot(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let warned = app.storage_warning(look.texts).map(|it| {
        let sentence = asks(sentence(&icons::ALERT_TRIANGLE, &it, Tone::Warning, look), look);
        sentence.key("storage-warning").help(look.texts.storage).on_press(|app: &mut App, tx: &mut Tx| {
            app.show_scope(None);
            app.show_page(Page::Storage);
            app.folds.space = true;
            tx.scroll_into_view("space");
        })
    });
    let ends = ends::warning(app, look);
    let said = [connection(app, look), daemon::outdated(app, look), warned, ends, hosts::changing(app, look)];
    let mut said = said.into_iter().flatten();
    let first = said.next().map(|it| col().key("said").w_full().child(it));
    let others: Vec<El> = said.collect();
    let count = others.len();
    let more = (count > 0).then(|| more(count, app.list.tells_all, look));
    let others = if app.list.tells_all { others } else { Vec::new() };
    col()
        .key("foot")
        .w_full()
        .pt(4.0)
        .px(size::INSET)
        .pb(size::INSET)
        .gap(4.0)
        .children(others)
        .children(first)
        .children(done(app, look))
        .children(going(app, look, layer))
        .children(line(app, more, look, layer))
        .children(ways(app, look, layer))
}

/// What was put away at the left, what is left of the subscriptions and the signs at the right. Without the bar of the
/// projects the signs stand beside the ways.
fn line(app: &App, more: Option<El>, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let side = |it: &Option<El>| if it.is_some() { SIDE } else { 0.0 };
    let mut room = super::edge::wide(app) - 2.0 * size::INSET - side(&more);
    // Such a page leads back to where the user was.
    if app.board.is_some() {
        let notice = app.list.notice.as_ref().map(|it| notice(it, app, look));
        let back = back(look).on_press(App::leave_board);
        return Some(bar().gap(4.0).child(back).children(notice).children(more));
    }
    let signs = app.settings.rail;
    let strained = if signs { strain::sign(app, look, layer) } else { None };
    room -= side(&strained);
    // What is left needs the room first, then the names of the shelves.
    let signs = signs && app.everything.run.is_none();
    let kept = if signs && app.updates.on() { SIDE } else { 0.0 };
    let tells = app.settings.ways.has(Way::Usage);
    let some = if tells { dock::levels(app, dock::LEVEL, look).len() } else { 0 };
    let named = room - kept - some as f32 * dock::LEVEL;
    let (shelves, taken) = dock::shelves(app, named, look);
    room -= taken;
    let update = if signs { sign(app, room, look, layer) } else { None };
    room -= side(&update);
    let levels = if tells { dock::levels(app, room, look) } else { Vec::new() };
    let nothing = shelves.is_empty() && levels.is_empty() && more.is_none();
    if nothing && update.is_none() && strained.is_none() {
        return None;
    }
    let line = bar().children(shelves).child(rune::spacer()).children(levels);
    Some(line.children(more).children(update).children(strained))
}

/// How the update of everything goes, which has more to say than the line has room for.
fn going(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    if !app.settings.rail || app.board.is_some() || app.everything.run.is_none() {
        return None;
    }
    let update = sign(app, super::edge::wide(app) - 2.0 * size::INSET, look, layer)?;
    Some(row().key("going").w_full().justify_end().center_y().child(update))
}

/// What was done last. Without the bar of the projects it stands beside the ways.
fn done(app: &App, look: &Look) -> Option<El> {
    let last = app.list.notice.as_ref().filter(|_| app.settings.rail && app.board.is_none())?;
    Some(row().key("done").w_full().px(8.0).center_y().child(notice(last, app, look)))
}

fn bar() -> El {
    row().key("line").w_full().min_h(SIDE).center_y()
}

/// Shows the others, or hides them again.
fn more(count: usize, open: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let label = if open { look.texts.fewer_notices } else { look.texts.more_notices };
    let sign = if open {
        icon(&icons::CHEVRON_DOWN, 14.0).color(t.sidebar_muted).group_color(t.sidebar_foreground)
    } else {
        let count = text(format!("+{count}")).font(font::SMALL_MEDIUM);
        count.color(t.sidebar_muted).group_color(t.sidebar_foreground)
    };
    row()
        .key("more-notices")
        .size(SIDE, SIDE)
        .center()
        .radius(size::CONTROL_RADIUS)
        .hover(t.row_hover)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .help(label)
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(sign.a11y_hidden())
        .on_press(|app: &mut App| app.list.tells_all = !app.list.tells_all)
}

/// Beside the bar of the projects they stand below these, see [`beside`].
fn ways(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    if app.board.is_some() || app.settings.rail {
        return None;
    }
    let strained = strain::sign(app, look, layer);
    let ways = all(app, look, layer);
    let others = ways.len() + usize::from(strained.is_some());
    let wide = super::edge::wide(app) - 2.0 * size::INSET;
    // All have room beside each other in a sidebar as wide as it is at first.
    let gap = ((wide - (others + 1) as f32 * SIDE) / others as f32).clamp(0.0, 4.0);
    // What is said about something that was put away needs it first.
    let room = match app.list.notice {
        Some(_) => 0.0,
        None => wide - others as f32 * (SIDE + gap),
    };
    let update = sign(app, room, look, layer);
    let line = row()
        .key("ways")
        .w_full()
        .gap(gap)
        .center_y()
        .children(ways)
        .children(app.list.notice.as_ref().map(|it| notice(it, app, look)))
        .children(app.list.notice.is_none().then(rune::spacer))
        .children(update)
        .children(strained);
    Some(line)
}

/// The same ways below each other, at the foot of the bar with the projects.
pub fn beside(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    // The settings stand in the corner.
    let mut ways = all(app, look, layer);
    ways.rotate_left(1);
    col().key("ways").w_full().pt(6.0).pb(size::INSET).gap(2.0).items_center().children(ways)
}

/// Every way that is there now, the settings first.
fn all(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let way = |glyph, label, key: &str| button(glyph, label, look, SIDE, size::ICON).key(key.to_owned());
    let mark = |button: El, color| {
        let dot = el().key("dot").absolute(SIDE - 11.0, 6.0).size(6.0, 6.0).radius(3.0);
        button.child(dot.fill(color).a11y_hidden())
    };
    let connected = app.others.all.iter().any(|it| it.reach == Reach::Connected);
    let hosts = app.hosts_on().map(|on| {
        let way = way(&icons::HARD_DRIVE, texts.machines, "hosts");
        hosts::popover(app, if on { mark(way, t.success) } else { way }, look, layer)
    });
    let environments = (!app.others.all.is_empty()).then(|| {
        let way = way(&icons::SERVER, texts.environments, "environments");
        let way = if connected { mark(way, t.success) } else { way };
        way.on_press(|app: &mut App| app.show_page(Page::Environments))
    });
    // It is there while something waits, and says how much. The palette always leads to it.
    let waiting = crate::reviews::ready(app).len();
    let reviews = (waiting > 0 || app.board == Some(Board::Reviews)).then(|| {
        let label = format!("{}: {waiting}", texts.reviews);
        button(&icons::FILE_DIFF, &label, look, SIDE, size::ICON).key("reviews").on_press(App::show_reviews)
    });
    // It is there while there is something to read. The palette always leads to it.
    let inbox = (app.unread_notices() > 0 || app.shows_inbox())
        .then(|| mark(way(&icons::INBOX, texts.inbox, "inbox"), t.info).on_press(App::toggle_inbox));
    let shown = Way::ALL.into_iter().filter(|it| app.settings.ways.has(*it)).map(|it| {
        let button = way(it.glyph(), it.name(texts), it.key());
        match it {
            Way::Pulls => button.on_press(App::go_to_pulls),
            Way::Issues => button.on_press(App::go_to_issues),
            Way::Usage => button.on_press(|app: &mut App| app.show_page(Page::Usage)),
        }
    });
    let settings = way(&icons::SETTINGS, texts.settings, "settings").on_press(App::toggle_settings);
    std::iter::once(settings)
        .chain(shown)
        .chain(hosts)
        .chain(environments)
        .chain(reviews)
        .chain(inbox)
        .collect()
}

fn back(look: &Look) -> El {
    let t = &look.theme.t;
    let sign = icon(&icons::ARROW_LEFT, size::ICON).color(super::quiet(look)).a11y_hidden();
    let word = text(look.texts.back).font(font::UI_MEDIUM).color(t.sidebar_muted);
    row()
        .key("back")
        .h(SIDE)
        .grow(1.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(t.row_hover)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(look.texts.back)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(sign)
        .child(word.group_color(t.sidebar_foreground))
}

fn connection(app: &App, look: &Look) -> Option<El> {
    if app.steady_reach(&None) == Reach::Connected {
        return None;
    }
    let (said, tone) = match app.connection {
        // The other says it where the chat is.
        Connection::Connected | Connection::Broken => return None,
        Connection::Connecting => (look.texts.connecting, Tone::Plain),
        Connection::Lost => (look.texts.disconnected, Tone::Broken),
    };
    Some(sentence(&icons::UNPLUG, said, tone, look).key("connection"))
}
