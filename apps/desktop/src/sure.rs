//! What asks before something goes out of the way, each as far as the user wants to be asked.

use crucible_kit::Look;
use crucible_proto::{Command, ProjectId, TerminalId, Thread, ThreadId, ThreadState};
use crucible_theme::font;
use rune::{El, text};
use serde::{Deserialize, Serialize};

use crate::app::{App, Notice};
use crate::confirm::Confirm;
use crate::others::Thing;
use crate::settings::setting;
use crate::tabs::Tab;

/// What the user wants to be asked before.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sure {
    pub unpin: bool,
    pub archive: bool,
    pub delete: bool,
    pub terminal: bool,
}

impl Default for Sure {
    fn default() -> Self {
        Self { unpin: false, archive: false, delete: true, terminal: true }
    }
}

/// What the user is asked right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doubt {
    Unpin(Vec<ThreadId>),
    Archive(Vec<ThreadId>),
    /// They end, and the tabs go with them.
    Terminals(Vec<TerminalId>, Vec<Tab>),
    /// An agent uses a page of them.
    Pages(Vec<Tab>),
    /// What the user has set for it goes with it.
    Project(ProjectId),
}

impl App {
    /// Pins a thread, or unpins it once the user is sure.
    pub fn pin(&mut self, thread: ThreadId) {
        if self.state.threads.get(&thread).is_some_and(|it| it.pinned) {
            self.unpin_all(vec![thread]);
        } else {
            self.turn_pin(thread);
        }
    }

    pub fn unpin_all(&mut self, threads: Vec<ThreadId>) {
        if self.settings.sure.unpin && !threads.is_empty() {
            self.doubt = Some(Doubt::Unpin(threads));
        } else {
            self.unpin(threads);
        }
    }

    fn unpin(&mut self, threads: Vec<ThreadId>) {
        for thread in &threads {
            self.turn_pin(*thread);
        }
        if !threads.is_empty() {
            self.put_away(Notice::Unpinned(threads));
        }
    }

    pub fn archive(&mut self, thread: ThreadId) {
        self.archive_all(vec![thread]);
    }

    pub fn archive_all(&mut self, threads: Vec<ThreadId>) {
        if self.settings.sure.archive && !threads.is_empty() {
            self.doubt = Some(Doubt::Archive(threads));
        } else {
            self.put_in_archive(threads);
        }
    }

    /// One whose program is over has nothing to lose.
    pub fn close_terminal(&mut self, id: TerminalId) {
        self.end_terminals(vec![id], Vec::new());
    }

    pub fn end_terminals(&mut self, ids: Vec<TerminalId>, tabs: Vec<Tab>) {
        let runs = self.terminals.iter().any(|it| ids.contains(&it.id) && !it.ended);
        if runs && self.settings.sure.terminal {
            self.doubt = Some(Doubt::Terminals(ids, tabs));
        } else {
            ids.into_iter().for_each(|it| self.end_terminal(it));
            self.let_go(&tabs);
        }
    }

    /// Whether it can go: the threads in it would have nowhere to be.
    pub fn is_empty(&self, project: ProjectId) -> bool {
        let used = |it: &Thread| it.project == Some(project) && it.state != ThreadState::Archived;
        !self.state.threads.values().any(used)
    }

    /// Another window may have removed it while this one still asks.
    pub fn project_is_gone(&mut self, project: ProjectId) {
        self.doubt.take_if(|it| *it == Doubt::Project(project));
        self.declared.remove(&project);
    }

    /// Takes a project off the list once the user is sure. Nothing in its folder changes.
    pub fn remove_project(&mut self, project: ProjectId) {
        self.doubt = Some(Doubt::Project(project));
    }

    fn sure(&mut self) {
        match self.doubt.take() {
            Some(Doubt::Unpin(threads)) => {
                // One of them may have been unpinned in another window meanwhile.
                let pinned = |it: &ThreadId| self.state.threads.get(it).is_some_and(|it| it.pinned);
                let threads: Vec<_> = threads.into_iter().filter(pinned).collect();
                self.unpin(threads);
            }
            Some(Doubt::Archive(threads)) => self.put_in_archive(threads),
            Some(Doubt::Terminals(ids, tabs)) => {
                ids.into_iter().for_each(|it| self.end_terminal(it));
                self.let_go(&tabs);
            }
            Some(Doubt::Pages(tabs)) => self.end_tabs(tabs),
            Some(Doubt::Project(project)) => self.run(Command::RemoveProject { project }),
            None => {}
        }
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let about = |threads: &[ThreadId], one: &str, more: fn(usize) -> String| match threads {
        [thread] => {
            let title = app.state.threads.get(thread).map_or("", |it| &it.title);
            one.replace("{}", if title.is_empty() { texts.new_thread } else { title })
        }
        _ => more(threads.len()),
    };
    let mut lines = Vec::new();
    let (title, why, act) = match &app.doubt {
        None => return,
        Some(Doubt::Unpin(threads)) => {
            let title = about(threads, texts.unpin_named, texts.unpin_threads);
            (
                title,
                if threads.len() == 1 { texts.unpin_why } else { texts.unpin_all_why }.to_owned(),
                texts.unpin,
            )
        }
        Some(Doubt::Archive(threads)) => {
            let title = about(threads, texts.archive_named, texts.archive_threads);
            (
                title,
                if threads.len() == 1 { texts.archive_why } else { texts.archive_all_why }.to_owned(),
                texts.archive,
            )
        }
        Some(Doubt::Pages(_)) => {
            (texts.close_browser.to_owned(), texts.close_browser_why.to_owned(), texts.close)
        }
        Some(Doubt::Project(project)) => {
            // Another window may have removed it meanwhile.
            let Some(project) = app.state.projects.get(project) else { return };
            let of_several = app.alike(project.id).len() > 1;
            let title = if of_several { texts.remove_checkout_named } else { texts.remove_project_named };
            let why = if of_several { texts.remove_checkout_why } else { texts.remove_project_why };
            let place = app.name_of(&app.home_of(Thing::Project(project.id)));
            let place = (!app.others.all.is_empty()).then_some(place);
            lines.extend(
                [Some(project.root.clone()), place]
                    .into_iter()
                    .flatten()
                    .map(|it| text(it).font(font::SMALL).color(look.theme.t.foreground).wrap()),
            );
            (title.replacen("{}", &project.name, 1), why.to_owned(), texts.remove)
        }
        Some(Doubt::Terminals(ids, _)) => match &ids[..] {
            [id] => {
                let title = texts.close_named.replace("{}", &app.terminal_name(*id, texts));
                (title, texts.close_terminal_why.to_owned(), texts.close)
            }
            _ => {
                let names: Vec<_> =
                    ids.iter().map(|it| texts.quoted.replace("{}", &app.terminal_name(*it, texts))).collect();
                let title = texts.close_terminals.replace("{}", &ids.len().to_string());
                (title, texts.close_terminals_why.replace("{}", &names.join(", ")), texts.close)
            }
        },
    };
    // Nothing is lost by the first two.
    let harmless = matches!(app.doubt, Some(Doubt::Unpin(_) | Doubt::Archive(_)));
    Confirm {
        key: "sure",
        title: &title,
        why: &why,
        lines,
        cancel: (texts.cancel, |app: &mut App| app.doubt = None),
        act: Some((act, App::sure)),
        harmless,
    }
    .show(look, layer);
}

/// What the user wants to be asked before.
pub fn rows(app: &App, look: &Look) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings.sure, Sure::default());
    let line = |key: &'static str, name: &str, detail: &str, now: bool, usual: bool, choose| {
        let state = (Some(usize::from(now)), Some(usize::from(usual)));
        setting(look, key, name, Some(detail), &[texts.off, texts.on], state, choose)
    };
    vec![
        line("unpin", texts.asks_unpin, texts.asks_unpin_detail, now.unpin, usual.unpin, |app, at, _| {
            app.settings.sure.unpin = at == 1;
        }),
        line(
            "archive",
            texts.asks_archive,
            texts.asks_archive_detail,
            now.archive,
            usual.archive,
            |app, at, _| app.settings.sure.archive = at == 1,
        ),
        line(
            "delete",
            texts.asks_delete,
            texts.asks_delete_detail,
            now.delete,
            usual.delete,
            |app, at, _| {
                app.settings.sure.delete = at == 1;
            },
        ),
        line(
            "terminal",
            texts.asks_terminal,
            texts.asks_terminal_detail,
            now.terminal,
            usual.terminal,
            |app, at, _| app.settings.sure.terminal = at == 1,
        ),
    ]
}
