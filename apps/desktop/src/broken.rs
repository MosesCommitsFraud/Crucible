//! Shown in place of everything else while the daemon cannot use its database.

use crucible_kit::{Look, button, working};
use crucible_proto::{Broken, BrokenBy, Failure, Time};
use crucible_theme::{font, size};
use rune::{El, col, row, text};

use crate::app::App;
use crate::reason::said;
use crate::{overview, settings};

pub struct Breakage {
    pub broken: Broken,
    /// What was chosen, until the daemon is back.
    pub restoring: Option<Option<Time>>,
}

impl App {
    fn restore_database(&mut self, backup: Option<Time>) {
        if let (Some(breakage), Some(link)) = (&mut self.breakage, &self.link)
            && breakage.restoring.is_none()
        {
            breakage.restoring = Some(backup);
            self.problem = None;
            link.restore_database(backup);
        }
    }

    /// If it worked, the daemon comes back with all there is.
    pub fn restored_database(&mut self, result: Result<(), Failure>) {
        if let (Err(problem), Some(breakage)) = (result, &mut self.breakage) {
            breakage.restoring = None;
            self.problem = Some(problem);
        }
    }
}

pub fn page(app: &App, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let Some(Breakage { broken, restoring }) = &app.breakage else { return col() };
    let damaged = broken.cause == BrokenBy::Damage;
    let (title, why) = match broken.cause {
        BrokenBy::Damage => (texts.broken, texts.broken_why),
        BrokenBy::NewerVersion => (texts.broken_newer, texts.broken_newer_why),
    };
    let choice = |backup: Option<Time>, label: &str, main: bool| {
        if *restoring == Some(backup) {
            return row().h(size::ROW).px(14.0).center().child(working(look, theme.muted));
        }
        let press = move |app: &mut App| app.restore_database(backup);
        button(look, label, main, restoring.is_none(), press).key("restore")
    };
    let backups = broken.backups.iter().enumerate().map(|(index, at)| {
        let age = overview::span(*at, app.now, texts);
        let name = age.map_or(texts.backup_fresh.to_owned(), |it| format!("{} {it}", texts.backup_age));
        let choice = choice(Some(*at), texts.backup_restore, index == 0);
        settings::line(look, &name, None).key(format!("backup-{at}")).child(choice)
    });
    let none = (damaged && broken.backups.is_empty())
        .then(|| text(texts.backup_none).key("none").font(font::UI).color(theme.text).wrap().pt(12.0));
    let empty =
        damaged.then(|| {
            settings::line(look, texts.start_empty, Some(texts.start_empty_detail))
                .key("empty")
                .child(choice(None, texts.start_empty_act, false))
        });
    let problem = app.problem.as_ref();
    let problem =
        problem.map(|it| text(said(it, texts)).key("problem").font(font::UI).color(theme.error).wrap());
    col().key("broken").w_full().h_full().center().window_drag().padding(24.0).child(
        col()
            .key("about")
            .w_full()
            .max_w(560.0)
            .gap(8.0)
            .child(text(title).key("title").font(font::TITLE).color(theme.text).wrap())
            .child(text(why).key("why").font(font::UI).color(theme.muted).wrap())
            .child(text(broken.detail.clone()).key("detail").font(font::SMALL).color(theme.muted).wrap())
            .children(none)
            .child(settings::group(look, "choices", None, backups.chain(empty).collect()).pt(8.0))
            .children(problem),
    )
}
