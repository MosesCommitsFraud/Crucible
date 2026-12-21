//! The pull request of the open thread's branch, beside its title.

use crucible_kit::Look;
use crucible_proto::{Failure, Pull, PullState, ThreadId, Time};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Tx, icon, row, text};

use crate::app::App;

/// How often it is asked again while the thread is open. Each time asks a server.
pub const AGAIN: Time = 60_000;

impl App {
    /// Asks the forge, through the daemon, about the open thread's branch.
    pub fn look_at_pull(&self) {
        if let (Some(thread), Some(link)) = (self.open, &self.link) {
            link.pull(thread);
        }
    }

    pub fn pulled(&mut self, thread: ThreadId, pull: Option<Pull>, missing: bool) {
        match &pull {
            Some(pull) => _ = self.list.pulls.insert(thread, pull.clone()),
            // What was not found because nobody could ask says nothing.
            None if missing => _ = self.list.pulls.remove(&thread),
            None => {}
        }
        if self.open == Some(thread) {
            self.pull = pull.map(|it| (thread, it));
            self.no_pull = missing.then_some(thread);
        }
    }

    /// Opening, merging or making one ready ended.
    pub fn acted_on_pull(&mut self, thread: ThreadId, result: Result<Option<Pull>, Failure>) {
        let here = self.open == Some(thread);
        if here && let Some(leaving) = &mut self.leaving {
            leaving.busy = false;
            if result.is_ok() {
                leaving.pull = None;
                leaving.merging = None;
            }
        }
        match result {
            Ok(pull) => {
                // Without an answer it is asked again, as if nothing was said.
                if pull.is_some() {
                    self.pulled(thread, pull, false);
                } else {
                    self.look_at_pull();
                }
            }
            Err(problem) => self.problem = Some(problem),
        }
        if here {
            // It was pushed for that.
            self.look_at_changes();
        }
    }

    /// Whether the open thread's branch has commits for another one and no pull request with them yet.
    pub fn can_open_pull(&self) -> bool {
        let Some(found) = self.leaving.as_ref().map(|it| &it.found) else { return false };
        let free = match self.shown_pull() {
            Some(pull) => pull.state == PullState::Closed,
            None => self.open.is_some() && self.no_pull == self.open,
        };
        free && found.onto.is_some()
            && !found.beyond.is_empty()
            && !found.beyond.iter().any(|it| it.credits_agent)
    }

    /// The pull request of the open thread, if it can still be merged.
    pub fn unmerged_pull(&self) -> Option<&Pull> {
        self.shown_pull().filter(|it| matches!(it.state, PullState::Open | PullState::Draft))
    }

    /// The pull request of the open thread, as it was last seen.
    pub fn shown_pull(&self) -> Option<&Pull> {
        self.pull.as_ref().filter(|(thread, _)| self.open == Some(*thread)).map(|(_, it)| it)
    }
}

/// Its picture and colour, how its checks went, and all of that in words.
pub fn signs(pull: &Pull, look: &Look) -> (&'static Icon, Color, Option<El>, String) {
    let (theme, texts) = (&look.theme, look.texts);
    let tone = |(dark, alpha): (u32, f32), light: u32| {
        if theme.dark { Color::srgb(dark).alpha(alpha) } else { Color::srgb(light) }
    };
    let (glyph, color, state) = match pull.state {
        PullState::Open => (&icons::GIT_PULL_REQUEST_ARROW, tone((0x5ee9b5, 0.9), 0x009966), texts.pull_open),
        PullState::Draft => {
            (&icons::GIT_PULL_REQUEST_DRAFT, tone((0x9f9fa9, 0.8), 0x71717b), texts.pull_draft)
        }
        PullState::Merged => (&icons::GIT_MERGE, tone((0xc4b4ff, 0.9), 0x7f22fe), texts.pull_merged),
        PullState::Closed => {
            (&icons::GIT_PULL_REQUEST_CLOSED, tone((0xffa2a2, 0.9), 0xe7000b), texts.pull_closed)
        }
    };
    let checks = pull.checks;
    // The worst says the most, and the label says all of them.
    let mark = if checks.failed > 0 {
        Some(icon(&icons::X, 12.0).color(theme.error))
    } else if checks.pending > 0 {
        Some(icon(&icons::CIRCLE, 9.0).color(theme.attention))
    } else if checks.passed > 0 {
        Some(icon(&icons::CHECK, 12.0).color(theme.added))
    } else {
        None
    };
    let counted = [
        (checks.failed, texts.checks_failed),
        (checks.pending, texts.checks_pending),
        (checks.passed, texts.checks_passed),
    ];
    let counted = counted.into_iter().filter(|(n, _)| *n > 0).map(|(n, say)| say(n as usize));
    let label = std::iter::once(format!("{} #{}, {state}", texts.pull_request, pull.number)).chain(counted);
    let label = label.collect::<Vec<_>>().join(", ");
    (glyph, color, mark, label)
}

/// The same as a line among what is known about the thread, with its title.
pub fn line(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let pull = app.shown_pull()?;
    let (glyph, color, mark, label) = signs(pull, look);
    let url = pull.url.clone();
    Some(
        row()
            .key("pull-line")
            .w_full()
            .h(size::DETAIL)
            .px(10.0)
            .gap(10.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover_fill(theme.raised)
            .cursor(Cursor::Pointer)
            .role("link")
            .label(format!("{label}: {}", pull.title))
            .help(format!("{}\n{}", pull.title, texts.pull_open_in_browser))
            .focusable(true)
            .child(icon(glyph, size::ICON).color(color).a11y_hidden())
            .child(text(format!("#{}", pull.number)).font(font::UI_MEDIUM).color(color).a11y_hidden())
            .child(text(pull.title.clone()).font(font::UI).color(theme.text).truncate().grow(1.0).shrink())
            .children(mark.map(|it| it.key("checks").a11y_hidden()))
            .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url))),
    )
}

/// Its number and state, and how its checks went. It opens in the browser.
pub fn chip(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let pull = app.shown_pull()?;
    let (glyph, color, mark, label) = signs(pull, look);
    let url = pull.url.clone();
    Some(
        row()
            .key("pull")
            .h(size::AROUND)
            .px(8.0)
            .gap(6.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover_fill(theme.raised)
            .cursor(Cursor::Pointer)
            .role("link")
            .label(label)
            .help(format!("{}\n{}", pull.title, texts.pull_open_in_browser))
            .focusable(true)
            .child(icon(glyph, 14.0).color(color).a11y_hidden())
            .child(text(format!("#{}", pull.number)).font(font::SMALL_MEDIUM).color(color).a11y_hidden())
            .children(mark.map(|it| it.key("checks").a11y_hidden()))
            .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url))),
    )
}
