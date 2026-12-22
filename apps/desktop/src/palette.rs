//! One list for every thread and everything the window can do, searched by typing.

use crucible_kit::{Look, Texts, keycaps};
use crucible_proto::{ProjectId, ThreadId, ThreadState};
use crucible_theme::{font, icons, size};
use rune::{El, Icon, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{Dialog, TextInput};

use crate::app::App;
use crate::emblem::emblem;
use crate::making::Kind;
use crate::overview::{self, Grouping, Only};
use crate::picker::{efforts_of, title};
use crate::project::Listed;
use crate::settings::Page;
use crate::shortcuts::Shortcut;
use crate::sidebar::pick_project;
use crate::tabs;
use crate::usage::{Cause, Topic};

const WIDTH: f32 = 560.0;
const HEIGHT: f32 = 400.0;
const SEARCH: &str = "palette-search";
/// How many threads are offered before anything is typed.
const RECENT: usize = 6;

/// The open palette.
#[derive(Default)]
pub struct Palette {
    pub search: TextEdit,
    pub tab: Tab,
    /// The line the arrow keys are on, and what was searched for then. Another search starts at the top.
    line: usize,
    searched: String,
}

impl Palette {
    fn at(&self) -> usize {
        if self.searched == self.search.text { self.line } else { 0 }
    }
}

/// What the list is limited to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Tab {
    #[default]
    All,
    Threads,
    Projects,
    Pulls,
    Actions,
}

impl Tab {
    const ALL: [Self; 5] = [Self::All, Self::Threads, Self::Projects, Self::Pulls, Self::Actions];

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::All => texts.everything,
            Self::Threads => texts.threads,
            Self::Projects => texts.projects,
            Self::Pulls => texts.pull_requests,
            Self::Actions => texts.actions,
        }
    }

    /// The next one, or the one before, around the ends.
    fn beside(self, back: bool) -> Self {
        let at = Self::ALL.iter().position(|it| *it == self).unwrap_or(0);
        Self::ALL[(at + if back { Self::ALL.len() - 1 } else { 1 }) % Self::ALL.len()]
    }

    fn has(self, entry: Entry) -> bool {
        self == Self::All || self == entry.tab()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Entry {
    Thread(ThreadId),
    Place(ProjectId),
    /// One that waits in the project, by its number.
    Pull(u64),
    /// One of the project's, by its place.
    Project(usize),
    /// Limits the list to one of the accounts, by its place.
    Agent(usize),
    Action(Action),
}

impl Entry {
    fn tab(self) -> Tab {
        match self {
            Self::Thread(_) => Tab::Threads,
            Self::Place(_) => Tab::Projects,
            Self::Pull(_) => Tab::Pulls,
            Self::Project(_) | Self::Agent(_) | Self::Action(_) => Tab::Actions,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    CopyAnswer,
    /// The files from before the last message stay for good, or no longer.
    KeepFiles,
    CopyThread,
    Find,
    Rename,
    Model,
    Effort,
    NewThread,
    AddProject,
    CloneProject,
    CreateProject,
    ToggleSidebar,
    ToggleReview,
    ToggleTerminal,
    ToggleFiles,
    FindContents,
    Settings,
    Stop,
    Pin,
    Settle,
    SettleRead,
    Pulls,
    Settled,
    Archive,
    Delete,
    /// What reviewers and checks say goes to the agent, or no longer.
    Watch,
    Move,
    HandOver,
    RemoveWorktree,
    OpenPull,
    WritePull,
    List(Listed),
    Sync,
    Inbox,
    Usage,
    /// Told apart by something the page has no choice for.
    UsageBy(Cause),
    Environments,
    Access,
    Local,
    Back,
    Forward,
    Group,
    AllAgents,
}

impl App {
    pub fn toggle_palette(&mut self, tx: &mut Tx) {
        if self.palette.take().is_none() {
            self.picker = None;
            self.palette = Some(Palette::default());
            self.look_at_waiting_pulls();
            tx.focus_when_shown(SEARCH, false);
        }
    }

    fn palette_key(&mut self, key: &KeyEvent, texts: &Texts, tx: &mut Tx) -> bool {
        let Some(palette) = &self.palette else { return false };
        let (line, last) = (palette.at(), entries(self, palette).len().saturating_sub(1));
        match key.key {
            Key::Escape => self.palette = None,
            Key::Up | Key::Down => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                if let Some(palette) = &mut self.palette {
                    palette.line = line;
                    palette.searched = palette.search.text.clone();
                }
                tx.scroll_into_view(line_key(line));
            }
            Key::Enter => self.follow(line, texts, tx),
            Key::Tab => self.limit_palette(palette.tab.beside(key.mods.shift)),
            _ => return false,
        }
        true
    }

    fn limit_palette(&mut self, tab: Tab) {
        if let Some(palette) = &mut self.palette {
            palette.tab = tab;
            palette.line = 0;
        }
    }

    fn follow(&mut self, line: usize, texts: &Texts, tx: &mut Tx) {
        let Some(palette) = self.palette.take() else { return };
        let Some(entry) = entries(self, &palette).get(line).copied() else {
            self.palette = Some(palette);
            return;
        };
        match (entry, self.open) {
            (Entry::Thread(thread), _) => {
                self.go_to(thread);
                self.write(tx);
            }
            (Entry::Place(project), _) => {
                self.new_thread(Some(project));
                self.write(tx);
            }
            (Entry::Pull(number), _) => {
                if let Some(project) = self.project() {
                    self.go_to_pull(project, number);
                }
            }
            (Entry::Project(index), _) => self.run_action(index, tx),
            (Entry::Agent(at), _) => {
                let account = self.accounts.get(at).map(|it| it.id.clone());
                self.sidebar = true;
                self.limit(Only { account, ..self.list.only.clone() });
            }
            (Entry::Action(Action::CopyAnswer), _) => {
                if let Some(answer) = self.chat.answer() {
                    tx.copy(answer);
                }
            }
            (Entry::Action(Action::KeepFiles), _) => {
                if let Some(turn) = self.chat.asked().last() {
                    self.keep_files(*turn);
                }
            }
            (Entry::Action(Action::CopyThread), _) => self.copy_thread(texts, tx),
            (Entry::Action(Action::Find), _) => self.chat.find(tx),
            (Entry::Action(Action::Model), _) => self.pick(tx),
            (Entry::Action(Action::Effort), _) => self.pick_effort(tx),
            (Entry::Action(Action::Rename), Some(thread)) => self.rename_in_sidebar(thread, tx),
            (Entry::Action(Action::NewThread), _) => {
                self.new_thread(None);
                self.write(tx);
            }
            (Entry::Action(Action::AddProject), _) => pick_project(tx),
            (Entry::Action(Action::CloneProject), _) => self.make_project(Kind::Clone, tx),
            (Entry::Action(Action::CreateProject), _) => self.make_project(Kind::Empty, tx),
            (Entry::Action(Action::ToggleSidebar), _) => self.sidebar = !self.sidebar,
            (Entry::Action(Action::ToggleTerminal), _) => self.toggle_terminal(tx),
            (Entry::Action(Action::ToggleReview), _) => self.toggle_tab(tabs::Tab::Changes),
            (Entry::Action(Action::ToggleFiles), _) => self.toggle_tab(tabs::Tab::Files),
            (Entry::Action(Action::FindContents), _) => self.find_contents(tx),
            (Entry::Action(Action::Settings), _) => self.toggle_settings(),
            (Entry::Action(Action::Stop), _) => self.stop(),
            (Entry::Action(Action::Pin), Some(thread)) => self.pin(thread),
            (Entry::Action(Action::Settle), Some(thread)) => self.settle(thread, true),
            (Entry::Action(Action::Archive), Some(thread)) => self.archive(thread),
            (Entry::Action(Action::SettleRead), _) => {
                if let Some(project) = self.project() {
                    self.settle_all(self.read_of(project));
                }
            }
            (Entry::Action(Action::Pulls), _) => self.go_to_pulls(tx),
            (Entry::Action(Action::Settled), _) => self.show_settled(),
            (Entry::Action(Action::Delete), Some(thread)) => self.ask_to_delete(vec![thread]),
            (Entry::Action(Action::Watch), Some(thread)) => self.toggle_watch(thread),
            (Entry::Action(Action::Move), Some(thread)) => self.ask_to_move(thread),
            (Entry::Action(Action::HandOver), Some(thread)) => self.ask_to_hand_over(thread),
            (Entry::Action(Action::RemoveWorktree), Some(thread)) => self.remove_worktree(thread),
            (Entry::Action(Action::WritePull), _) => self.start_pull(tx),
            (Entry::Action(Action::OpenPull), _) => {
                if let Some(pull) = self.shown_pull() {
                    drop(tx.open_url(&pull.url));
                }
            }
            (Entry::Action(Action::List(listed)), _) => {
                self.new_thread(self.in_front());
                self.list_on_page(listed);
            }
            (Entry::Action(Action::Sync), _) => self.sync_project(),
            (Entry::Action(Action::Inbox), _) => self.toggle_inbox(),
            (Entry::Action(Action::Usage), _) => self.show_page(Page::Usage),
            (Entry::Action(Action::UsageBy(cause)), _) => {
                self.spending.cause = cause;
                if self.spending.shown.topic == Topic::Limits {
                    self.show_usage(Topic::Cost);
                }
                self.show_page(Page::Usage);
            }
            (Entry::Action(Action::Environments), _) => self.show_page(Page::Environments),
            (Entry::Action(Action::Access), _) => self.show_page(Page::Access),
            (Entry::Action(Action::Local), _) => self.show_page(Page::Local),
            (Entry::Action(Action::Back), _) => self.go_to_last(),
            (Entry::Action(Action::Forward), _) => self.go_to_next(),
            (Entry::Action(Action::Group), _) => {
                (self.sidebar, self.list.grouping) = (true, other_grouping(self));
            }
            (Entry::Action(Action::AllAgents), _) => {
                self.limit(Only { account: None, ..self.list.only.clone() });
            }
            (Entry::Action(_), None) => {}
        }
    }
}

/// Threads first, then projects, then what can be done now.
fn entries(app: &App, palette: &Palette) -> Vec<Entry> {
    let (search, tab) = (palette.search.text.as_str(), palette.tab);
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let mut threads = overview::found(app, search);
    if words.is_empty() {
        // The open one needs no way to it.
        threads.retain(|it| it.state != ThreadState::Archived && Some(it.id) != app.open);
        threads.sort_by_key(|it| std::cmp::Reverse(it.updated));
        if tab == Tab::All {
            threads.truncate(RECENT);
        }
    }
    let actions = actions(app).into_iter().filter(|it| {
        // Found by its name in either language, whichever one the window speaks.
        [Texts::of(Some("de")), Texts::of(None)].into_iter().any(|texts| {
            let name = describe(*it, app, texts).1.to_lowercase();
            words.iter().all(|word| name.contains(word))
        })
    });
    let own = app.actions().iter().enumerate().filter(|(_, it)| {
        let name = it.name.to_lowercase();
        words.iter().all(|word| name.contains(word))
    });
    let own = own.map(|(index, _)| Entry::Project(index));
    let places = overview::offered(app).into_iter().filter(|it| {
        let name = it.name.to_lowercase();
        words.iter().all(|word| name.contains(word))
    });
    let places = places.map(|it| Entry::Place(it.id));
    // Those of the project in sight, found by title or number.
    let pulls = app.waiting_pulls().iter().filter(|it| {
        let name = format!("{} #{}", it.title.to_lowercase(), it.number);
        words.iter().all(|word| name.contains(word))
    });
    let pulls = pulls.map(|it| Entry::Pull(it.number));
    let agents = app.accounts.iter().enumerate().filter(|(_, it)| {
        let only = &app.list.only.account;
        let other = app.accounts.len() > 1 && only.as_ref() != Some(&it.id);
        other
            && [Texts::of(Some("de")), Texts::of(None)].into_iter().any(|texts| {
                let name = texts.only_agent.replace("{}", &it.name).to_lowercase();
                words.iter().all(|word| name.contains(word))
            })
    });
    let agents = agents.map(|(at, _)| Entry::Agent(at));
    let found = threads.iter().map(|it| Entry::Thread(it.id)).chain(places).chain(pulls).chain(own);
    found.chain(actions.map(Entry::Action)).chain(agents).filter(|it| tab.has(*it)).collect()
}

fn actions(app: &App) -> Vec<Action> {
    let mut actions = vec![Action::NewThread];
    if let Some(thread) = app.thread() {
        if app.chat.answer().is_some() {
            actions.push(Action::CopyAnswer);
        }
        if !app.chat.items().is_empty() {
            actions.extend([Action::Find, Action::CopyThread]);
        }
        if app.shows_changes() && !app.chat.asked().is_empty() {
            actions.push(Action::KeepFiles);
        }
        actions.push(Action::Rename);
        // A working thread can only be stopped, not put away.
        if app.state.active_turn(thread.id).is_some() {
            actions.extend([Action::Stop, Action::Pin]);
        } else {
            actions.push(Action::Pin);
            if thread.state == ThreadState::Active {
                actions.push(Action::Settle);
            }
            actions.push(Action::Archive);
            if app.can_move_thread(thread.id) {
                actions.push(Action::Move);
            }
            if app.can_hand_over(thread.id) {
                actions.push(Action::HandOver);
            }
            if app.can_remove_worktree(thread.id) {
                actions.push(Action::RemoveWorktree);
            }
        }
        actions.push(Action::Delete);
        // Only a branch of a project can have a pull request.
        if thread.project.is_some() {
            actions.push(Action::Watch);
        }
        if app.shown_pull().is_some() {
            actions.push(Action::OpenPull);
        }
        if app.can_open_pull() {
            actions.push(Action::WritePull);
        }
        actions.extend([
            Action::ToggleReview,
            Action::ToggleFiles,
            Action::FindContents,
            Action::ToggleTerminal,
        ]);
    }
    if app.account().is_some_and(|it| !it.models.is_empty()) {
        actions.push(Action::Model);
    }
    if !efforts_of(app).is_empty() {
        actions.push(Action::Effort);
    }
    let read = app.project().is_some_and(|it| !app.read_of(it).is_empty());
    actions.extend(read.then_some(Action::SettleRead));
    actions.extend(app.can_go_to_last().then_some(Action::Back));
    actions.extend(app.can_go_to_next().then_some(Action::Forward));
    actions.extend(app.list.only.account.is_some().then_some(Action::AllAgents));
    if app.in_front().is_some() {
        let lists =
            [Listed::Issues, Listed::History, Listed::Names, Listed::Releases, Listed::Runs, Listed::Actions];
        actions.extend(lists.map(Action::List));
    }
    actions.extend(app.can_sync().then_some(Action::Sync));
    actions.extend([
        Action::Pulls,
        Action::Settled,
        Action::Inbox,
        Action::Usage,
        Action::UsageBy(Cause::Effort),
        Action::UsageBy(Cause::Project),
        Action::UsageBy(Cause::Thread),
        Action::Environments,
        Action::Access,
        Action::Local,
        Action::Group,
        Action::AddProject,
        Action::CloneProject,
        Action::CreateProject,
        Action::ToggleSidebar,
        Action::Settings,
    ]);
    actions
}

fn other_grouping(app: &App) -> Grouping {
    if app.list.grouping == Grouping::Project { Grouping::Flat } else { Grouping::Project }
}

fn describe(action: Action, app: &App, texts: &Texts) -> (&'static Icon, &'static str) {
    match action {
        Action::NewThread => (&icons::EDIT, texts.new_thread),
        Action::Pulls => (&icons::GIT_PULL_REQUEST, texts.pull_requests),
        Action::List(Listed::Issues) => (&icons::CIRCLE_DOT, texts.issues),
        Action::List(Listed::History) => (&icons::GIT_COMMIT_HORIZONTAL, texts.history),
        Action::List(Listed::Names) => (&icons::TAG, texts.names),
        Action::List(Listed::Releases) => (&icons::PACKAGE, texts.releases),
        Action::List(Listed::Runs) => (&icons::WORKFLOW, texts.runs),
        Action::List(Listed::Actions) => (&icons::PLAY, texts.actions),
        // Nobody else has the branch yet.
        Action::Sync if app.sync.tracking.as_ref().is_some_and(|it| it.upstream.is_none()) => {
            (&icons::REFRESH, texts.sync_publish)
        }
        Action::Sync => (&icons::REFRESH, texts.sync),
        Action::Inbox => (&icons::INBOX, texts.inbox),
        Action::Usage => (&icons::CHART_BAR, texts.usage),
        Action::UsageBy(Cause::Effort) => (&icons::CHART_BAR, texts.usage_by_effort),
        Action::UsageBy(Cause::Project) => (&icons::CHART_BAR, texts.usage_by_project),
        Action::UsageBy(_) => (&icons::CHART_BAR, texts.usage_by_thread),
        Action::Environments => (&icons::SERVER, texts.environments),
        Action::Access => (&icons::SHIELD_CHECK, texts.remote_access),
        Action::Local => (&icons::CPU, texts.local_models),
        Action::Back => (&icons::ARROW_LEFT, texts.go_back),
        Action::Forward => (&icons::ARROW_RIGHT, texts.go_forward),
        Action::Group if other_grouping(app) == Grouping::Flat => (&icons::LIST_FILTER, texts.ungroup),
        Action::Group => (&icons::LIST_FILTER, texts.group_by_project),
        Action::AllAgents => (&icons::ROBOT, texts.all_agents),
        Action::WritePull => (&icons::GIT_PULL_REQUEST, texts.write_pull),
        Action::OpenPull => (&icons::GIT_PULL_REQUEST, texts.open_pull),
        Action::CopyAnswer => (&icons::COPY, texts.copy_answer),
        Action::KeepFiles => {
            let kept = app.chat.asked().last().is_some_and(|it| app.is_kept(*it));
            (&icons::PIN, if kept { texts.forget_files } else { texts.keep_files })
        }
        Action::CopyThread => (&icons::MESSAGE, texts.copy_thread),
        Action::Find => (&icons::SEARCH, texts.find_in_thread),
        Action::Rename => (&icons::PENCIL, texts.rename_thread),
        Action::Model => (&icons::ROBOT, texts.change_model),
        Action::Effort => (&icons::BRAIN, texts.change_effort),
        Action::AddProject => (&icons::FOLDER_PLUS, texts.add_project),
        Action::CloneProject => (&icons::GIT_BRANCH, texts.clone_project),
        Action::CreateProject => (&icons::FOLDER_PLUS, texts.create_project),
        Action::ToggleTerminal => (&icons::TERMINAL_2, texts.toggle_terminal),
        Action::ToggleFiles => (&icons::FILE_TEXT, texts.toggle_files),
        Action::FindContents => (&icons::SEARCH, texts.find_contents),
        Action::ToggleReview => (&icons::LAYOUT_SIDEBAR_RIGHT, texts.toggle_changes),
        Action::ToggleSidebar => (&icons::LAYOUT_SIDEBAR, texts.toggle_sidebar),
        Action::Settings => (&icons::SETTINGS, texts.settings),
        Action::Stop => (&icons::PLAYER_STOP_FILLED, texts.stop),
        Action::Pin if app.thread().is_some_and(|it| it.pinned) => (&icons::PIN, texts.unpin_thread),
        Action::Pin => (&icons::PIN, texts.pin_thread),
        Action::Settle => (&icons::CHECK, texts.settle),
        Action::SettleRead => (&icons::CHECK_CHECK, texts.settle_read),
        Action::Settled => (&icons::HISTORY, texts.settled_threads),
        Action::Archive => (&icons::ARCHIVE, texts.archive_thread),
        Action::Delete => (&icons::TRASH, texts.delete_thread),
        Action::Watch if app.open.is_some_and(|it| app.watches(it)) => (&icons::EYE_OFF, texts.unwatch_pull),
        Action::Watch => (&icons::EYE, texts.watch_pull),
        Action::Move => (&icons::ARROWS_EXCHANGE, texts.move_thread),
        Action::HandOver => (&icons::SERVER, texts.hand_over_thread),
        Action::RemoveWorktree => (&icons::FOLDER, texts.worktree_remove),
    }
}

fn shortcut(action: Action) -> Option<Shortcut> {
    Some(match action {
        Action::NewThread => Shortcut::NewThread,
        Action::Settle => Shortcut::Settle,
        Action::ToggleSidebar => Shortcut::Sidebar,
        Action::ToggleReview => Shortcut::Changes,
        Action::ToggleTerminal => Shortcut::Terminal,
        Action::ToggleFiles => Shortcut::Files,
        Action::FindContents => Shortcut::FindContents,
        Action::Settings => Shortcut::Settings,
        _ => return None,
    })
}

fn line_key(line: usize) -> String {
    format!("entry-{line}")
}

pub fn palette(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(palette) = &app.palette else { return };
    Dialog::new("palette", look.texts.palette)
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .header(false)
        .body_padded(false)
        .body_scrollable(false)
        .width(WIDTH)
        .height(HEIGHT)
        .on_close(|app: &mut App| app.palette = None)
        .child(body(app, palette, look))
        .build(&look.theme.kit, layer);
}

fn body(app: &App, palette: &Palette, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let field = TextInput::new(&palette.search)
        .plain()
        .label(texts.palette)
        .placeholder(texts.palette)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.palette {
            Some(palette) => &mut palette.search,
            None => &mut app.list.search,
        })
        .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| app.palette_key(key, texts, tx))
        .build(&theme.kit)
        .key(SEARCH);
    let search = row()
        .key("search")
        .w_full()
        .h(size::HEADER)
        .pl(14.0)
        .center_y()
        .child(icon(&icons::SEARCH, size::ICON).color(theme.muted).a11y_hidden())
        .child(row().key("text").grow(1.0).min_w(0.0).child(field));

    let tabs =
        row().key("tabs").w_full().px(10.0).pb(6.0).gap(4.0).role("tablist").children(Tab::ALL.map(|it| {
            let (name, shown) = (it.name(texts), palette.tab == it);
            let pill = row()
                .key(format!("{it:?}"))
                .h(26.0)
                .px(10.0)
                .center_y()
                .radius(13.0)
                .cursor(rune::Cursor::Pointer)
                .role("tab")
                .label(name)
                .a11y_selected(shown)
                .child(text(name).font(font::SMALL_MEDIUM).color(if shown {
                    theme.text
                } else {
                    theme.muted
                }))
                .on_press(move |app: &mut App| app.limit_palette(it));
            if shown { crucible_kit::raised(look, pill) } else { pill.hover_fill(theme.pointed) }
        }));

    let entries = entries(app, palette);
    let mut lines = Vec::new();
    let mut above = None;
    for (line, entry) in entries.iter().enumerate() {
        // A single kind needs no name above it.
        if palette.tab == Tab::All && above.replace(entry.tab()) != Some(entry.tab()) {
            lines.push(title(entry.tab().name(texts), look).key(format!("{:?}", entry.tab())));
        }
        lines.extend(self::line(app, *entry, palette.at() == line, look).map(|it| {
            it.key(line_key(line)).on_press(move |app: &mut App, tx: &mut Tx| app.follow(line, texts, tx))
        }));
    }
    if entries.is_empty() {
        lines.push(title(texts.nothing_found, look).key("nothing"));
    }
    let list = col()
        .key("entries")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(6.0)
        .gap(1.0)
        .scroll(ScrollSpec::default())
        .children(lines);
    // A low window leaves the dialog less than that. The entries give way.
    col().key("body").w_full().h(HEIGHT).min_h(0.0).shrink().child(search).child(tabs).child(list)
}

fn line(app: &App, entry: Entry, pointed: bool, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let sign = |glyph| icon(glyph, size::ICON).color(theme.muted).a11y_hidden();
    let mut keys = None;
    let only;
    let (sign, name, detail) = match entry {
        Entry::Thread(thread) => {
            let thread = app.state.threads.get(&thread)?;
            let name = if thread.title.is_empty() { look.texts.new_thread } else { &thread.title };
            let project = overview::project(app, thread);
            let sign = project.map_or_else(|| sign(&icons::MESSAGE), |it| emblem(app, it, look, size::ICON));
            (sign, name, project.map(|it| it.name.clone()))
        }
        Entry::Place(project) => {
            let project = app.state.projects.get(&project)?;
            (emblem(app, project, look, size::ICON), project.name.as_str(), None)
        }
        Entry::Pull(number) => {
            let pull = app.waiting_pulls().iter().find(|it| it.number == number)?;
            (sign(&icons::GIT_PULL_REQUEST), pull.title.as_str(), Some(format!("#{number}")))
        }
        Entry::Project(index) => {
            let action = app.actions().get(index)?;
            (sign(&icons::TERMINAL_2), action.name.as_str(), Some(action.command.clone()))
        }
        Entry::Agent(at) => {
            only = look.texts.only_agent.replace("{}", &app.accounts.get(at)?.name);
            (sign(&icons::ROBOT), only.as_str(), None)
        }
        Entry::Action(action) => {
            let (glyph, name) = describe(action, app, look.texts);
            keys = shortcut(action).and_then(|it| app.shortcuts.keycaps(it, look.texts));
            (sign(glyph), name, None)
        }
    };
    let line =
        row()
            .w_full()
            .h(size::ROW)
            .px(8.0)
            .gap(10.0)
            .center_y()
            .radius(6.0)
            .hover(theme.pointed)
            .cursor(rune::Cursor::Pointer)
            .role("option")
            .label(name)
            .a11y_selected(pointed)
            .child(sign)
            .child(text(name.to_owned()).key("name").font(font::UI).color(theme.text).truncate().shrink())
            .child(spacer())
            .children(detail.map(|it| {
                text(it).key("detail").font(font::SMALL).color(theme.on_pointed).truncate().shrink()
            }))
            .children(keys.map(|it| keycaps(look, &it).key("keys")));
    Some(if pointed { line.fill(theme.pointed) } else { line })
}
