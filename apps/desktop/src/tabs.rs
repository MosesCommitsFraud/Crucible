//! What is beside the chat: tabs of the open thread and its project, one of which is shown.

pub mod closed;
mod eager;
pub mod lists;
mod name;
mod page;
mod panel;
mod place;
mod strip;
mod surface;

use crucible_diff::Source;
use crucible_proto::{TerminalId, TurnId};
use rune::{PointerPress, Tx};
use rune_kit::MenuState;

pub use eager::Eager;
pub use name::Name;
pub use panel::{Extent, Panel, Tab};
pub use place::{Place, body, place, sheet, width};
pub use surface::Surface;

use crate::app::App;
use crate::sure::Doubt;
use crate::terminals::{Group, Spot};

/// What the row of the tabs keeps only while it is shown.
#[derive(Debug, Default)]
pub struct Strip {
    /// With the shown one it is the other end of those that were chosen together.
    picked: Option<Tab>,
    /// What is dragged now.
    dragged: Vec<Tab>,
    /// Whose menu is open, and where.
    menu: Option<(Tab, PointerPress)>,
    /// The menu of what there is to open.
    pub adding: MenuState,
    /// What a terminal can be opened with, on the page of a new tab.
    programs: MenuState,
    profiles: MenuState,
    /// What the keys would open there.
    lit: Option<Surface>,
    /// The tab that was last brought into view, and how wide it was.
    seen: Option<(Tab, f32)>,
    /// How far the row is scrolled, how far it can be, and how much of it is seen.
    scrolled: (f32, f32, f32),
}

impl App {
    /// Whether something stands beside the chat.
    pub fn beside(&self) -> bool {
        self.panel.open && self.open.is_some()
    }

    /// The tab that already stands for this one: terminals that share a view have one together.
    fn same(&self, tab: Tab) -> Tab {
        let Tab::Terminal(id) = tab else { return tab };
        let Some(group) = self.rack().and_then(|it| it.of(id)) else { return tab };
        let known = |it: &&Tab| matches!(it, Tab::Terminal(id) if group.ids.contains(id));
        self.panel.tabs.iter().find(known).copied().unwrap_or(tab)
    }

    /// Shows this one as soon as the panel is open.
    pub fn turn_to(&mut self, tab: Tab) {
        let tab = self.same(tab);
        self.act_beside();
        self.panel.show(tab);
        self.strip.picked = None;
        self.look_beside();
        self.look_at_terminal();
    }

    /// Nobody looks after what is not shown.
    fn look_beside(&mut self) {
        self.look_at_aside();
        self.look_at_helper();
        if self.float().is_some() {
            self.open_browser();
        }
        if !self.panel.open {
            return;
        }
        match self.panel.shown {
            Tab::Changes => {
                if self.review.source() == &Source::Thread {
                    self.review.set_source(self.panel.extent.unwrap_or(self.extent).source());
                }
                self.look_at_changes();
            }
            Tab::Files | Tab::File(_) => self.look_into_files(),
            Tab::Browser | Tab::Page(_) => {
                self.close_float();
                self.look_into_browser();
            }
            Tab::Pulls => self.look_at_pulls_beside(),
            Tab::Issues => self.look_at_issues_beside(),
            Tab::Pull(project, number) if self.pulls.viewing != Some((project, number)) => {
                self.view_pull(project, number);
            }
            Tab::Issue(project, number) if self.issues.viewing != Some((project, number)) => {
                self.view_issue(project, number);
            }
            Tab::Links
            | Tab::Pull(..)
            | Tab::Issue(..)
            | Tab::New
            | Tab::Context
            | Tab::Terminal(_)
            | Tab::Thread(_)
            | Tab::Helper(_)
            | Tab::Subagents => {}
        }
    }

    pub fn show_tab(&mut self, tab: Tab, tx: &mut Tx) {
        match tab {
            Tab::Terminal(id) => self.type_in(id, tx),
            Tab::Thread(id) => self.show_aside(id),
            _ => self.show_beside(tab),
        }
    }

    /// Without the keyboard for a terminal.
    pub fn show_beside(&mut self, tab: Tab) {
        self.open_beside(true);
        self.turn_to(tab);
    }

    fn open_beside(&mut self, open: bool) {
        if self.panel.open == open {
            return;
        }
        self.act_beside();
        self.panel.open = open;
        self.strip = Strip::default();
        if !open {
            self.panel_left = true;
            self.leave_floating();
            // Elsewhere, the numbers are about everything.
            self.review.set_source(Source::Thread);
        }
        // Files also change outside of Crucible.
        self.look_at_changes();
        self.look_at_aside();
    }

    /// Shows what was last beside the chat, or only the chat.
    pub fn toggle_beside(&mut self) {
        self.open_beside(!self.panel.open);
        self.turn_to(self.panel.shown);
    }

    /// Only the chat stays. The tabs come back with the panel, and terminals go on.
    pub fn close_beside(&mut self) {
        self.open_beside(false);
        self.look_at_terminal();
    }

    pub fn toggle_maximized(&mut self) {
        self.panel.maximized = !self.panel.maximized;
    }

    /// Shows one, or goes back to only the chat if it is there already.
    pub fn toggle_tab(&mut self, tab: Tab) {
        if self.panel.open && self.panel.shown == tab {
            self.close_beside();
        } else {
            self.show_beside(tab);
        }
    }

    /// Opens what the user chose for a new tab.
    pub fn open_surface(&mut self, surface: Surface, tx: &mut Tx) {
        match surface {
            Surface::Terminal => self.open_terminal(None, Spot::Beside, tx),
            Surface::Browser => self.add_page(),
            Surface::Files => self.show_beside(Tab::Files),
            Surface::Changes => self.show_beside(Tab::Changes),
            Surface::Pull => self.open_own_pull(),
            Surface::Pulls => self.show_beside(Tab::Pulls),
            Surface::Issues => self.show_beside(Tab::Issues),
            Surface::Subagents => self.show_beside(Tab::Subagents),
            Surface::Links => self.show_beside(Tab::Links),
            Surface::Side => self.ask_aside(""),
        }
    }

    /// The pull request of the thread's branch.
    pub fn open_own_pull(&mut self) {
        let number = self.shown_pull().map(|it| it.number);
        if let (Some(project), Some(number)) = (self.project(), number) {
            self.show_beside(Tab::Pull(project, number));
        }
    }

    /// The same where the user likes to open it. Held while clicking, the command key leads out in any case.
    pub fn follow_own_pull(&mut self, tx: &mut Tx) {
        if self.settings.opens_pulls && !tx.mods().cmd {
            self.open_own_pull();
        } else if let Some(it) = self.shown_pull() {
            drop(tx.open_url(&it.url));
        }
    }

    /// Whether the pull request, or the issue, in sight stands beside a chat, which gets what an agent is to do.
    pub fn pull_beside_chat(&self) -> bool {
        self.board.is_none() && self.beside() && matches!(self.panel.shown, Tab::Pull(..))
    }

    pub fn issue_beside_chat(&self) -> bool {
        self.board.is_none() && self.beside() && matches!(self.panel.shown, Tab::Issue(..))
    }

    /// Adds this below what is written for the chat. The user sends it.
    pub fn tell_chat(&mut self, words: &str, tx: &mut Tx) {
        self.add_below(words);
        // Other fields have the same key.
        tx.focus_when_shown_in("composer", "input", false);
    }

    pub fn add_below(&mut self, words: &str) {
        let before = self.written_text();
        let before = before.trim_end();
        let apart = if before.is_empty() { "" } else { "\n\n" };
        self.rewrite(format!("{before}{apart}{words}"));
    }

    /// The menu of what there is to open.
    pub fn ask_for_surface(&mut self) {
        self.strip.adding.open();
    }

    /// What a turn changed, or the same file among all changes of the thread: an older turn's may be gone by now.
    pub fn show_changes_of(&mut self, turn: TurnId, path: Option<&str>, tx: &mut Tx) {
        self.leave_looked();
        self.show_beside(Tab::Changes);
        if let Some(path) = path {
            if self.review.source() != &Source::Thread {
                self.choose_changes(Source::Thread);
            }
            let file = self.review.files().position(|it| it.0 == path);
            if let Some(file) = file {
                self.review.go_to(file, tx);
            }
            return;
        }
        let source = self.source_of(turn).unwrap_or(Source::Thread);
        if self.review.source() != &source {
            self.choose_changes(source);
        }
    }

    /// Those that were chosen together, if this is one of them, or else it alone.
    /// Says whether several were marked.
    pub fn unpick_tabs(&mut self) -> bool {
        self.strip.picked.take().is_some()
    }

    fn with_picked(&self, tab: Tab) -> Vec<Tab> {
        let picked = self.picked();
        if picked.contains(&tab) { picked.to_vec() } else { vec![tab] }
    }

    fn picked(&self) -> &[Tab] {
        self.strip.picked.map_or(&[], |it| self.panel.up_to(it))
    }

    /// Closes the shown tab, or all that were chosen with it.
    pub fn close_shown(&mut self) {
        match self.panel.shown {
            Tab::New => self.close_beside(),
            shown => self.close_tabs(self.with_picked(shown)),
        }
    }

    /// Asks first where it would stop what an agent does in the browser.
    pub fn close_tabs(&mut self, tabs: Vec<Tab>) {
        if tabs.iter().any(|it| self.agent_browses(*it)) {
            self.doubt = Some(Doubt::Pages(tabs));
        } else {
            self.end_tabs(tabs);
        }
    }

    /// Terminals end with their tab, so the user may be asked first.
    pub fn end_tabs(&mut self, tabs: Vec<Tab>) {
        self.act_beside();
        let ids = tabs.iter().filter_map(|it| self.group_of(*it)).flat_map(|it| &it.ids).copied().collect();
        self.end_terminals(ids, tabs);
    }

    fn group_of(&self, tab: Tab) -> Option<&Group> {
        let Tab::Terminal(id) = tab else { return None };
        self.rack()?.groups(Spot::Beside).iter().find(|it| it.ids.contains(&id))
    }

    /// Those with terminals go once these have ended.
    pub fn let_go(&mut self, tabs: &[Tab]) {
        let gone: Vec<_> = tabs.iter().filter(|it| self.group_of(**it).is_none()).copied().collect();
        self.remember_closed(&gone);
        self.end_pages(&gone);
        self.drop_tabs(&gone);
    }

    pub fn drop_tabs(&mut self, gone: &[Tab]) {
        let (open, shown) = (self.panel.open, self.panel.shown);
        self.panel.close(gone);
        self.strip.picked = None;
        if gone.contains(&Tab::Changes) && self.review.source() != &Source::Thread {
            self.choose_changes(Source::Thread);
        }
        if open && !self.panel.open {
            self.panel.open = true;
            self.open_beside(false);
        } else if shown != self.panel.shown {
            self.look_beside();
            // Whoever closes a terminal goes on in the next one.
            if let (Tab::Terminal(_), Tab::Terminal(next), Some(thread)) =
                (shown, self.panel.shown, self.open)
            {
                self.typed_in.insert(thread, next);
                self.panel_left = true;
            }
        }
        self.forget_unused(gone);
    }

    /// The terminals that every tab stands for.
    pub fn tabs_of_terminals(&self) -> Vec<(TerminalId, Vec<TerminalId>)> {
        let tabs = self.panel.tabs.iter().filter_map(|it| match it {
            Tab::Terminal(id) => Some((*id, self.group_of(*it).map_or(vec![*id], |it| it.ids.clone()))),
            _ => None,
        });
        tabs.collect()
    }

    /// Every group at the right has a tab, and none has one that is gone. `before` is what they stood for.
    pub fn follow_terminals(&mut self, before: &[(TerminalId, Vec<TerminalId>)]) {
        let groups: Vec<Group> = self.rack().map_or(Vec::new(), |it| it.groups(Spot::Beside).to_vec());
        let mut gone = Vec::new();
        for (id, ids) in before {
            if groups.iter().any(|it| it.ids.contains(id)) {
                continue;
            }
            let tab = Tab::Terminal(*id);
            // The others of the view stay where they are.
            match groups.iter().find(|it| it.ids.iter().any(|it| ids.contains(it))) {
                Some(left) => self.panel.rename(tab, Tab::Terminal(left.active)),
                None => gone.push(tab),
            }
        }
        for group in groups {
            let tab = Tab::Terminal(group.active);
            if self.same(tab) == tab && self.panel.at(tab).is_none() {
                self.panel.tabs.push(tab);
            }
        }
        if !gone.is_empty() {
            self.drop_tabs(&gone);
        }
    }

    /// The panel of the thread that is left, and that of the one that is opened.
    pub fn put_panel_away(&mut self) {
        let panel = std::mem::take(&mut self.panel);
        self.eager = Eager::default();
        self.put_lists_away(self.open);
        self.strip = Strip::default();
        if let Some(thread) = self.open.filter(|_| panel.is_worth_keeping()) {
            self.panels.insert(thread, panel);
        }
    }

    pub fn take_panel_out(&mut self) {
        if let Some(panel) = self.open.and_then(|it| self.panels.remove(&it)) {
            self.panel = panel;
        }
        self.take_lists_out();
        self.look_beside();
    }
}
