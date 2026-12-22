//! The settings page about build folders: what takes space, and deleting what is not needed.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crucible_kit::{Look, Texts, button, icon_button, working};
use crucible_proto::{
    BuildFolder, Failure, Measured, OwnData, ProjectId, SavedStates, Terms, ThreadId, ThreadState, Tidied,
    Time, Worktree,
};
use crucible_theme::{font, icons, size};
use rune::{El, Tx, col, el, row, spacer, text};
use rune_kit::{Checkbox, SegmentedControl, Select, SelectOption, SelectState, Switch};

use crate::app::App;
use crate::confirm::Confirm;
use crate::overview;
use crate::reason::said;
use crate::settings::{self, Page, setting};
use crate::worktree::Tree;

/// How often to ask what the daemon has measured on its own.
const PACE: Time = 60 * 60 * 1000;
const GIGABYTE: u64 = 1_000_000_000;
/// Below or above how many gigabytes the app says something. Zero is never.
const LIMITS: [u64; 4] = [25, 50, 100, 0];
/// After how many days something is tidied up. Zero is never.
const CLEAN: [u32; 4] = [1, 3, 14, 0];
const FORGET: [u32; 4] = [7, 30, 90, 0];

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
    pub measured: Option<Time>,
    /// How many bytes are free on the fullest drive.
    pub free: Option<u64>,
    /// What the daemon deleted on its own, or why it did not.
    pub tidied: Vec<Tidied>,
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

    /// Nothing that is hidden right now, because nobody sees that it would be deleted too.
    pub fn picked(&self) -> impl Iterator<Item = &BuildFolder> {
        self.shown().into_iter().filter(|it| self.chosen.contains(&it.path))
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
        match result {
            Ok(found) => self.show_storage(found),
            Err(problem) => self.problem = Some(problem),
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
        self.storage.states = found.states;
    }

    /// What the user should know about, if anything. A full drive matters more than a large project.
    pub fn storage_warning(&self, texts: &Texts) -> Option<String> {
        let limits = self.settings;
        let free = self.storage.free.filter(|it| *it < limits.least_free.saturating_mul(GIGABYTE));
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

    fn choose_folder(&mut self, path: &str) {
        if !self.storage.chosen.remove(path) {
            self.storage.chosen.insert(path.to_owned());
        }
    }

    fn delete_chosen(&mut self) {
        self.storage.asking = false;
        let Some(link) = &self.link else { return };
        let picked: Vec<_> = self.storage.picked().map(|it| it.path.clone()).collect();
        for path in picked {
            self.storage.chosen.remove(&path);
            link.clean_storage(path.clone());
            self.storage.deleting.insert(path);
        }
    }

    pub fn storage_cleaned(&mut self, path: &str, result: Result<(), Failure>) {
        self.storage.deleting.remove(path);
        let Some(folders) = &mut self.storage.folders else { return };
        match result {
            Ok(()) => {
                if let (Some(free), Some(gone)) =
                    (&mut self.storage.free, folders.iter().find(|it| it.path == path))
                {
                    *free = free.saturating_add(gone.bytes);
                }
                for tree in &mut self.storage.worktrees {
                    let inside = folders.iter().filter(|it| it.path == path && it.owner == tree.path);
                    tree.bytes = tree.bytes.saturating_sub(inside.map(|it| it.bytes).sum());
                }
                folders.retain(|it| it.path != path);
            }
            Err(reason) => {
                if let Some(folder) = folders.iter_mut().find(|it| it.path == path) {
                    folder.kept = Some(reason);
                }
            }
        }
    }
}

pub fn page(app: &App, look: &Look, width: f32, layer: &mut Vec<El>) -> Vec<El> {
    let (theme, texts, storage) = (&look.theme, look.texts, &app.storage);
    let note = |said: String| text(said).font(font::UI).color(theme.muted).wrap();
    // What can be set does not depend on what is found.
    let Some(folders) = &storage.folders else {
        let wait = row().key("wait").pb(24.0).gap(8.0).center_y().child(working(look, theme.muted));
        let mut page = vec![wait.child(note(texts.measuring.into()).shrink())];
        page.extend(settings::branches(app, look, layer));
        page.extend(rules(app, look));
        return page;
    };
    let shown = storage.shown();
    let total: u64 = shown.iter().map(|it| it.bytes).sum();
    let when = storage.measured.and_then(|it| overview::span(it, app.now));
    let when = when.map_or(texts.just_measured.to_owned(), |it| format!("{} {it}", texts.measured_before));
    let again = button(look, texts.measure, false, !storage.measuring, App::measure_storage).key("measure");
    let picked: u64 = storage.picked().map(|it| it.bytes).sum();
    let delete = button(look, texts.delete, true, picked > 0, |app: &mut App| app.storage.asking = true);
    let head = row()
        .key("head")
        .w_full()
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
    let mut page = vec![note(texts.builds_detail.into()).key("detail").pb(16.0), head];
    if folders.is_empty() {
        page.push(note(texts.no_builds.into()).key("none"));
    } else {
        page.push(sorting(app, look, layer));
    }
    let largest = shown.iter().map(|it| it.bytes).max().unwrap_or(1).max(1);
    if !shown.is_empty() {
        let lines = shown.into_iter().map(|it| line(app, it, largest, width >= WIDE_LINES, look)).collect();
        page.push(settings::group(look, "builds", None, lines));
    }
    page.extend(worktrees(app, look));
    page.extend(settings::branches(app, look, layer));
    page.extend(rules(app, look));
    page
}

/// When to warn, what to tidy up, and what Crucible itself takes.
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
    page.extend(tidying(app, look));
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
    let (texts, storage) = (look.texts, &app.storage);
    let mut options = vec![SelectOption::new(ALL, texts.all_projects)];
    options.extend(
        overview::projects(app).into_iter().map(|it| SelectOption::new(it.id.to_string(), it.name.clone())),
    );
    let chosen = storage.only.map_or(ALL.to_owned(), |it| it.to_string());
    let project = Select::options("only", options)
        .label(texts.projects)
        .current(Some(&chosen))
        .open_state(&storage.projects, |app: &mut App| &mut app.storage.projects)
        .on_choose(|app: &mut App, id, _| {
            app.storage.only = app.state.projects.keys().copied().find(|it| it.to_string() == id);
        })
        .build(&look.theme.kit, layer);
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
        .px(14.0)
        .pb(8.0)
        .gap(2.0)
        .child(text(texts.worktrees).font(font::SMALL_MEDIUM).color(theme.muted))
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
        let used = it.used.map(|it| overview::span(it, app.now).unwrap_or_else(|| texts.now.into()));
        let used = used.map(|it| text(it).font(font::SMALL).color(theme.muted));
        settings::line(look, &name, Some(&it.path))
            .key(it.path.clone())
            .child(text(bytes(it.bytes, texts)).key("size").font(font::UI).color(theme.text))
            .child(row().key("used").w(56.0).child(spacer()).children(used))
            .child(row().key("action").size(size::ROW, size::ROW).center().children(action))
    });
    vec![heading, settings::group(look, "trees", None, lines.collect())]
}

/// What the daemon does on its own. It knows the same for every window.
fn tidying(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts, terms) = (&look.theme, look.texts, app.state.terms);
    let days = |key: &str,
                name: &str,
                detail: &str,
                choices: [u32; 4],
                now: u32,
                choose: fn(&mut App, usize, &mut Tx)| {
        let names = choices.map(|it| if it == 0 { texts.never.into() } else { (texts.days)(it as usize) });
        let names = names.each_ref().map(String::as_str);
        setting(
            look,
            key,
            name,
            Some(detail),
            &names,
            (choices.iter().position(|it| *it == now), None),
            choose,
        )
    };
    let states = app.storage.states;
    let forget = match states.oldest.filter(|_| states.count > 0) {
        Some(oldest) => {
            let age = overview::span(oldest, app.now).unwrap_or_else(|| texts.now.into());
            let kept = if states.kept > 0 {
                format!(" {}.", (texts.kept_states)(states.kept))
            } else {
                String::new()
            };
            let mut count = (texts.states)(states.count);
            if states.bytes > 0 {
                count = format!("{count} ({} {})", texts.about, bytes(states.bytes, texts));
            }
            format!("{} {count}, {} {age}.{kept}", texts.forget_detail, texts.oldest_state)
        }
        None => texts.forget_detail.to_owned(),
    };
    let mut rows = vec![
        days("forget", texts.forget_after, &forget, FORGET, terms.forget, |app, choice, _| {
            app.set_terms(Terms { forget: FORGET[choice.min(FORGET.len() - 1)], ..app.state.terms });
        }),
        days("clean", texts.clean_after, texts.clean_detail, CLEAN, terms.clean, |app, choice, _| {
            app.set_terms(Terms { clean: CLEAN[choice.min(CLEAN.len() - 1)], ..app.state.terms });
        }),
    ];
    if terms.clean > 0 {
        let switch = Switch::new(terms.worktrees)
            .key("switch")
            .label(texts.leave_worktrees)
            .hide_label()
            .on_toggle(move |app: &mut App| app.set_terms(Terms { worktrees: !terms.worktrees, ..terms }))
            .build(&theme.kit)
            .min_h(size::TARGET)
            .center_y();
        let line = settings::line(look, texts.leave_worktrees, Some(texts.leave_detail));
        rows.push(line.key("leave-worktrees").child(switch));
    }
    let projects = overview::projects(app).into_iter().filter(|_| terms.clean > 0);
    rows.extend(projects.map(|project| {
        let (id, cleans) = (project.id, !project.keep_builds);
        let switch = Switch::new(cleans)
            .key("switch")
            .label(format!("{}: {}", project.name, texts.clean_project))
            .hide_label()
            .on_toggle(move |app: &mut App| app.keep_builds(id, cleans))
            .build(&theme.kit)
            .min_h(size::TARGET)
            .center_y();
        settings::line(look, &project.name, Some(texts.clean_project)).key(id.to_string()).child(switch)
    }));
    let mut groups = vec![settings::group(look, "tidying", Some(texts.tidying), rows)];
    let tidied: Vec<El> = (app.storage.tidied.iter().enumerate().map(|(index, it)| {
        let what = match &it.kept {
            Some(kept) => format!("{}: {}", texts.stays, said(kept, texts)),
            None => format!("{}: {}", texts.deleted, bytes(it.bytes, texts)),
        };
        let when = overview::span(it.at, app.now).unwrap_or_else(|| texts.now.into());
        settings::line(look, &it.path, Some(&what))
            .key(format!("tidied-{index}"))
            .child(text(when).key("when").font(font::SMALL).color(theme.muted))
    }))
    .collect();
    if !tidied.is_empty() {
        groups.push(settings::group(look, "tidied", Some(texts.tidied), tidied));
    }
    groups
}

/// From how wide a page on the lines of folders also have a bar of their size. Below, the names keep that room.
const WIDE_LINES: f32 = 600.0;

fn line(app: &App, folder: &BuildFolder, largest: u64, wide: bool, look: &Look) -> El {
    let (theme, texts, storage) = (&look.theme, look.texts, &app.storage);
    let (name, state) = about(app, (folder.project, &folder.owner, &folder.threads), texts);
    let deleting = storage.deleting.contains(&folder.path);
    let free = folder.kept.is_none() && !deleting;
    let path = folder.path.clone();
    let check = Checkbox::new(storage.chosen.contains(&folder.path) && free)
        .label(name.clone())
        .hide_label()
        .disabled(!free)
        .on_toggle(move |app: &mut App| app.choose_folder(&path))
        .build(&theme.kit)
        .size(size::TARGET, size::TARGET)
        .center();
    let small = |said: String| text(said).font(font::SMALL).color(theme.muted);
    let share = (folder.bytes as f32 / largest as f32).clamp(0.01, 1.0);
    let part = |share: f32| el().h(4.0).grow(share);
    let bar = row()
        .key("bar")
        .w(96.0)
        .h(4.0)
        .radius(2.0)
        .fill(theme.raised)
        .child(part(share).key("used").radius(2.0).fill(theme.muted))
        .child(part(1.0 - share).key("free"))
        .a11y_hidden();
    let used = folder.used.map(|it| overview::span(it, app.now).unwrap_or_else(|| texts.now.into()));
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
        .children(wide.then_some(bar))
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
    let lines = app.storage.picked().enumerate().map(|(index, it)| {
        row()
            .key(index.to_string())
            .w_full()
            .gap(8.0)
            .child(text(it.path.clone()).font(font::SMALL).color(theme.text).truncate().shrink())
            .child(spacer())
            .child(text(bytes(it.bytes, texts)).font(font::SMALL).color(theme.muted))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_said_in_short() {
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
