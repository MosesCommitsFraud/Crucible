//! The bottom of the sidebar: what the program has to say, and the ways to what is not about a single thread.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, col, el, row, spacer, text};

use super::{button, hint, sentence};
use crate::app::{App, Connection, Notice};
use crate::others::Reach;
use crate::settings::Page;
use crate::{daemon, marks};

const SIDE: f32 = 32.0;

pub fn foot(app: &App, look: &Look) -> El {
    let warned = app.storage_warning(look.texts).map(|it| {
        sentence(&icons::ALERT_TRIANGLE, &it, look)
            .key("storage-warning")
            .help(look.texts.storage)
            .on_press(|app: &mut App| app.show_page(Page::Storage))
    });
    col()
        .key("foot")
        .w_full()
        .pt(4.0)
        .px(size::INSET)
        .pb(size::INSET)
        .gap(size::INSET)
        .children(connection(app, look))
        .children(marks::bar(app, look))
        .children(app.list.notice.as_ref().map(|it| notice(it, look)))
        .children(daemon::outdated(app, look))
        .children(warned)
        .child(ways(app, look))
}

fn ways(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let way = |glyph, label, key: &str| button(glyph, label, look, SIDE, size::ICON).key(key.to_owned());
    let mark = |button: El, color| {
        let dot = el().key("dot").absolute(SIDE - 11.0, 6.0).size(6.0, 6.0).radius(3.0);
        button.child(dot.fill(color).a11y_hidden())
    };
    let connected = app.others.all.iter().any(|it| it.reach == Reach::Connected);
    let machines = (!app.others.all.is_empty()).then(|| {
        let way = way(&icons::HARD_DRIVE, texts.environments, "environments");
        let way = if connected { mark(way, t.success) } else { way };
        way.on_press(|app: &mut App| app.show_page(Page::Environments))
    });
    // It is there while there is something to read. The palette always leads to it.
    let inbox = (app.unread_notices() > 0 || app.inbox.shown)
        .then(|| mark(way(&icons::INBOX, texts.inbox, "inbox"), t.info).on_press(App::toggle_inbox));
    row()
        .key("ways")
        .w_full()
        .gap(4.0)
        .center_y()
        .child(way(&icons::SETTINGS, texts.settings, "settings").on_press(App::toggle_settings))
        .child(way(&icons::GIT_PULL_REQUEST_ARROW, texts.pull_requests, "pulls").on_press(App::show_pulls))
        .child(way(&icons::CIRCLE_DOT, texts.issues, "issues").on_press(App::show_issues))
        .child(
            way(&icons::CHART_NO_AXES_COLUMN, texts.usage, "usage")
                .on_press(|app: &mut App| app.show_page(Page::Usage)),
        )
        .children(machines)
        .children(inbox)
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

fn notice(notice: &Notice, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let counted;
    let (said, undo) = match notice {
        Notice::Archived(..) => (texts.archived, true),
        Notice::Settled(threads, _) if threads.len() > 1 => {
            counted = (texts.settled_threads)(threads.len());
            (counted.as_str(), true)
        }
        Notice::Settled(..) => (texts.settled, true),
        Notice::WorktreeRemoved => (texts.worktree_removed, false),
        Notice::Moved => (texts.moved, false),
        Notice::Restored(..) => (texts.restored, true),
        Notice::Discarded(..) => (texts.discarded, true),
        Notice::NotKept => (texts.turn_not_kept, false),
    };
    let undo = undo.then(|| {
        row()
            .key("undo")
            .h(24.0)
            .px(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover(t.row_hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(texts.undo)
            .focusable(true)
            .child(text(texts.undo).font(font::SMALL_MEDIUM).color(t.sidebar_foreground))
            .on_press(|app: &mut App| app.undo())
    });
    row()
        .key("notice")
        .w_full()
        .h(size::ROW)
        .pl(10.0)
        .center_y()
        .live_region(rune::LiveRegion::Polite)
        .child(text(said.to_owned()).font(font::SMALL).color(t.sidebar_muted).truncate().shrink())
        .child(spacer())
        .children(undo)
}
