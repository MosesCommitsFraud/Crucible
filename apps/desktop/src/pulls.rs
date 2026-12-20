//! The pull requests of a project, on its page: a list, and below the chosen one what it says and how it went.

use crucible_kit::{Look, button, icon_button, working};
use crucible_proto::{
    CheckState, Failure, ProjectId, Pull, PullDetail, PullState, Remark, Reviewed, ThreadId, ThreadState,
};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{Markdown, SegmentedControl};

use crate::app::App;
use crate::overview;
use crate::project::{Listed, hint};
use crate::pull::signs;
use crate::reason;

/// What was asked for last, and the answer.
#[derive(Default)]
pub struct Pulls {
    of: Option<ProjectId>,
    /// Those that were merged or closed, instead of those that still wait.
    pub ended: bool,
    pub known: Option<Result<Vec<Pull>, Failure>>,
    asking: bool,
    /// The one that is unfolded.
    pub open: Option<u64>,
    pub detail: Option<(u64, Result<PullDetail, Failure>)>,
    /// The log that is unfolded, by the address of its check. `None` while it is asked for.
    pub log: Option<(String, Option<Result<String, Failure>>)>,
}

impl App {
    /// Shows the list of a project, wherever the window was.
    pub fn show_pulls(&mut self) {
        self.new_thread(self.place());
        self.list_on_page(Listed::Pulls);
    }

    pub fn list_on_page(&mut self, listed: Listed) {
        self.listed = listed;
        self.look_at_pulls();
    }

    /// Asks for the list if it is in sight. What is known of another project is gone then.
    pub fn look_at_pulls(&mut self) {
        let project = self.project();
        if self.listed != Listed::Pulls || self.open.is_some() {
            return;
        }
        if self.pulls.of != project {
            self.pulls = Pulls { of: project, ended: self.pulls.ended, ..Pulls::default() };
        }
        if let (Some(project), Some(link)) = (project, &self.link)
            && !self.pulls.asking
        {
            self.pulls.asking = true;
            link.pulls(project, self.pulls.ended);
            if let Some(number) = self.pulls.open {
                link.pull_detail(project, number);
            }
        }
    }

    pub fn pulls_known(&mut self, project: ProjectId, ended: bool, result: Result<Vec<Pull>, Failure>) {
        if self.pulls.of != Some(project) {
            return;
        }
        self.pulls.asking = false;
        if self.pulls.ended == ended {
            self.pulls.known = Some(result);
        } else {
            // The other ones were asked for meanwhile.
            self.look_at_pulls();
        }
    }

    pub fn pull_detail_known(
        &mut self,
        project: ProjectId,
        number: u64,
        result: Result<PullDetail, Failure>,
    ) {
        if self.pulls.of == Some(project) && self.pulls.open == Some(number) {
            self.pulls.detail = Some((number, result));
        }
    }

    /// Shows the log of a check, or folds it again.
    fn toggle_log(&mut self, url: String) {
        if self.pulls.log.as_ref().is_some_and(|it| it.0 == url) {
            self.pulls.log = None;
            return;
        }
        if let (Some(project), Some(link)) = (self.pulls.of, &self.link) {
            link.check_log(project, url.clone());
            self.pulls.log = Some((url, None));
        }
    }

    pub fn log_known(&mut self, url: &str, log: Result<String, Failure>) {
        if let Some(it) = self.pulls.log.as_mut().filter(|it| it.0 == url) {
            it.1 = Some(log);
        }
    }

    /// Puts for a new thread of the project what failed into its field, for an agent to find out why. The user sends it.
    fn hand_over(&mut self, written: &str, tx: &mut Tx) {
        let project = self.pulls.of;
        self.new_thread(project);
        *self.draft_mut() = TextEdit::new(written);
        tx.focus_when_shown_in("composer", "input", false);
    }

    fn turn_pulls(&mut self, ended: bool) {
        if self.pulls.ended != ended {
            self.pulls.ended = ended;
            (self.pulls.known, self.pulls.open, self.pulls.detail) = (None, None, None);
            self.look_at_pulls();
        }
    }

    pub fn unfold_pull(&mut self, number: u64) {
        self.pulls.detail = None;
        self.pulls.open = (self.pulls.open != Some(number)).then_some(number);
        if let (Some(number), Some(project), Some(link)) = (self.pulls.open, self.pulls.of, &self.link) {
            link.pull_detail(project, number);
        }
    }

    /// The thread that works on the branch of a pull request, rather one that is not put away.
    fn thread_on(&self, branch: &str) -> Option<ThreadId> {
        let project = self.pulls.of?;
        let on = |it: &&crucible_proto::Thread| {
            it.project == Some(project) && it.branch.as_deref() == Some(branch)
        };
        let found = self.state.threads.values().filter(on);
        found.max_by_key(|it| (it.state == ThreadState::Active, it.updated)).map(|it| it.id)
    }
}

pub fn list(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let pulls = &app.pulls;
    let state = SegmentedControl::new(&[texts.pulls_open, texts.pulls_ended], Some(pulls.ended as usize))
        .key("state")
        .label(texts.pull_requests)
        .fit()
        .look(look.theme.segmented())
        .on_pick(|app: &mut App, at, _| app.turn_pulls(at == 1))
        .build(&look.theme.kit);
    let again =
        icon_button(look, &icons::REFRESH, texts.look_again).key("again").on_press(App::look_at_pulls);
    let controls = row()
        .key("controls")
        .w_full()
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .child(state)
        .child(spacer())
        .children(pulls.asking.then(|| working(look, look.theme.muted)))
        .child(again);
    let rows = match &pulls.known {
        None => Vec::new(),
        Some(Err(failure)) => vec![hint(&reason::said(failure, texts), look)],
        Some(Ok(all)) if all.is_empty() => {
            vec![hint(if pulls.ended { texts.no_ended_pulls } else { texts.no_open_pulls }, look)]
        }
        Some(Ok(all)) => all.iter().map(|it| entry(app, it, look)).collect(),
    };
    col().key("pulls").w_full().gap(1.0).child(controls).children(rows)
}

fn entry(app: &App, pull: &Pull, look: &Look) -> El {
    let number = pull.number;
    let open = app.pulls.open == Some(number);
    let line = line(app, pull, open, look).on_press(move |app: &mut App| app.unfold_pull(number));
    col().key(format!("pull-{number}")).w_full().child(line).children(open.then(|| detail(app, pull, look)))
}

fn line(app: &App, pull: &Pull, open: bool, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (glyph, color, mark, label) = signs(pull, look);
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let mut about = vec![format!("#{}", pull.number)];
    about.extend((!pull.author.is_empty()).then(|| pull.author.clone()));
    about.extend((!pull.branch.is_empty()).then(|| format!("{} → {}", pull.branch, pull.base)));
    let review = match pull.review {
        Some(Reviewed::Approved) => Some((texts.review_approved, theme.added)),
        Some(Reviewed::Refused) => Some((texts.review_refused, theme.error)),
        Some(Reviewed::Needed) => Some((texts.review_needed, theme.attention)),
        None => None,
    };
    let unmerged = matches!(pull.state, PullState::Open | PullState::Draft);
    let conflicts = (pull.conflicts && unmerged)
        .then(|| (texts.pull_conflicts.replacen("{}", &pull.base, 1), theme.error));
    let review = review.filter(|_| unmerged).map(|(said, color)| (said.to_owned(), color));
    let notes = conflicts
        .into_iter()
        .chain(review)
        .enumerate()
        .map(|(at, (said, color))| text(said).key(format!("note-{at}")).font(font::SMALL).color(color));
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(pull.title.clone()).key("title").font(font::UI).color(theme.text).truncate())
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
        .label(format!("{label}: {}", pull.title))
        .expanded(open)
        .focusable(true)
        .child(icon(glyph, size::ICON).color(color).a11y_hidden())
        .child(words)
        .children(notes)
        .children(mark.map(|it| it.key("checks").a11y_hidden()))
        .children(overview::span(pull.updated, app.now).map(|it| small(it).key("updated")))
}

fn detail(app: &App, pull: &Pull, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let url = pull.url.clone();
    let browse = button(look, texts.in_browser, false, true, move |_: &mut App, tx: &mut Tx| {
        drop(tx.open_url(&url));
    });
    let thread = app.thread_on(&pull.branch).map(|id| {
        button(look, texts.go_to_thread, true, true, move |app: &mut App| app.go_to(id)).key("thread")
    });
    let size = [(pull.added, "+", theme.added), (pull.removed, "−", theme.removed)]
        .map(|(n, sign, color)| text(format!("{sign}{n}")).key(sign).font(font::SMALL_MEDIUM).color(color));
    let actions = row()
        .key("actions")
        .w_full()
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .children(size)
        .child(spacer())
        .child(browse.key("browse"))
        .children(thread);
    let parts = match app.pulls.detail.as_ref().filter(|it| it.0 == pull.number).map(|it| &it.1) {
        None => vec![row().key("waiting").child(working(look, theme.muted))],
        Some(Err(failure)) => vec![hint(&reason::said(failure, texts), look).px(0.0)],
        Some(Ok(detail)) => told(app, detail, look),
    };
    col()
        .key("detail")
        .w_full()
        .ml(size::ICON + 20.0)
        .pr(size::ICON + 30.0)
        .pt(4.0)
        .pb(16.0)
        .gap(12.0)
        .child(actions)
        .children(parts)
}

fn told(app: &App, detail: &PullDetail, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let body = match detail.body.trim() {
        "" => text(texts.no_description).font(font::UI).color(theme.muted),
        body => written("body", body, look),
    };
    let mut parts = vec![body.key("body")];
    if !detail.checks.is_empty() {
        let checks = detail.checks.iter().enumerate().map(|(at, it)| {
            let (mark, said) = match it.state {
                CheckState::Passed => (icon(&icons::CHECK, 14.0).color(theme.added), texts.check_passed),
                CheckState::Failed => (icon(&icons::X, 14.0).color(theme.error), texts.check_failed),
                CheckState::Pending => {
                    (icon(&icons::CIRCLE, 10.0).color(theme.attention), texts.check_pending)
                }
            };
            let line = row()
                .key(format!("check-{at}"))
                .w_full()
                .min_h(size::TARGET)
                .gap(8.0)
                .center_y()
                .radius(size::CONTROL_RADIUS)
                .child(row().size(size::ICON, size::ICON).center().child(mark.a11y_hidden()))
                .child(text(it.name.clone()).font(font::UI).color(theme.text).truncate().shrink());
            let actions =
                (it.url.as_deref().is_some_and(is_job) && it.state == CheckState::Failed).then(|| {
                    let url = it.url.clone().unwrap_or_default();
                    let open = app.pulls.log.as_ref().is_some_and(|it| it.0 == url);
                    let name = if open { texts.hide_log } else { texts.show_log };
                    button(look, name, false, true, move |app: &mut App| app.toggle_log(url.clone()))
                        .key("log")
                });
            let line = match it.url.clone() {
                Some(url) => line
                    .role("link")
                    .label(format!("{}: {said}", it.name))
                    .help(texts.pull_open_in_browser)
                    .hover(theme.raised)
                    .cursor(Cursor::Pointer)
                    .focusable(true)
                    .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url))),
                None => line.label(format!("{}: {said}", it.name)),
            };
            let line = row()
                .key(format!("check-{at}"))
                .w_full()
                .gap(8.0)
                .center_y()
                .child(line.key("line").w(0.0).grow(1.0));
            let shown = app.pulls.log.as_ref().filter(|log| Some(&log.0) == it.url.as_ref());
            let log = shown.map(|(_, log)| log_view(log.as_ref(), &it.name, detail_number(app), look));
            col().key(format!("check-{at}")).w_full().gap(6.0).child(line.children(actions)).children(log)
        });
        parts.push(part("checks", texts.checks, checks.collect(), look));
    }
    if !detail.remarks.is_empty() {
        let remarks = detail.remarks.iter().enumerate();
        let remarks = remarks.map(|(at, it)| remark(app, at, it, look)).collect();
        parts.push(part("remarks", texts.remarks, remarks, look).gap(12.0));
    }
    parts
}

/// Whether the address leads to a job of GitHub Actions, which has a log.
fn is_job(url: &str) -> bool {
    url.starts_with("https://") && url.contains("/actions/runs/") && url.contains("/job/")
}

fn detail_number(app: &App) -> u64 {
    app.pulls.detail.as_ref().map_or(0, |it| it.0)
}

/// The end of a log, and a button that gives it to an agent.
fn log_view(log: Option<&Result<String, Failure>>, check: &str, number: u64, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let body = match log {
        None => row().key("waiting").child(working(look, theme.muted)),
        Some(Err(failure)) => hint(&reason::said(failure, texts), look).px(0.0),
        Some(Ok(log)) if log.trim().is_empty() => hint(texts.log_empty, look).px(0.0),
        Some(Ok(log)) => {
            let written = text(log.clone()).key("text").font(font::CODE).color(theme.text).selectable(true);
            let lines = col().key("lines").w_full().px(10.0).py(10.0).child(written);
            let lines = lines.max_h(320.0).scroll(rune::ScrollSpec::stick_bottom());
            let asked = texts.fix_check.replacen("{}", check, 1).replacen("{}", &number.to_string(), 1);
            let written = format!("{asked}\n\n```text\n{}\n```\n", log.trim_end());
            let fix = button(look, texts.fix_with_agent, true, true, move |app: &mut App, tx: &mut Tx| {
                app.hand_over(&written, tx);
            })
            .key("fix")
            .help(texts.fix_with_agent_why);
            let copy = {
                let log = log.clone();
                button(look, texts.copy, false, true, move |_: &mut App, tx: &mut Tx| tx.copy(log.clone()))
                    .key("copy")
            };
            col()
                .key("found")
                .w_full()
                .gap(8.0)
                .child(lines.radius(size::CONTROL_RADIUS).fill(theme.field).border(1.0, theme.line))
                .child(row().key("buttons").gap(8.0).child(fix).child(copy))
        }
    };
    col().key("log").w_full().pl(size::ICON + 8.0).child(body)
}

fn part(key: &str, name: &str, rows: Vec<El>, look: &Look) -> El {
    let name = text(name.to_owned()).key("name").font(font::UI_MEDIUM).color(look.theme.text);
    col().key(key.to_owned()).w_full().gap(4.0).child(name).children(rows)
}

fn remark(app: &App, at: usize, remark: &Remark, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let review = remark.review.map(|it| match it {
        Reviewed::Approved => (texts.review_approved, theme.added),
        Reviewed::Refused => (texts.review_refused, theme.error),
        Reviewed::Needed => (texts.review_needed, theme.attention),
    });
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let who = row()
        .key("who")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(remark.author.clone()).key("author").font(font::SMALL_MEDIUM).color(theme.text))
        .children(review.map(|(said, color)| text(said).key("review").font(font::SMALL).color(color)))
        .children(overview::span(remark.at, app.now).map(|it| small(it).key("at")));
    let body = (!remark.body.trim().is_empty()).then(|| written(&format!("remark-{at}"), &remark.body, look));
    col().key(format!("remark-{at}")).w_full().gap(4.0).child(who).children(body)
}

/// What somebody wrote there. Others may have written it, so only pages of the web open from it.
fn written(key: &str, said: &str, look: &Look) -> El {
    let web = |url: &str| url.starts_with("https://") || url.starts_with("http://");
    Markdown::new(said)
        .key(format!("md-{key}"))
        .selectable(true)
        .scroll_wide(true)
        .style(look.theme.markdown().body_font(font::UI))
        .link_targets(web)
        .on_link_tx(move |_: &mut App, url, tx: &mut Tx| {
            if web(url) {
                drop(tx.open_url(url));
            }
        })
        .build(&look.theme.kit)
}
