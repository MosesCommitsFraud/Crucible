//! The guide through the changes of a pull request: which there are, where the user is in them, and that one is being
//! written while they do something else.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use crucible_diff::{Cut, Mark};
use crucible_kit::Texts;
use crucible_proto::{Failure, Guide, GuideNow, GuideRun, ProjectId, Stop, Time};
use rune::{Key, KeyEvent, Mods, Tx};

use crate::app::App;
use crate::notices::Say;
use crate::pulls::PullTab;
use crate::toasts::Tone;

/// How often the daemon is asked whether one is ready.
const AGAIN: Time = 2_000;

#[derive(Default)]
pub struct Guides {
    /// By the address of the pull request.
    known: HashMap<String, GuideNow>,
    /// Those that are waited for.
    runs: Vec<Run>,
    asked: Time,
    /// The one that was just wished for and has not begun.
    pub starting: Option<(ProjectId, u64)>,
    /// By the address and the commit, as a new guide is a new tour.
    tours: HashMap<(String, String), Tour>,
    /// The list of stops is open where there is no room beside them.
    pub listed: bool,
    /// The files of the stop in sight that are open.
    pub open: HashSet<String>,
    /// What the agent said when it failed.
    pub details: bool,
    /// The commit whose files are read, with those that were asked for and what is in them.
    read: (String, HashMap<String, Option<String>>),
}

/// Where the user is in a guide.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tour {
    pub at: usize,
    pub seen: BTreeSet<usize>,
}

/// A guide that is being written, and for what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub project: ProjectId,
    pub number: u64,
    url: String,
    title: String,
}

/// The letter that leads from a line to its note.
pub fn letter(note: usize) -> String {
    let letter = u8::try_from(note).ok().filter(|it| *it < 26).map(|it| char::from(b'A' + it));
    letter.map_or_else(|| (note + 1).to_string(), String::from)
}

/// The files of a stop that none of its excerpts are from.
pub fn others(stop: &Stop) -> impl Iterator<Item = &crucible_proto::Covered> {
    stop.files.iter().filter(|it| stop.excerpts.iter().all(|shown| shown.path != it.path))
}

/// What of the changes a stop shows: its excerpts, and then its other files.
fn cuts(stop: &Stop) -> Vec<Cut> {
    let excerpts = stop.excerpts.iter().map(|it| {
        let notes = stop.notes.iter().enumerate();
        let own = notes.filter(|(_, note)| note.path == it.path && (it.from..=it.to).contains(&note.line));
        let marks = own.map(|(at, it)| Mark { line: it.line, sign: letter(at), title: it.title.clone() });
        let lines = Some((it.from, it.to));
        Cut { path: it.path.clone(), lines, removed: it.removed, marks: marks.collect() }
    });
    let files = others(stop).map(|it| Cut { path: it.path.clone(), ..Cut::default() });
    excerpts.chain(files).collect()
}

impl App {
    pub fn guides_on(&self) -> bool {
        self.writing.as_ref().is_some_and(|it| it.writing.guides)
    }

    /// The tab goes with them.
    pub fn leave_guides(&mut self) {
        if self.pulls.tab == PullTab::Guide && !self.guides_on() {
            self.show_pull_tab(PullTab::Summary);
        }
    }

    /// What there is for the pull request on its page. `None` while that is not known.
    pub fn guide_now(&self) -> Option<&GuideNow> {
        self.guides.known.get(&self.viewed_pull()?.url)
    }

    fn guide(&self) -> Option<&Guide> {
        self.guide_now()?.guide.as_ref()
    }

    /// Whether one is written for the pull request on its page, or is about to be.
    pub fn is_guiding(&self) -> bool {
        self.guide_now().is_some_and(GuideNow::is_running)
            || self.pulls.viewing.is_some() && self.guides.starting == self.pulls.viewing
    }

    /// Where the user is in the guide on the page.
    pub fn tour(&self) -> Tour {
        let place =
            self.viewed_pull().zip(self.guide()).map(|(pull, it)| (pull.url.clone(), it.head.clone()));
        let mut tour = place.and_then(|it| self.guides.tours.get(&it)).cloned().unwrap_or_default();
        tour.at = tour.at.min(self.guide().map_or(0, |it| it.stops.len().saturating_sub(1)));
        tour
    }

    fn keep_tour(&mut self, tour: Tour) {
        let place =
            self.viewed_pull().zip(self.guide()).map(|(pull, it)| (pull.url.clone(), it.head.clone()));
        if let Some(place) = place {
            self.guides.tours.insert(place, tour);
        }
    }

    pub fn look_at_guide(&mut self) {
        let place = self.pulls.viewing.zip(self.viewed_pull()).filter(|_| self.guides_on());
        if let (Some(((project, _), pull)), Some(link)) = (place, &self.link) {
            link.guide(project, pull.url.clone());
        }
    }

    pub fn guide_known(&mut self, url: String, now: GuideNow) {
        let running = now.is_running();
        let own = self.pulls.viewing.zip(self.viewed_pull()).filter(|it| it.1.url == url);
        let own = own.map(|((project, number), pull)| Run {
            project,
            number,
            url: url.clone(),
            title: pull.title.clone(),
        });
        let failed = matches!(now.run, Some(GuideRun::Failed { .. }));
        let written = now.guide.as_ref().map(|it| it.at);
        let before = self.guides.known.insert(url.clone(), now);
        let new = written.is_some() && written != before.and_then(|it| it.guide).map(|it| it.at);
        match self.guides.runs.iter().position(|it| it.url == url) {
            Some(at) if !running => {
                let run = self.guides.runs.remove(at);
                // A daemon that started again knows nothing of it.
                if failed || new {
                    self.guide_ended(run, failed);
                }
            }
            None if running => self.guides.runs.extend(own),
            _ => {}
        }
        self.cut_guide();
    }

    pub fn write_guide(&mut self) {
        let Some((project, number)) = self.pulls.viewing.filter(|_| !self.is_guiding()) else { return };
        let Some(link) = &self.link else { return };
        link.write_guide(project, number);
        self.guides.starting = Some((project, number));
        // What is there can be read on until the new one is ready.
        if self.guide().is_none() {
            self.show_pull_tab(PullTab::Guide);
        }
    }

    pub fn guide_begun(&mut self, project: ProjectId, number: u64, begun: Result<Box<GuideNow>, Failure>) {
        if self.guides.starting == Some((project, number)) {
            self.guides.starting = None;
        }
        let Some(pull) = self.known_pull(project, number) else { return };
        let run = Run { project, number, url: pull.url.clone(), title: pull.title.clone() };
        match begun {
            Ok(now) => {
                if self.guides.runs.iter().all(|it| it.url != run.url) {
                    self.guides.runs.push(run.clone());
                }
                self.guide_known(run.url, *now);
            }
            Err(failure) => self.problem = Some(failure),
        }
    }

    /// Asks how those go that are being written.
    pub fn keep_guides(&mut self, now: Time, tx: &mut Tx) {
        if self.guides.runs.is_empty() {
            return;
        }
        if now.saturating_sub(self.guides.asked) >= AGAIN {
            self.guides.asked = now;
            for run in &self.guides.runs {
                if let Some(link) = &self.link {
                    link.guide(run.project, run.url.clone());
                }
            }
        }
        tx.wake_after(Duration::from_millis(AGAIN));
    }

    /// Tells the user, unless they see it.
    fn guide_ended(&mut self, run: Run, failed: bool) {
        let seen = self.pulls.viewing == Some((run.project, run.number))
            && self.pulls.tab == PullTab::Guide
            && self.page.is_none()
            && (self.beside_list().is_some() || self.pull_beside_chat());
        if self.focused && !seen {
            let tone = if failed { Tone::Warning } else { Tone::Good };
            self.say_of_guide(run, tone);
        } else if !self.focused
            && self.settings.notices.threads.shows()
            && let Some(teller) = &self.teller
        {
            teller(Say::Guide { run, failed });
        }
    }

    pub fn open_guide(&mut self, project: ProjectId, number: u64) {
        self.page = None;
        self.visit_pull(project, number);
        if self.guides_on() {
            self.show_pull_tab(PullTab::Guide);
        }
    }

    /// Shows what the stop in sight is about, in the changes as they are now. A guide from before the last push says
    /// that it is one.
    pub fn cut_guide(&mut self) {
        let cuts = self.guide().and_then(|it| it.stops.get(self.tour().at)).map(cuts).unwrap_or_default();
        self.pulls.files.set_pieces(cuts);
        self.read_guide_files();
    }

    /// Reads the files that the stop shows, so that the lines around the excerpts can be unfolded.
    fn read_guide_files(&mut self) {
        let Some(head) = self.pulls.seen.clone().filter(|_| self.pulls.tab == PullTab::Guide) else { return };
        if self.pulls.files.totals().is_none() {
            return;
        }
        if self.guides.read.0 != head {
            self.guides.read = (head.clone(), HashMap::new());
        }
        let stop = self.guide().and_then(|it| it.stops.get(self.tour().at));
        let shown = stop.into_iter().flat_map(|it| &it.excerpts).map(|it| &it.path);
        let paths: BTreeSet<String> = shown.chain(&self.guides.open).cloned().collect();
        for path in paths {
            match self.guides.read.1.get(&path) {
                Some(Some(text)) => self.pulls.files.unfold(&path, text),
                Some(None) => {}
                None => {
                    if let (Some((project, number)), Some(link)) = (self.pulls.viewing, &self.link) {
                        link.pull_file(project, number, head.clone(), path.clone());
                        self.guides.read.1.insert(path, None);
                    }
                }
            }
        }
    }

    pub fn pull_file_known(&mut self, commit: &str, path: String, text: String) {
        if self.guides.read.0 == commit {
            self.pulls.files.unfold(&path, &text);
            self.guides.read.1.insert(path, Some(text));
        }
    }

    /// Opens a file of the stop in sight below its name, or closes it.
    pub fn turn_guide_file(&mut self, path: &str) {
        if !self.guides.open.remove(path) {
            self.guides.open.insert(path.to_owned());
            self.read_guide_files();
        }
    }

    /// Goes to a stop. Whoever goes on has read the one before.
    pub fn go_to_stop(&mut self, to: usize) {
        let mut tour = self.tour();
        if to > tour.at {
            tour.seen.insert(tour.at);
        }
        tour.at = to;
        self.keep_tour(tour);
        self.guides.listed = false;
        self.guides.open.clear();
        self.cut_guide();
    }

    pub fn step_guide(&mut self, on: bool) {
        let (at, count) = (self.tour().at, self.guide().map_or(0, |it| it.stops.len()));
        let to = if on { at + 1 } else { at.saturating_sub(1) };
        if to != at && to < count {
            self.go_to_stop(to);
        }
    }

    /// The last stop is read, and the review can be written.
    pub fn end_guide(&mut self) {
        let mut tour = self.tour();
        tour.seen.insert(tour.at);
        self.keep_tour(tour);
        (self.pulls.composing, self.pulls.reviews) = (true, true);
    }

    /// The letters that go through the stops, while nothing is written.
    pub fn guide_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let there = self.beside_list().is_some() || self.pull_beside_chat();
        let shown = there && self.pulls.viewing.is_some() && self.pulls.tab == PullTab::Guide;
        let covered = self.page.is_some()
            || self.palette.is_some()
            || self.doubt.is_some()
            || self.pulls.composing
            || self.pulls.menus.iter().any(rune_kit::MenuState::is_open);
        if !shown || covered || tx.text_focused() || key.mods != Mods::NONE || self.guide().is_none() {
            return false;
        }
        let Key::Text(typed) = &key.key else { return false };
        let on = typed.eq_ignore_ascii_case("j");
        if !on && !typed.eq_ignore_ascii_case("k") {
            return false;
        }
        self.step_guide(on);
        true
    }
}

impl Run {
    /// What came of it, and for which pull request.
    pub fn said(&self, failed: bool, texts: &Texts) -> (&'static str, String) {
        let title = if failed { texts.guide_failed } else { texts.guide_ready };
        (title, format!("#{} {}", self.number, self.title))
    }
}
