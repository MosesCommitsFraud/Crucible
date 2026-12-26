//! The runs of the workflows of GitHub Actions in a project, on its page: a list, and below the chosen one its jobs,
//! their steps and the log of a failed one.

use crucible_kit::{Look, button, icon_button, working};
use crucible_proto::{Failure, Job, ProjectId, Run, RunAct, RunDetail, RunState, Time};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Tx, col, icon, row, spacer, text};

use crate::app::App;
use crate::overview;
use crate::project::{Listed, hint};
use crate::pulls::{is_job, log_view};
use crate::reason;

/// What was asked for last, and the answer.
#[derive(Default)]
pub struct Runs {
    of: Option<ProjectId>,
    pub known: Option<Result<Vec<Run>, Failure>>,
    asking: bool,
    /// The one that is unfolded.
    pub open: Option<u64>,
    pub detail: Option<(u64, Result<RunDetail, Failure>)>,
    /// The log that is unfolded, by the address of its job. `None` while it is asked for.
    pub log: Option<(String, Option<Result<String, Failure>>)>,
    /// What was last done with a run, and how it went.
    pub acted: Option<Acted>,
    /// What a notification said of a run, and when. It is unfolded as soon as the runs are known.
    wanted: Option<(String, Option<Time>)>,
    /// None of them is the one that was wanted.
    lost: bool,
}

/// The run a notification such as `CI workflow run failed for main branch` tells of: the last one that began before.
fn told_of<'a>(runs: &'a [Run], said: &str, at: Option<Time>) -> Option<&'a Run> {
    let failed = said.contains(" workflow run failed for ");
    let is_meant = |it: &&Run| {
        said.starts_with(&format!("{} workflow run ", it.workflow))
            && said.ends_with(&format!(" for {} branch", it.branch))
            && (!failed || it.state == RunState::Failed)
            && at.zip(it.at).is_none_or(|(told, began)| began <= told)
    };
    runs.iter().filter(is_meant).max_by_key(|it| it.at)
}

pub struct Acted {
    pub run: u64,
    pub act: RunAct,
    /// `None` while it is on its way.
    pub done: Option<Result<(), Failure>>,
}

impl App {
    pub fn look_at_runs(&mut self) {
        let project = self.project();
        if self.listed != Some(Listed::Runs) || self.open.is_some() {
            return;
        }
        if self.runs.of != project {
            self.runs = Runs { of: project, ..Runs::default() };
        }
        if let (Some(project), Some(link)) = (project, &self.link)
            && !self.runs.asking
        {
            self.runs.asking = true;
            link.runs(project);
        }
    }

    pub fn runs_known(&mut self, project: ProjectId, found: Result<Vec<Run>, Failure>) {
        if self.runs.of == Some(project) {
            (self.runs.asking, self.runs.known) = (false, Some(found));
            self.unfold_wanted_run();
        }
    }

    /// Unfolds the run a notification tells of.
    pub fn find_run(&mut self, said: String, at: Option<Time>) {
        self.runs.wanted = Some((said, at));
        (self.runs.open, self.runs.lost) = (None, false);
        self.unfold_wanted_run();
    }

    fn unfold_wanted_run(&mut self) {
        let Some(Ok(runs)) = &self.runs.known else { return };
        let Some((said, at)) = &self.runs.wanted else { return };
        match told_of(runs, said, *at).map(|it| it.id) {
            Some(run) => {
                (self.runs.wanted, self.runs.lost) = (None, false);
                if self.runs.open != Some(run) {
                    self.unfold_run(run);
                }
            }
            // The answer that is on its way may have it.
            None if self.runs.asking => {}
            None => (self.runs.wanted, self.runs.lost) = (None, true),
        }
    }

    /// Unfolds a run and asks for its jobs, or folds it again.
    pub fn unfold_run(&mut self, run: u64) {
        if self.runs.open == Some(run) {
            (self.runs.open, self.runs.detail, self.runs.log) = (None, None, None);
            return;
        }
        (self.runs.open, self.runs.detail, self.runs.log) = (Some(run), None, None);
        if let (Some(project), Some(link)) = (self.runs.of, &self.link) {
            link.run_detail(project, run);
        }
    }

    pub fn run_detail_known(&mut self, project: ProjectId, run: u64, found: Result<RunDetail, Failure>) {
        if self.runs.of == Some(project) && self.runs.open == Some(run) {
            self.runs.detail = Some((run, found));
        }
    }

    fn toggle_run_log(&mut self, url: String) {
        if self.runs.log.as_ref().is_some_and(|it| it.0 == url) {
            self.runs.log = None;
            return;
        }
        if let (Some(project), Some(link)) = (self.runs.of, &self.link) {
            link.check_log(project, url.clone());
            self.runs.log = Some((url, None));
        }
    }

    pub fn run_log_known(&mut self, url: &str, log: Result<String, Failure>) {
        if let Some(it) = self.runs.log.as_mut().filter(|it| it.0 == url) {
            it.1 = Some(log);
        }
    }

    pub fn act_on_run(&mut self, run: u64, act: RunAct) {
        if self.runs.acted.as_ref().is_some_and(|it| it.done.is_none()) {
            return;
        }
        if let (Some(project), Some(link)) = (self.runs.of, &self.link) {
            link.act_on_run(project, run, act);
            self.runs.acted = Some(Acted { run, act, done: None });
        }
    }

    pub fn acted_on_run(&mut self, project: ProjectId, run: u64, done: Result<(), Failure>) {
        if self.runs.of != Some(project) {
            return;
        }
        let Some(acted) = self.runs.acted.as_mut().filter(|it| it.run == run) else { return };
        let ok = done.is_ok();
        acted.done = Some(done);
        // It stands differently now.
        if ok && let Some(link) = &self.link {
            self.runs.asking = true;
            link.runs(project);
            link.run_detail(project, run);
        }
    }
}

pub fn list(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let runs = &app.runs;
    let again =
        icon_button(look, &icons::REFRESH, texts.look_again).key("again").on_press(|app: &mut App| {
            app.runs.asking = false;
            app.look_at_runs();
        });
    let controls = row()
        .key("controls")
        .w_full()
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .child(spacer())
        .children(runs.asking.then(|| working(look, look.theme.muted)))
        .child(again);
    let rows = match &runs.known {
        None => Vec::new(),
        Some(Err(failure)) => vec![hint(&reason::said(failure, texts), look)],
        Some(Ok(all)) if all.is_empty() => vec![hint(texts.no_runs, look)],
        Some(Ok(all)) => all.iter().map(|it| entry(app, it, look)).collect(),
    };
    let lost = runs.lost.then(|| hint(texts.run_not_listed, look).key("lost"));
    col().key("runs").w_full().gap(1.0).child(controls).children(lost).children(rows)
}

/// The mark of a state, its colour and what it is called.
fn signs(state: RunState, look: &Look) -> (&'static Icon, Color, &'static str) {
    let (theme, texts) = (&look.theme, look.texts);
    match state {
        RunState::Passed => (&icons::CHECK, theme.added, texts.run_passed),
        RunState::Failed => (&icons::X, theme.error, texts.run_failed),
        RunState::Running => (&icons::CIRCLE_DOT, theme.attention, texts.run_running),
        RunState::Waiting => (&icons::CIRCLE, theme.muted, texts.run_waiting),
        RunState::Cancelled => (&icons::HAND_STOP, theme.muted, texts.run_cancelled),
        RunState::Skipped => (&icons::CIRCLE, theme.muted, texts.run_skipped),
    }
}

fn entry(app: &App, run: &Run, look: &Look) -> El {
    let id = run.id;
    let open = app.runs.open == Some(id);
    let line = line(app, run, open, look).on_press(move |app: &mut App| app.unfold_run(id));
    col().key(format!("run-{id}")).w_full().child(line).children(open.then(|| detail(app, run, look)))
}

fn line(app: &App, run: &Run, open: bool, look: &Look) -> El {
    let theme = &look.theme;
    let (glyph, color, said) = signs(run.state, look);
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let about: Vec<&str> = [run.workflow.as_str(), run.branch.as_str(), run.event.as_str()]
        .into_iter()
        .filter(|it| !it.is_empty())
        .collect();
    let title = if run.title.is_empty() { run.workflow.clone() } else { run.title.clone() };
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(title.clone()).key("title").font(font::UI).color(theme.text).truncate())
        .child(small(about.join(" · ")).key("about").truncate());
    row()
        .key("line")
        .w_full()
        .px(10.0)
        .py(7.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{said}: {title}"))
        .expanded(open)
        .focusable(true)
        .child(icon(glyph, size::ICON).color(color).a11y_hidden())
        .child(words)
        .children(run.at.and_then(|at| overview::span(at, app.now)).map(|it| small(it).key("at")))
}

fn detail(app: &App, run: &Run, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let id = run.id;
    let busy = app.runs.acted.as_ref().is_some_and(|it| it.done.is_none());
    let act = |name: &'static str, key: &str, act: RunAct| {
        button(look, name, false, !busy, move |app: &mut App| app.act_on_run(id, act)).key(key.to_owned())
    };
    let ended = !matches!(run.state, RunState::Running | RunState::Waiting);
    let url = run.url.clone();
    let browse = (!url.is_empty()).then(|| {
        button(look, texts.in_browser, false, true, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url)))
            .key("browse")
    });
    let actions = row()
        .key("actions")
        .w_full()
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(spacer())
        .children(busy.then(|| working(look, theme.muted)))
        .children(
            (ended && run.state == RunState::Failed)
                .then(|| act(texts.rerun_failed, "rerun-failed", RunAct::RerunFailed)),
        )
        .children(ended.then(|| act(texts.rerun_all, "rerun", RunAct::Rerun)))
        .children((!ended).then(|| act(texts.cancel_run, "cancel", RunAct::Cancel)))
        .children(browse);
    let said = app.runs.acted.as_ref().filter(|it| it.run == id).and_then(|it| match &it.done {
        Some(Ok(())) => {
            let said =
                if it.act == RunAct::Cancel { texts.run_cancelled_now } else { texts.run_started_again };
            Some(text(said).font(font::SMALL).color(theme.added))
        }
        Some(Err(failure)) => {
            Some(text(reason::said(failure, texts)).font(font::SMALL).color(theme.error).wrap())
        }
        None => None,
    });
    let parts = match app.runs.detail.as_ref().filter(|it| it.0 == id).map(|it| &it.1) {
        None => vec![row().key("waiting").child(working(look, theme.muted))],
        Some(Err(failure)) => vec![hint(&reason::said(failure, texts), look).px(0.0)],
        Some(Ok(detail)) => {
            detail.jobs.iter().enumerate().map(|(at, job)| job_view(app, run, at, job, look)).collect()
        }
    };
    col()
        .key("detail")
        .w_full()
        .ml(size::ICON + 20.0)
        .pr(size::ICON + 30.0)
        .pt(4.0)
        .pb(16.0)
        .gap(8.0)
        .child(actions)
        .children(said.map(|it| it.key("said")))
        .children(parts)
}

fn job_view(app: &App, run: &Run, at: usize, job: &Job, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (glyph, color, said) = signs(job.state, look);
    let mark = |glyph, color| {
        row().size(size::ICON, size::ICON).center().child(icon(glyph, 14.0).color(color).a11y_hidden())
    };
    let has_log = is_job(&job.url) && job.state == RunState::Failed;
    let log_button = has_log.then(|| {
        let url = job.url.clone();
        let open = app.runs.log.as_ref().is_some_and(|it| it.0 == url);
        let name = if open { texts.hide_log } else { texts.show_log };
        button(look, name, false, true, move |app: &mut App| app.toggle_run_log(url.clone())).key("log")
    });
    let head = row()
        .key("head")
        .w_full()
        .min_h(size::TARGET)
        .gap(8.0)
        .center_y()
        .label(format!("{}: {said}", job.name))
        .child(mark(glyph, color))
        .child(text(job.name.clone()).key("name").font(font::UI).color(theme.text).truncate().shrink())
        .child(spacer())
        .children(log_button);
    // Only the steps that did not pass say something that the job does not.
    let steps = job
        .steps
        .iter()
        .enumerate()
        .filter(|(_, it)| it.1 != RunState::Passed && job.state != RunState::Passed);
    let steps = steps.map(|(at, (name, state))| {
        let (glyph, color, said) = signs(*state, look);
        row()
            .key(format!("step-{at}"))
            .w_full()
            .pl(size::ICON + 8.0)
            .gap(8.0)
            .center_y()
            .label(format!("{name}: {said}"))
            .child(mark(glyph, color))
            .child(text(name.clone()).font(font::SMALL).color(theme.muted).truncate().shrink())
    });
    let shown = app.runs.log.as_ref().filter(|it| it.0 == job.url);
    let log = shown.map(|(_, log)| {
        let asked = texts.fix_job.replacen("{}", &job.name, 1).replacen("{}", &run.workflow, 1);
        log_view(log.as_ref(), asked, look)
    });
    col().key(format!("job-{at}")).w_full().gap(4.0).child(head).children(steps).children(log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_leads_to_the_run_it_tells_of() {
        let run = |id, branch: &str, state, at| Run {
            id,
            workflow: "CI".into(),
            title: String::new(),
            branch: branch.into(),
            event: "push".into(),
            state,
            at: Some(at),
            url: String::new(),
        };
        let runs = [
            run(5, "main", RunState::Failed, 90),
            run(4, "main", RunState::Passed, 40),
            run(3, "main", RunState::Failed, 30),
            run(2, "look", RunState::Failed, 20),
            run(1, "main", RunState::Failed, 10),
        ];
        let found = |said: &str, at| told_of(&runs, said, Some(at)).map(|it| it.id);
        assert_eq!(found("CI workflow run failed for main branch", 50), Some(3));
        assert_eq!(found("CI workflow run succeeded for main branch", 50), Some(4));
        assert_eq!(found("CI workflow run failed for look branch", 50), Some(2));
        assert_eq!(found("Release workflow run failed for main branch", 50), None);
        assert_eq!(found("CI workflow run failed for main branch", 5), None);
    }
}
