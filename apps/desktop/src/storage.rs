//! What takes how much space, and deleting build folders and worktrees by hand. It is a part of a settings page.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crucible_kit::{Look, Texts, button, dropdown, field, icon_button, working};
use crucible_proto::strain::Need;
use crucible_proto::{
    BuildFolder, BuildPart, Cleared, Failure, Measured, OwnData, ProjectId, SavedStates, ThreadId,
    ThreadState, Tidied, Time, Worktree,
};
use crucible_theme::{font, icons, size};
use rune::{El, col, el, row, spacer, text};
use rune_kit::{Checkbox, SegmentedControl, SelectOption, SelectState, headless::Select};

use crate::app::App;
use crate::confirm::Confirm;
use crate::overview;
use crate::reason::said;
use crate::settings::{self, Page, heading, rule, setting};
use crate::worktree::Tree;

/// How often to ask what the daemon has measured on its own.
const PACE: Time = 60 * 60 * 1000;
const GIGABYTE: u64 = 1_000_000_000;
/// Below or above how many gigabytes the app says something. Zero is never.
const LIMITS: [u64; 4] = [25, 50, 100, 0];

/// What comes first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    #[default]
    Size,
    /// The latest first.
    Use,
}

/// What is known about the build folders.
#[derive(Default)]
pub struct Storage {
    /// `None` until they were measured for the first time.
    pub folders: Option<Vec<BuildFolder>>,
    pub worktrees: Vec<Worktree>,
    pub own: OwnData,
    pub measuring: bool,
    /// Why nothing is known, if measuring did not work.
    pub failed: Option<Failure>,
    pub measured: Option<Time>,
    /// How many bytes are free on the fullest drive.
    pub free: Option<u64>,
    /// What the daemon deleted on its own, or why it did not.
    pub tidied: Vec<Tidied>,
    /// When it last looked for that, and what came of it.
    pub cleared: Option<Cleared>,
    /// It does so right now, because the user wants it.
    pub clearing: bool,
    /// What there is to go back to.
    pub states: SavedStates,
    /// When the daemon was last asked what it knows.
    pub asked: Option<Time>,
    /// Paths of those the user wants to delete.
    pub chosen: BTreeSet<String>,
    pub asking: bool,
    pub order: Order,
    /// Only what belongs to this project is shown.
    pub only: Option<ProjectId>,
    projects: SelectState,
    /// Paths of those that are being deleted.
    pub deleting: BTreeSet<String>,
}

impl Storage {
    /// Its build folders went with it.
    pub fn worktree_gone(&mut self, path: &str) {
        if let Some(gone) = self.worktrees.iter().find(|it| it.path == path)
            && let Some(free) = &mut self.free
        {
            *free = free.saturating_add(gone.bytes);
        }
        self.worktrees.retain(|it| it.path != path);
        for folder in self.folders.iter_mut().flat_map(|it| it.extract_if(.., |it| it.owner == path)) {
            self.chosen.remove(&folder.path);
        }
    }

    /// Paths and sizes of what is chosen. Nothing that is hidden right now, because nobody sees that it would be deleted
    /// too, and no part of a folder that goes as a whole.
    pub fn picked(&self) -> Vec<(&str, u64)> {
        let mut picked = Vec::new();
        for folder in self.shown() {
            if self.chosen.contains(&folder.path) {
                picked.push((folder.path.as_str(), folder.bytes));
            } else {
                let parts = self.parts(folder).into_iter().filter(|it| self.chosen.contains(&it.path));
                picked.extend(parts.map(|it| (it.path.as_str(), it.bytes)));
            }
        }
        picked
    }

    fn parts<'a>(&self, folder: &'a BuildFolder) -> Vec<&'a BuildPart> {
        let mut parts: Vec<_> = folder.parts.iter().collect();
        if self.order == Order::Use {
            parts.sort_by_key(|it| Reverse(it.used));
        }
        parts
    }

    /// Takes a folder or a part of one, or leaves it.
    pub fn choose(&mut self, path: &str) {
        let whole = self.folders.iter().flatten().find(|it| {
            it.path == path || self.chosen.contains(&it.path) && it.parts.iter().any(|it| it.path == path)
        });
        let leaves = self.chosen.remove(path);
        let Some(whole) = whole else {
            if !leaves {
                self.chosen.insert(path.to_owned());
            }
            return;
        };
        for part in &whole.parts {
            self.chosen.remove(&part.path);
        }
        if whole.path != path {
            // All but this one.
            self.chosen.remove(&whole.path);
            let others = whole.parts.iter().filter(|it| it.path != path && it.kept.is_none());
            self.chosen.extend(others.map(|it| it.path.clone()));
        } else if !leaves {
            self.chosen.insert(path.to_owned());
        }
    }

    fn shown(&self) -> Vec<&BuildFolder> {
        self.sorted(self.folders.iter().flatten(), |it| (it.project, it.bytes, it.used))
    }

    fn sorted<'a, T>(
        &self,
        all: impl Iterator<Item = &'a T>,
        about: impl Fn(&T) -> (Option<ProjectId>, u64, Option<Time>),
    ) -> Vec<&'a T> {
        let mut shown: Vec<_> = all.filter(|it| self.only.is_none() || about(it).0 == self.only).collect();
        match self.order {
            Order::Size => shown.sort_by_key(|it| Reverse(about(it).1)),
            Order::Use => shown.sort_by_key(|it| Reverse(about(it).2)),
        }
        shown
    }
}

impl App {
    pub fn measure_storage(&mut self) {
        if let Some(link) = &self.link
            && !self.storage.measuring
        {
            self.storage.measuring = true;
            link.storage();
        }
    }

    /// Asks for what is known already, but not all the time.
    pub fn recall_storage(&mut self) {
        let now = (self.clock)();
        if let Some(link) = &self.link
            && self.storage.asked.is_none_or(|it| now.saturating_sub(it) >= PACE)
        {
            self.storage.asked = Some(now);
            link.last_storage();
        }
    }

    /// Older news would bring back what was deleted since, and nobody's choice changes while they look.
    pub fn storage_known(&mut self, found: Measured) {
        if found.at > self.storage.measured && self.page != Some(Page::Storage) {
            self.show_storage(found);
        }
    }

    pub fn storage_measured(&mut self, result: Result<Measured, Failure>) {
        self.storage.measuring = false;
        self.storage.failed = None;
        match result {
            Ok(found) => self.show_storage(found),
            Err(problem) => {
                self.storage.failed = Some(problem.clone());
                self.problem = Some(problem);
            }
        }
    }

    fn show_storage(&mut self, found: Measured) {
        // Only what nobody works with any more is suggested.
        let unused = found.folders.iter().filter(|it| it.kept.is_none() && !it.changed && self.is_done(it));
        self.storage.chosen = unused.map(|it| it.path.clone()).collect();
        self.storage.folders = Some(found.folders);
        self.storage.worktrees = found.worktrees;
        self.storage.own = found.own;
        self.storage.measured = found.at;
        self.storage.free = found.free;
        self.storage.tidied = found.tidied;
        self.storage.cleared = found.cleared.map(|it| *it);
        self.storage.states = found.states;
    }

    /// What the user should know about, if anything. A full drive matters more than a large project.
    pub fn storage_warning(&self, texts: &Texts) -> Option<String> {
        let limits = self.settings;
        let free = self.storage.free.filter(|it| *it < limits.least_free.saturating_mul(GIGABYTE));
        // The sign at the foot of the sidebar already says so.
        let said = self.machine.load.as_ref().is_some_and(|it| it.strain.since.contains_key(&Need::Disk));
        let free = free.filter(|_| !said);
        if let Some(free) = free {
            return Some(format!("{} {}", bytes(free, texts), texts.still_free));
        }
        let mut projects: BTreeMap<ProjectId, u64> = BTreeMap::new();
        for folder in self.storage.folders.iter().flatten() {
            if let Some(project) = folder.project {
                *projects.entry(project).or_default() += folder.bytes;
            }
        }
        let (project, size) = projects.into_iter().max_by_key(|it| it.1)?;
        let most = limits.most_builds.saturating_mul(GIGABYTE);
        let name = &self.state.projects.get(&project).filter(|_| most > 0 && size > most)?.name;
        Some(format!("{name}: {} {}", bytes(size, texts), texts.of_builds))
    }

    /// Whether it is in a worktree whose threads are all done. A project's own folder is also the user's.
    fn is_done(&self, folder: &BuildFolder) -> bool {
        let threads = folder.threads.iter().filter_map(|it| self.state.threads.get(it));
        let project = folder.project.and_then(|it| self.state.projects.get(&it));
        project.is_none_or(|it| it.root != folder.owner)
            && threads.into_iter().all(|it| it.state != ThreadState::Active && it.branch.is_some())
    }

    fn delete_chosen(&mut self) {
        self.storage.asking = false;
        let Some(link) = &self.link else { return };
        let picked: Vec<_> = self.storage.picked().into_iter().map(|it| it.0.to_owned()).collect();
        for path in picked {
            self.storage.chosen.remove(&path);
            link.clean_storage(path.clone());
            self.storage.deleting.insert(path);
        }
    }

    pub fn storage_cleaned(&mut self, path: &str, result: Result<(), Failure>) {
        self.storage.deleting.remove(path);
        let Some(folders) = &mut self.storage.folders else { return };
        let within = |it: &BuildFolder| it.path == path || it.parts.iter().any(|it| it.path == path);
        let Some(at) = folders.iter().position(within) else { return };
        let folder = &mut folders[at];
        let part = folder.parts.iter().position(|it| it.path == path);
        match (result, part) {
            (Ok(()), part) => {
                let gone = part.map_or(folder.bytes, |it| folder.parts.remove(it).bytes);
                folder.bytes = folder.bytes.saturating_sub(gone);
                if let Some(free) = &mut self.storage.free {
                    *free = free.saturating_add(gone);
                }
                let trees = self.storage.worktrees.iter_mut().filter(|it| it.path == folder.owner);
                trees.for_each(|it| it.bytes = it.bytes.saturating_sub(gone));
                if part.is_none() {
                    folders.remove(at);
                }
            }
            (Err(reason), Some(part)) => folder.parts[part].kept = Some(reason),
            (Err(reason), None) => folder.kept = Some(reason),
        }
    }
}

pub fn page(app: &App, look: &Look, width: f32, layer: &mut Vec<El>) -> Vec<El> {
    let (theme, texts, storage) = (&look.theme, look.texts, &app.storage);
    let note = |said: String| text(said).font(font::UI).color(theme.muted).wrap();
    // What can be set does not depend on what is found.
    let Some(folders) = &storage.folders else {
        let wait = row().key("wait").px(16.0).pb(24.0).gap(8.0).center_y().child(working(look, theme.muted));
        let first = match storage.failed.as_ref().filter(|_| !storage.measuring) {
            Some(failure) => {
                let again = button(look, texts.measure, false, true, App::measure_storage).key("measure");
                let said = note(crate::reason::said(failure, texts).to_string()).shrink();
                row().key("failed").px(16.0).pb(24.0).gap(8.0).center_y().child(said).child(again)
            }
            None => wait.child(note(texts.measuring.into()).shrink()),
        };
        let mut page = vec![first];
        page.extend(rules(app, look));
        return page;
    };
    let shown = storage.shown();
    let total: u64 = shown.iter().map(|it| it.bytes).sum();
    let when = storage.measured.and_then(|it| overview::span(it, app.now, texts));
    let when = when.map_or(texts.just_measured.to_owned(), |it| format!("{} {it}", texts.measured_before));
    let again = button(look, texts.measure, false, !storage.measuring, App::measure_storage).key("measure");
    let picked: u64 = storage.picked().iter().map(|it| it.1).sum();
    let delete = button(look, texts.delete, true, picked > 0, |app: &mut App| app.storage.asking = true);
    let head = row()
        .key("head")
        .w_full()
        .px(16.0)
        .pb(12.0)
        .gap(8.0)
        .center_y()
        .child(
            col()
                .key("sum")
                .grow(1.0)
                .min_w(0.0)
                .child(text(bytes(total, texts)).key("total").font(font::UI_MEDIUM).color(theme.text))
                .child(text(when).key("when").font(font::SMALL).color(theme.muted)),
        )
        .children(storage.measuring.then(|| working(look, theme.muted)))
        .child(again)
        .child(delete.key("delete"));
    let mut page = vec![note(texts.builds_detail.into()).key("detail").px(16.0).pb(6.0), head];
    if folders.is_empty() {
        page.push(note(texts.no_builds.into()).key("none").px(16.0).pb(32.0));
    } else {
        page.push(sorting(app, look, layer));
    }
    let largest = shown.iter().map(|it| it.bytes).max().unwrap_or(1).max(1);
    if !shown.is_empty() {
        let lines = shown.into_iter().map(|it| line(app, it, largest, width >= WIDE_LINES, look)).collect();
        page.push(settings::group(look, "builds", None, lines));
    }
    page.extend(worktrees(app, look));
    page.extend(rules(app, look));
    page
}

/// When to warn, and what Crucible itself takes.
fn rules(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts, storage) = (&look.theme, look.texts, &app.storage);
    let choices = LIMITS.map(|it| if it == 0 { texts.never.into() } else { format!("{it} GB") });
    let choices = choices.each_ref().map(String::as_str);
    let chosen = |limit: u64| LIMITS.iter().position(|it| *it == limit);
    let usual = crate::settings::Settings::default();
    let least = setting(
        look,
        "least-free",
        texts.warn_free,
        None,
        &choices,
        (chosen(app.settings.least_free), chosen(usual.least_free)),
        |app, choice, _| app.settings.least_free = LIMITS[choice.min(LIMITS.len() - 1)],
    );
    let most = setting(
        look,
        "most-builds",
        texts.warn_builds,
        None,
        &choices,
        (chosen(app.settings.most_builds), chosen(usual.most_builds)),
        |app, choice, _| app.settings.most_builds = LIMITS[choice.min(LIMITS.len() - 1)],
    );
    let mut page = vec![settings::group(look, "warnings", Some(texts.warnings), vec![least, most])];
    let own = storage.own;
    let own = [
        ("database", texts.own_database, own.database),
        ("backups", texts.own_backups, own.backups),
        ("attachments", texts.own_attachments, own.attachments),
        ("folders", texts.own_folders, own.folders),
        ("logs", texts.own_logs, own.logs),
    ]
    .map(|(key, name, count)| {
        let size = text(bytes(count, texts)).font(font::UI).color(theme.text);
        settings::line(look, name, None).key(format!("own-{key}")).child(size)
    });
    page.push(settings::group(look, "own", Some(texts.own_data), own.into()));
    page
}

fn sorting(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    /// Instead of the id of a project.
    const ALL: &str = "all";
    const WIDE: f32 = 224.0;
    let (texts, storage) = (look.texts, &app.storage);
    let mut options = vec![SelectOption::new(ALL, texts.all_projects)];
    options.extend(
        overview::projects(app).into_iter().map(|it| SelectOption::new(it.id.to_string(), it.name.clone())),
    );
    let chosen = storage.only.map_or(ALL.to_owned(), |it| it.to_string());
    let shown = options.iter().find(|it| it.id() == chosen).map_or(texts.all_projects, SelectOption::label);
    let face = field(look, shown, WIDE, storage.projects.is_open());
    let project = Select::new("only")
        .options(options.clone())
        .label(texts.projects)
        .current(Some(&chosen))
        .open_state(&storage.projects, |app: &mut App| &mut app.storage.projects)
        .on_choose(|app: &mut App, id, _| {
            app.storage.only = app.state.projects.keys().copied().find(|it| it.to_string() == id);
        });
    let project = dropdown(look, project, face, WIDE, layer);
    let order = SegmentedControl::new(&[texts.by_size, texts.by_use], Some(storage.order as usize))
        .key("order")
        .label(texts.by_size)
        .fit()
        .look(look.theme.segmented())
        .on_pick(|app: &mut App, index, _| app.storage.order = [Order::Size, Order::Use][index])
        .build(&look.theme.kit);
    row().key("sorting").w_full().pb(8.0).gap(8.0).center_y().child(project).child(spacer()).child(order)
}

/// All of them, also without build folders.
fn worktrees(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let trees = app.storage.sorted(app.storage.worktrees.iter(), |it| (it.project, it.bytes, it.used));
    if trees.is_empty() {
        return Vec::new();
    }
    let heading = col()
        .key("worktrees")
        .w_full()
        .px(16.0)
        .gap(2.0)
        .child(
            row()
                .w_full()
                .min_h(28.0)
                .gap(8.0)
                .center_y()
                .child(heading(look, texts.worktrees))
                .child(rule(look)),
        )
        .child(text(texts.worktrees_detail).font(font::SMALL).color(theme.muted).wrap());
    let lines = trees.iter().map(|it| {
        let (name, state) = about(app, (it.project, &it.path, &it.threads), texts);
        let name = state.map_or(name.clone(), |state| format!("{name} ({state})"));
        let tree = match it.threads.first() {
            Some(thread) => Tree::Of(*thread),
            None => Tree::Left(it.path.clone()),
        };
        let free = it.threads.iter().all(|it| app.can_remove_worktree(*it));
        let action = if app.storage.deleting.contains(&it.path) {
            Some(working(look, theme.muted))
        } else {
            free.then(|| {
                icon_button(look, &icons::X, texts.worktree_remove)
                    .key("remove")
                    .on_press(move |app: &mut App| app.remove_tree(tree.clone(), false))
            })
        };
        let used = it.used.map(|it| overview::span(it, app.now, texts).unwrap_or_else(|| texts.now.into()));
        let used = used.map(|it| text(it).font(font::SMALL).color(theme.muted));
        settings::line(look, &name, Some(&it.path))
            .key(it.path.clone())
            .child(text(bytes(it.bytes, texts)).key("size").font(font::UI).color(theme.text))
            .child(row().key("used").w(56.0).child(spacer()).children(used))
            .child(row().key("action").size(size::ROW, size::ROW).center().children(action))
    });
    vec![heading, settings::group(look, "trees", None, lines.collect())]
}

/// What letting go of saved states means, and how much there is of them.
pub fn states_said(app: &App, texts: &Texts) -> String {
    let states = app.storage.states;
    match states.oldest.filter(|_| states.count > 0) {
        Some(oldest) => {
            let age = overview::span(oldest, app.now, texts).unwrap_or_else(|| texts.now.into());
            // It ends the sentence, and may be short for something.
            let age = age.trim_end_matches('.');
            let kept = if states.kept > 0 {
                format!(" {}.", (texts.kept_states)(states.kept))
            } else {
                String::new()
            };
            let mut count = (texts.states)(states.count);
            if states.bytes > 0 {
                count = format!("{count} ({} {})", texts.about, bytes(states.bytes, texts));
            }
            format!("{} {count}, {} {age}.{kept}", texts.clears_states_detail, texts.oldest_state)
        }
        None => texts.clears_states_detail.to_owned(),
    }
}

/// From how wide a page on the lines of folders also have a bar of their size. Below, the names keep that room.
const WIDE_LINES: f32 = 600.0;

/// How far what belongs to a folder stands to the right of it.
const INDENT: f32 = 32.0;

/// A folder, and below it what can go without the rest.
fn line(app: &App, folder: &BuildFolder, largest: u64, wide: bool, look: &Look) -> El {
    let whole = whole(app, folder, largest, wide, look);
    if folder.parts.is_empty() {
        return whole;
    }
    let parts = app.storage.parts(folder).into_iter().map(|it| part(app, folder, it, largest, wide, look));
    let inside: u64 = folder.parts.iter().map(|it| it.bytes).sum();
    let rest = Some(folder.bytes.saturating_sub(inside)).filter(|it| *it >= LEAST_REST).map(|rest| {
        let small = |said: String| text(said).font(font::SMALL).color(look.theme.muted);
        row()
            .key("rest")
            .w_full()
            .pl(10.0 + INDENT + size::TARGET + 8.0)
            .pr(14.0)
            .py(6.0)
            .gap(12.0)
            .child(small(look.texts.rest_of_builds.into()).wrap().grow(1.0).min_w(0.0))
            .child(row().w(64.0).child(spacer()).child(small(bytes(rest, look.texts))))
            .child(el().w(56.0))
    });
    col().key(format!("{}/", folder.path)).w_full().pb(6.0).child(whole).children(parts).children(rest)
}

/// What is left of a folder without its parts is only named from this size on.
const LEAST_REST: u64 = 100_000_000;

fn share(theme: &crucible_theme::Theme, bytes: u64, largest: u64) -> El {
    let share = (bytes as f32 / largest as f32).clamp(0.01, 1.0);
    let part = |share: f32| el().h(4.0).grow(share);
    row()
        .key("bar")
        .w(96.0)
        .h(4.0)
        .radius(2.0)
        .fill(theme.raised)
        .child(part(share).key("used").radius(2.0).fill(theme.muted))
        .child(part(1.0 - share).key("free"))
        .a11y_hidden()
}

fn part(app: &App, folder: &BuildFolder, part: &BuildPart, largest: u64, wide: bool, look: &Look) -> El {
    let (theme, texts, storage) = (&look.theme, look.texts, &app.storage);
    let name = part.path.strip_prefix(&folder.path).unwrap_or(&part.path).trim_start_matches(['/', '\\']);
    let deleting = [&part.path, &folder.path].into_iter().any(|it| storage.deleting.contains(it));
    let free = part.kept.is_none() && !deleting;
    let chosen = [&part.path, &folder.path].into_iter().any(|it| storage.chosen.contains(it));
    let path = part.path.clone();
    let (whose, all) = builders(app, &part.threads, texts);
    let check = Checkbox::new(chosen && free)
        .label(format!("{name}, {whose}"))
        .hide_label()
        .disabled(!free)
        .on_toggle(move |app: &mut App| app.storage.choose(&path))
        .build(&theme.kit)
        .size(size::TARGET, size::TARGET)
        .center();
    let small = |said: String| text(said).font(font::SMALL).color(theme.muted);
    let used = part.used.map(|it| overview::span(it, app.now, texts).unwrap_or_else(|| texts.now.into()));
    // What keeps the whole folder is said there.
    let kept = part.kept.as_ref().filter(|it| folder.kept.as_ref() != Some(*it));
    let kept = kept.map(|it| small(format!("{}: {}", texts.stays, said(it, texts))).key("kept").wrap());
    let whose = small(whose).key("threads").wrap();
    let whose = match all {
        Some(all) => whose.help(all),
        None => whose,
    };
    let about = col()
        .key("about")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(name.to_owned()).key("title").font(font::UI).color(theme.text).truncate())
        .child(whose)
        .children(kept);
    row()
        .key(part.path.clone())
        .w_full()
        .pl(10.0 + INDENT)
        .pr(14.0)
        .py(6.0)
        .gap(12.0)
        .center_y()
        .child(
            row()
                .key("what")
                .grow(1.0)
                .min_w(0.0)
                .gap(8.0)
                .center_y()
                .child(check.key("choose"))
                .child(about),
        )
        .children(storage.deleting.contains(&part.path).then(|| working(look, theme.muted)))
        .children(wide.then(|| share(theme, part.bytes, largest)))
        .child(
            row()
                .key("size")
                .w(64.0)
                .child(spacer())
                .child(text(bytes(part.bytes, texts)).font(font::UI).color(theme.text)),
        )
        .child(row().key("used").w(56.0).child(spacer()).children(used.map(small)))
}

/// Whose commands built there, those first that still go on, and all of them if there are more than have room.
fn builders(app: &App, threads: &[ThreadId], texts: &Texts) -> (String, Option<String>) {
    const ROOM: usize = 3;
    let mut threads: Vec<_> = threads.iter().filter_map(|it| app.state.threads.get(it)).collect();
    threads.sort_by_key(|it| it.state != ThreadState::Active);
    let mut names: Vec<_> = threads
        .into_iter()
        .map(|it| {
            let title = if it.title.is_empty() { texts.new_thread } else { &it.title };
            match it.state {
                ThreadState::Active => title.to_owned(),
                ThreadState::Settled => format!("{title} ({})", texts.settled),
                ThreadState::Archived => format!("{title} ({})", texts.archived),
            }
        })
        .collect();
    if names.is_empty() {
        return (texts.built_by_nobody.to_owned(), None);
    }
    let all = (names.len() > ROOM).then(|| names.join("\n"));
    if all.is_some() {
        let more = texts.and_more.replace("{}", &(names.len() - ROOM).to_string());
        names.truncate(ROOM);
        names.push(more);
    }
    (texts.built_by.replace("{}", &names.join(", ")), all)
}

fn whole(app: &App, folder: &BuildFolder, largest: u64, wide: bool, look: &Look) -> El {
    let (theme, texts, storage) = (&look.theme, look.texts, &app.storage);
    let (name, state) = about(app, (folder.project, &folder.owner, &folder.threads), texts);
    let deleting = storage.deleting.contains(&folder.path);
    let free = folder.kept.is_none() && !deleting;
    let path = folder.path.clone();
    let chosen = storage.chosen.contains(&folder.path);
    let some = !chosen && folder.parts.iter().any(|it| storage.chosen.contains(&it.path));
    let check = Checkbox::new(chosen && free)
        .indeterminate(some)
        .label(name.clone())
        .hide_label()
        .disabled(!free)
        .on_toggle(move |app: &mut App| app.storage.choose(&path))
        .build(&theme.kit)
        .size(size::TARGET, size::TARGET)
        .center();
    let small = |said: String| text(said).font(font::SMALL).color(theme.muted);
    let used = folder.used.map(|it| overview::span(it, app.now, texts).unwrap_or_else(|| texts.now.into()));
    let kept = folder
        .kept
        .as_ref()
        .map(|it| small(format!("{}: {}", texts.stays, said(it, texts))).key("kept").wrap());
    let changed = folder.changed.then(|| small(texts.packages_changed.into()).key("changed").wrap());
    row()
        .key(folder.path.clone())
        .w_full()
        .min_h(56.0)
        .pl(10.0)
        .pr(14.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .child(
            // The box stays where it was; what takes the pointer has grown around it.
            row().key("what").grow(1.0).min_w(0.0).gap(8.0).center_y().child(check.key("choose")).child(
                col()
                    .key("about")
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(
                        row()
                            .key("name")
                            .w_full()
                            .gap(8.0)
                            .center_y()
                            .child(
                                text(name).key("title").font(font::UI).color(theme.text).truncate().shrink(),
                            )
                            .children(state.map(|it| small(it.into()).key("state"))),
                    )
                    .child(small(folder.path.clone()).key("path").truncate())
                    .children(changed)
                    .children(kept),
            ),
        )
        .children(deleting.then(|| working(look, theme.muted)))
        .children(wide.then(|| share(theme, folder.bytes, largest)))
        .child(
            row()
                .key("size")
                .w(64.0)
                .child(spacer())
                .child(text(bytes(folder.bytes, texts)).font(font::UI).color(theme.text)),
        )
        .child(row().key("used").w(56.0).child(spacer()).children(used.map(small)))
}

/// Whose folder it is, and in which state that is.
fn about(
    app: &App,
    (project, owner, threads): (Option<ProjectId>, &str, &[ThreadId]),
    texts: &'static Texts,
) -> (String, Option<&'static str>) {
    let project = project.and_then(|it| app.state.projects.get(&it));
    if let Some(project) = project.filter(|it| it.root == owner) {
        return (project.name.clone(), Some(texts.project_folder));
    }
    let threads: Vec<_> = threads.iter().filter_map(|it| app.state.threads.get(it)).collect();
    let Some(thread) = threads.iter().find(|it| it.state == ThreadState::Active).or(threads.first()) else {
        return (texts.left_over.into(), None);
    };
    let state = match thread.state {
        ThreadState::Active => None,
        ThreadState::Settled => Some(texts.settled),
        ThreadState::Archived => Some(texts.archived),
    };
    let title = if thread.title.is_empty() { texts.new_thread } else { &thread.title };
    (title.to_owned(), state)
}

/// Deleted files do not come back, so this is asked first.
pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    if !app.storage.asking {
        return;
    }
    let (theme, texts) = (&look.theme, look.texts);
    let lines = app.storage.picked().into_iter().enumerate().map(|(index, it)| {
        row()
            .key(index.to_string())
            .w_full()
            .gap(8.0)
            .child(text(it.0.to_owned()).font(font::SMALL).color(theme.text).truncate().shrink())
            .child(spacer())
            .child(text(bytes(it.1, texts)).font(font::SMALL).color(theme.muted))
    });
    Confirm {
        key: "delete-builds",
        title: texts.delete_builds,
        why: texts.builds_lost,
        lines: lines.collect(),
        cancel: (texts.cancel, |app: &mut App| app.storage.asking = false),
        act: Some((texts.delete, App::delete_chosen)),
        harmless: true,
    }
    .show(look, layer);
}

/// As the system's file manager says it: `850 MB` or `2,1 GB`.
pub fn bytes(count: u64, texts: &Texts) -> String {
    if count < 999_500_000 {
        return format!("{} MB", (count + 500_000) / 1_000_000);
    }
    let point = texts.decimal_point;
    if count >= 999_500_000_000 {
        let hundredths = (count + 5_000_000_000) / 10_000_000_000;
        return format!("{}{point}{:02} TB", hundredths / 100, hundredths % 100);
    }
    let tenths = (count + 50_000_000) / 100_000_000;
    match tenths {
        0..1000 => format!("{}{point}{} GB", tenths / 10, tenths % 10),
        _ => format!("{} GB", (tenths + 5) / 10),
    }
}

/// The same for memory, whose GB have 1024 MB, as everywhere where its size is chosen.
pub fn memory(count: u64, texts: &Texts) -> String {
    bytes((u128::from(count) * 1_000_000_000 / (1 << 30)) as u64, texts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_said_in_short() {
        assert_eq!(memory(16 << 30, Texts::of(None)), "16.0 GB");
        let german = Texts::of(Some("de"));
        let cases =
            [(0, "0 MB"), (850_000_000, "850 MB"), (999_600_000, "1,0 GB"), (2_140_000_000, "2,1 GB")];
        for (count, said) in cases.into_iter().chain([
            (99_960_000_000, "100 GB"),
            (142_000_000_000, "142 GB"),
            (1_432_000_000_000, "1,43 TB"),
        ]) {
            assert_eq!(bytes(count, german), said);
        }
    }
}
