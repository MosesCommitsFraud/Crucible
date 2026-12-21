//! How the branch of the project in sight stands to the server's, and a button beside it that brings the two
//! together. What is new on the server is asked for now and then while the project is in sight.

use crucible_kit::{KeepsFocus, Look, working};
use crucible_proto::{Failure, ProjectId, Time, Tracking};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, icon, row, text};

use crate::app::App;
use crate::reason::said;

/// How long what is known of the server counts before it is asked again.
const FRESH: Time = 5 * 60 * 1000;

#[derive(Default)]
pub struct Sync {
    of: Option<ProjectId>,
    pub tracking: Option<Tracking>,
    pub busy: bool,
    pub failed: Option<Failure>,
    /// When the server was last asked.
    fetched: Option<Time>,
}

impl App {
    /// Asks how the project's branch stands, and the server too if that was long ago.
    pub fn look_at_sync(&mut self) {
        let project = self.project();
        if self.open.is_some() {
            return;
        }
        if self.sync.of != project {
            self.sync = Sync { of: project, ..Sync::default() };
        }
        let now = (self.clock)();
        let fetch = self.sync.fetched.is_none_or(|it| now.saturating_sub(it) > FRESH);
        if let (Some(project), Some(link)) = (project, &self.link) {
            if fetch {
                self.sync.fetched = Some(now);
            }
            link.tracking(project, fetch);
        }
    }

    pub fn tracking_known(
        &mut self,
        project: ProjectId,
        found: Result<Option<Tracking>, Failure>,
        synced: bool,
    ) {
        if self.sync.of != Some(project) {
            return;
        }
        if synced {
            self.sync.busy = false;
        }
        match found {
            Ok(tracking) => (self.sync.tracking, self.sync.failed) = (tracking, None),
            // Only a sync that was asked for says why it failed.
            Err(failure) if synced => self.sync.failed = Some(failure),
            Err(_) => {}
        }
    }

    pub fn sync_project(&mut self) {
        if self.sync.busy {
            return;
        }
        if let (Some(project), Some(link)) = (self.sync.of, &self.link) {
            (self.sync.busy, self.sync.failed) = (true, None);
            link.sync(project);
        }
    }
}

/// Beside the branch: what is new on either side, and the button that syncs. Nothing while there is no branch.
pub fn chip(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let tracking = app.sync.tracking.as_ref()?;
    let color = if app.sync.failed.is_some() { theme.error } else { theme.muted };
    let (glyph, words, label) = match &tracking.upstream {
        None => (&icons::ARROW_UP, Some(texts.sync_publish.to_owned()), texts.sync_publish.to_owned()),
        Some(_) if tracking.ahead + tracking.behind == 0 => (&icons::REFRESH, None, texts.sync.to_owned()),
        Some(_) => {
            let counts = format!("↓{} ↑{}", tracking.behind, tracking.ahead);
            let label =
                format!("{}, {}", (texts.sync_behind)(tracking.behind), (texts.sync_ahead)(tracking.ahead));
            (&icons::REFRESH, Some(counts), format!("{}: {label}", texts.sync))
        }
    };
    let help = app.sync.failed.as_ref().map_or_else(|| label.clone(), |it| said(it, texts));
    // The arrows of the counts say enough by themselves, and the line has little room.
    let sign = if app.sync.busy {
        Some(working(look, theme.muted))
    } else {
        let counted = tracking.upstream.is_some() && words.is_some();
        (!counted).then(|| icon(glyph, 14.0).key("sign").color(color).a11y_hidden())
    };
    let chip = row()
        .key("sync")
        .h(size::AROUND)
        .px(6.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .help(help)
        .keeps_focus()
        .children(sign)
        .children(words.map(|it| text(it).key("counts").font(font::SMALL_MEDIUM).color(color)));
    Some(chip.on_press(App::sync_project))
}
