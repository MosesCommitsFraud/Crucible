//! The bottom of the sidebar: what the program has to say, and the ways to what is not about a single thread.

use crucible_kit::{Look, Texts};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, col, el, icon, row, text};
use serde::{Deserialize, Serialize};

use super::{button, hint, sentence};
use crate::app::{App, Connection, Notice};
use crate::daemon;
use crate::hosts;
use crate::others::Reach;
use crate::settings::Page;
use crate::updates::sign::sign;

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
            Self::Usage => &icons::CHART_NO_AXES_COLUMN,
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

pub fn foot(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let warned = app.storage_warning(look.texts).map(|it| {
        sentence(&icons::ALERT_TRIANGLE, &it, look).key("storage-warning").help(look.texts.storage).on_press(
            |app: &mut App, tx: &mut Tx| {
                app.show_scope(None);
                app.show_page(Page::Storage);
                app.folds.space = true;
                tx.scroll_into_view("space");
            },
        )
    });
    col()
        .key("foot")
        .w_full()
        .pt(4.0)
        .px(size::INSET)
        .pb(size::INSET)
        .gap(size::INSET)
        .children(connection(app, look))
        .children(daemon::outdated(app, look))
        .children(warned)
        .children(hosts::changing(app, look))
        .child(ways(app, look, layer))
}

fn ways(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let way = |glyph, label, key: &str| button(glyph, label, look, SIDE, size::ICON).key(key.to_owned());
    let mark = |button: El, color| {
        let dot = el().key("dot").absolute(SIDE - 11.0, 6.0).size(6.0, 6.0).radius(3.0);
        button.child(dot.fill(color).a11y_hidden())
    };
    // Such a page leads back to where the user was.
    if app.board.is_some() {
        let back = back(look).on_press(App::leave_board);
        let notice = app.list.notice.as_ref().map(|it| notice(it, look));
        return row().key("ways").w_full().gap(4.0).center_y().child(back).children(notice);
    }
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
    // It is there while there is something to read. The palette always leads to it.
    let inbox = (app.unread_notices() > 0 || app.inbox.shown)
        .then(|| mark(way(&icons::INBOX, texts.inbox, "inbox"), t.info).on_press(App::toggle_inbox));
    // All seven have room beside each other in a sidebar as wide as it is at first.
    let gap = if hosts.is_some() && environments.is_some() && inbox.is_some() { 2.0 } else { 4.0 };
    row()
        .key("ways")
        .w_full()
        .gap(gap)
        .center_y()
        .child(way(&icons::SETTINGS, texts.settings, "settings").on_press(App::toggle_settings))
        .children(Way::ALL.into_iter().filter(|it| app.settings.ways.has(*it)).map(|it| {
            let button = way(it.glyph(), it.name(texts), it.key());
            match it {
                Way::Pulls => button.on_press(App::go_to_pulls),
                Way::Issues => button.on_press(App::go_to_issues),
                Way::Usage => button.on_press(|app: &mut App| app.show_page(Page::Usage)),
            }
        }))
        .children(hosts)
        .children(environments)
        .children(inbox)
        .children(app.list.notice.as_ref().map(|it| notice(it, look)))
        .children(app.list.notice.is_none().then(rune::spacer))
        .children(sign(app, look))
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
    let said = match app.connection {
        // The other says it where the chat is.
        Connection::Connected | Connection::Broken => return None,
        Connection::Connecting => look.texts.connecting,
        Connection::Lost => look.texts.disconnected,
    };
    Some(hint(said, look).key("connection").live_region(rune::LiveRegion::Polite))
}

/// What was done last, beside the ways and never over the list.
fn notice(notice: &Notice, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let several = |one: &str, count: usize| if count > 1 { format!("{one} {count}") } else { one.to_owned() };
    let (said, undo) = match notice {
        Notice::Archived(threads) => (several(texts.archived, threads.len()), true),
        Notice::Settled(threads, _) => (several(texts.settled, threads.len()), true),
        Notice::Snoozed(threads, _) => (several(texts.snoozed, threads.len()), true),
        Notice::WorktreeRemoved => (texts.worktree_removed.to_owned(), false),
        Notice::Moved => (texts.moved.to_owned(), false),
        Notice::Restored(..) => (texts.restored.to_owned(), true),
        Notice::Discarded(..) => (texts.discarded.to_owned(), true),
        Notice::NotKept => (texts.turn_not_kept.to_owned(), false),
        Notice::NotQueued { kept } => {
            let then = if *kept { texts.change_kept } else { texts.change_dropped };
            (format!("{}. {then}", texts.not_queued), false)
        }
    };
    let said = if undo { format!("{said},") } else { said };
    let undo = undo.then(|| {
        let word = text(texts.undo).font(font::TINY).color(t.sidebar_muted);
        row()
            .key("undo")
            .h(24.0)
            .center_y()
            .radius(size::SMALL_RADIUS)
            .hover_group()
            .child(word.group_color(t.sidebar_foreground))
            .cursor(Cursor::Pointer)
            .role("button")
            .label(texts.undo)
            .focusable(true)
            .focus_ring(2.0, 0.0, look.focus)
            .on_press(|app: &mut App| app.undo())
    });
    let words = text(said.clone()).key("words").font(font::TINY).color(t.sidebar_muted);
    row()
        .key("notice")
        .grow(1.0)
        .min_w(0.0)
        .h(24.0)
        .gap(4.0)
        .center_y()
        .justify_end()
        .live_region(rune::LiveRegion::Polite)
        .child(words.truncate().shrink().help(said))
        .children(undo)
}
