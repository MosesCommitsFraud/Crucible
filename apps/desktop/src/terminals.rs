//! The terminals of the open thread and of its project, below the chat and beside it.

mod drawer;
mod groups;

use crucible_kit::Texts;
use crucible_proto::{Terminal, TerminalId, TerminalPlace, ThreadId};
use crucible_terminal::{Access, Pane, SCREEN};
use rune::{Ime, Tx};

use crate::app::App;
use crate::link::News;
use crate::others::Thing;
use crate::tabs::Tab;
use crate::{header, terminals::groups::MOST};

pub use drawer::{drawer, high, panes};
pub use groups::{Group, Rack, Spot};

/// Until the first one was drawn.
const ROOM: (u16, u16) = (80, 24);

/// The terminals that are seen: first the places for those below the chat, then for those beside it. One that is only
/// being opened has no pane yet. Each keeps its place as long as it is seen, and with it the keyboard.
#[derive(Default)]
pub struct Seen([Option<(TerminalId, Option<Pane>)>; 2 * MOST]);

impl Seen {
    fn at(&self, id: TerminalId) -> Option<usize> {
        self.0.iter().position(|it| it.as_ref().is_some_and(|it| it.0 == id))
    }

    pub fn pane(&self, id: TerminalId) -> Option<&Pane> {
        self.0.iter().flatten().find(|it| it.0 == id)?.1.as_ref()
    }

    pub fn pane_mut(&mut self, id: TerminalId) -> Option<&mut Pane> {
        self.0.iter_mut().flatten().find(|it| it.0 == id)?.1.as_mut()
    }

    pub fn focused(&self) -> Option<TerminalId> {
        self.0.iter().flatten().find(|it| it.1.as_ref().is_some_and(Pane::is_focused)).map(|it| it.0)
    }
}

/// The access to one of the places.
const fn place<const AT: usize>(key: &'static str) -> Access<App> {
    Access {
        key,
        read: |app| app.seen.0[AT].as_ref()?.1.as_ref(),
        write: |app| app.seen.0[AT].as_mut()?.1.as_mut(),
        quote: |app, words, tx| app.quote("", &words, tx),
        follow: App::follow_link,
    }
}

const PLACES: [Access<App>; 2 * MOST] = [
    place::<0>("terminal-1"),
    place::<1>("terminal-2"),
    place::<2>("terminal-3"),
    place::<3>("terminal-4"),
    place::<4>("terminal-5"),
    place::<5>("terminal-6"),
    place::<6>("terminal-7"),
    place::<7>("terminal-8"),
];
pub const TERMINAL: Access<App> = PLACES[0];

impl App {
    /// Where a terminal for all threads of the project at hand is.
    pub fn project_place(&self) -> Option<TerminalPlace> {
        let project = self.in_front().filter(|it| self.state.projects.contains_key(it))?;
        Some(TerminalPlace::Project { project })
    }

    /// Where one opens: in the open thread, or in the project a new one is written for.
    pub fn terminal_place(&self) -> Option<TerminalPlace> {
        match self.open {
            Some(thread) => Some(TerminalPlace::Thread { thread }),
            None => self.project_place().filter(|_| header::starts(self)),
        }
    }

    /// Those of the project and then those of the open thread, in the order they were opened.
    pub fn own_terminals(&self) -> impl DoubleEndedIterator<Item = &Terminal> {
        let within =
            |place: Option<TerminalPlace>| self.terminals.iter().filter(move |it| Some(it.place) == place);
        within(self.project_place()).chain(within(self.open.map(|thread| TerminalPlace::Thread { thread })))
    }

    pub fn rack(&self) -> Option<&Rack> {
        let place = self.terminal_place()?;
        self.racks.iter().find(|it| it.place == place)
    }

    fn rack_mut(&mut self) -> Option<&mut Rack> {
        let place = self.terminal_place()?;
        let at = self.racks.iter().position(|it| it.place == place).unwrap_or_else(|| {
            self.racks.push(Rack::new(place));
            self.racks.len() - 1
        });
        self.racks.get_mut(at)
    }

    /// Whether there is something to remember of it. Only what is still there can be shown again.
    pub fn keeps_rack(&self, rack: &Rack) -> bool {
        let there = match rack.place {
            TerminalPlace::Thread { thread } => self.state.threads.contains_key(&thread),
            TerminalPlace::Project { project } => self.state.projects.contains_key(&project),
            TerminalPlace::Machine => false,
        };
        there && rack.is_worth_keeping()
    }

    /// What a terminal is called: what its program calls itself, else its number.
    pub fn terminal_name(&self, id: TerminalId, texts: &Texts) -> String {
        let title = self.terminals.iter().find(|it| it.id == id).map_or("", |it| &it.title);
        match self.own_terminals().position(|it| it.id == id) {
            _ if !title.is_empty() => title.to_owned(),
            Some(at) => format!("{} {}", texts.terminal, at + 1),
            None => texts.terminal.to_owned(),
        }
    }

    /// The terminals that are seen, and that for signing in last.
    pub fn panes(&mut self) -> impl Iterator<Item = (TerminalId, &mut Pane)> {
        let signing = self.agents.signing.as_mut().and_then(|it| it.pane.as_mut());
        let signing = signing.map(|(id, pane)| (*id, pane));
        let seen = self.seen.0.iter_mut().flatten().filter_map(|(id, pane)| Some((*id, pane.as_mut()?)));
        seen.chain(signing)
    }

    /// The group that is seen there.
    pub fn group(&self, spot: Spot) -> Option<&Group> {
        let rack = self.rack()?;
        match (spot, self.tab) {
            (Spot::Below, _) => rack.below().filter(|_| rack.open),
            (Spot::Beside, Tab::Terminal(id)) => rack.of(id).filter(|_| self.beside()),
            _ => None,
        }
    }

    /// Which of both the keys are for: the one with the keyboard, or else the one that is there.
    pub fn terminals_at_hand(&self) -> Option<Spot> {
        let holds = |spot: &Spot| {
            let focused = self.seen.focused();
            self.group(*spot).is_some_and(|it| focused.is_none_or(|focused| it.ids.contains(&focused)))
        };
        [Spot::Below, Spot::Beside].into_iter().find(holds)
    }

    pub fn shown_terminal(&self) -> Option<&Terminal> {
        let active = self.group(self.terminals_at_hand()?)?.active;
        self.own_terminals().find(|it| it.id == active)
    }

    pub fn terminals_changed(&mut self, terminals: Vec<Terminal>) {
        self.terminals = terminals;
        self.look_at_signing();
        let known = |id: &TerminalId| self.terminals.iter().any(|it| it.id == *id);
        self.opening.retain(|it| !known(it));
        self.look_at_terminal();
    }

    pub fn terminal_failed(&mut self, id: TerminalId) {
        self.opening.retain(|it| *it != id);
        self.to_type.retain(|it| it.0 != id);
        self.agents.signing.take_if(|it| it.terminal == id);
        self.look_at_terminal();
    }

    /// Gives every terminal of this place a group, and takes those out that are gone.
    fn sort_terminals(&mut self) {
        let Some(place) = self.terminal_place() else { return };
        let home = Thing::at(place).and_then(|it| self.others.homes.of(it));
        if !self.heard_terminals.contains(&home) {
            // Those that were there before may still come.
            return;
        }
        let mut known: Vec<_> = self.own_terminals().map(|it| it.id).collect();
        // Those being opened have a place already where they were asked for.
        let asked =
            self.rack().into_iter().flat_map(|rack| self.opening.iter().filter(|it| rack.of(**it).is_some()));
        known.extend(asked);
        if self.rack().is_none() && known.is_empty() {
            return;
        }
        if let Some(rack) = self.rack_mut() {
            rack.sort(&known);
        }
    }

    /// Follows the terminals that are seen, and only those.
    pub fn look_at_terminal(&mut self) {
        let tab = match self.tab {
            Tab::Terminal(id) => self.rack().and_then(|rack| {
                let at = rack.groups(Spot::Beside).iter().position(|it| it.ids.contains(&id))?;
                Some((at, rack.groups(Spot::Beside)[at].ids.clone()))
            }),
            _ => None,
        };
        self.sort_terminals();
        if let (Tab::Terminal(id), Some(rack)) = (self.tab, self.rack())
            && rack.of(id).is_none()
        {
            let tabs = rack.groups(Spot::Beside);
            let (at, ids) = tab.unwrap_or_default();
            // The others of the tab stay where they are. Without them, the tab next to it is shown.
            let left = tabs.iter().find(|it| it.ids.iter().any(|it| ids.contains(it)));
            let near = left.or_else(|| tabs.get(at.saturating_sub(1)));
            self.tab = near.map_or(Tab::Changes, |it| Tab::Terminal(it.active));
            if self.tab == Tab::Changes && self.reviewing {
                self.look_at_changes();
            }
        }
        let mut seen = std::mem::take(&mut self.seen);
        for (places, spot) in seen.0.chunks_mut(MOST).zip([Spot::Below, Spot::Beside]) {
            let ids = self.group(spot).map_or(&[][..], |it| &it.ids);
            for place in &mut *places {
                place.take_if(|it| !ids.contains(&it.0));
            }
            for id in ids {
                let there = places.iter().flatten().any(|it| it.0 == *id);
                if let Some(free) = places.iter_mut().find(|it| !there && it.is_none()) {
                    *free = Some((*id, None));
                }
            }
            for (id, pane) in places.iter_mut().flatten() {
                if pane.is_none() && self.own_terminals().any(|it| it.id == *id) {
                    let mut followed = self.follow_terminal(*id);
                    for (_, command) in self.to_type.extract_if(.., |it| it.0 == *id) {
                        followed.write(&command);
                    }
                    *pane = Some(followed);
                }
            }
        }
        self.seen = seen;
    }

    /// From now on, what this terminal shows comes in.
    pub fn follow_terminal(&self, id: TerminalId) -> Pane {
        let pane = Pane::default();
        if let Some(link) = &self.link {
            let report = link.report();
            link.watch(id, pane.sink(move || report(News::Drawn)));
        }
        pane
    }

    /// Runs the program with this id in the folder at hand, or the user's own shell.
    pub fn open_terminal(&mut self, program: Option<String>, spot: Spot, tx: &mut Tx) {
        if let Some(place) = self.terminal_place() {
            self.start_in(place, program, None, spot, tx);
        }
    }

    /// Runs it in a shell of its own, which stays open after it.
    pub fn run_in_terminal(&mut self, command: &str, tx: &mut Tx) {
        let Some(place) = self.terminal_place() else { return };
        if let Some(id) = self.start_in(place, None, None, Spot::Below, tx) {
            self.to_type.push((id, format!("{command}\r")));
        }
    }

    /// With a program, one of the project's actions or the user's own shell.
    pub fn start_in(
        &mut self,
        place: TerminalPlace,
        program: Option<String>,
        action: Option<String>,
        spot: Spot,
        tx: &mut Tx,
    ) -> Option<TerminalId> {
        let room = self.group(spot).and_then(|it| self.seen.pane(it.active)?.room());
        let id = self.ask_for_terminal(place, program, action, room.unwrap_or(ROOM))?;
        self.rack_mut()?.add(id, spot);
        self.type_in(id, tx);
        Some(id)
    }

    fn ask_for_terminal(
        &mut self,
        place: TerminalPlace,
        program: Option<String>,
        action: Option<String>,
        room: (u16, u16),
    ) -> Option<TerminalId> {
        // An action is written for the shell of the system, wherever the project is.
        // The one that was chosen is of this computer.
        let here = Thing::at(place).is_none_or(|it| self.others.homes.of(it).is_none());
        let shell = || (here && action.is_none()).then(|| self.own_shell()).flatten();
        let program = program.or_else(shell);
        let link = self.link.as_ref()?;
        let id = TerminalId::new();
        link.open_terminal(id, place, room, program, action, None);
        self.opening.push(id);
        Some(id)
    }

    /// The shell the user chose, while the daemon still knows it. Until it says what there is, it is tried.
    pub fn own_shell(&self) -> Option<String> {
        let known = |id: &String| self.programs.iter().any(|it| !it.agent && it.id == *id);
        self.shell.clone().filter(|id| self.programs.is_empty() || known(id))
    }

    /// Shows this one and gives it the keyboard.
    pub fn type_in(&mut self, id: TerminalId, tx: &mut Tx) {
        let Some(rack) = self.rack_mut() else { return };
        rack.activate(id);
        if rack.groups(Spot::Beside).iter().any(|it| it.ids.contains(&id)) {
            if !self.reviewing {
                self.toggle_review();
            }
            self.turn_to(Tab::Terminal(id));
        } else {
            rack.open = true;
            self.look_at_terminal();
        }
        if let Some(at) = self.seen.at(id) {
            tx.focus_when_shown_in(PLACES[at].key, SCREEN, false);
        }
    }

    /// The user went into one by themself.
    fn entered(&mut self, id: TerminalId) {
        if let Some(rack) = self.rack_mut() {
            rack.activate(id);
        }
    }

    /// Whether there is room for another one next to the one at hand.
    pub fn can_split(&self) -> bool {
        let group = self.terminals_at_hand().and_then(|it| self.group(it));
        self.link.is_some() && group.is_some_and(|it| !it.is_full())
    }

    /// Opens another one in the same folder, below the one that is shown or next to it.
    pub fn split_terminal(&mut self, spot: Spot, stacked: bool, tx: &mut Tx) {
        let Some(active) = self.group(spot).filter(|it| !it.is_full()).map(|it| it.active) else { return };
        let Some(place) = self.own_terminals().find(|it| it.id == active).map(|it| it.place) else { return };
        let (columns, rows) = self.seen.pane(active).and_then(Pane::room).unwrap_or(ROOM);
        let room = if stacked { (columns, (rows / 2).max(1)) } else { ((columns / 2).max(1), rows) };
        let Some(id) = self.ask_for_terminal(place, None, None, room) else { return };
        if let Some(rack) = self.rack_mut() {
            rack.split(active, id, stacked);
        }
        self.type_in(id, tx);
    }

    /// Looks for something in the terminal of the tab at the right.
    pub fn find_in_terminal(&mut self, tx: &mut Tx) {
        let id = self.group(Spot::Beside).map(|it| it.active);
        let Some(at) = id.and_then(|it| self.seen.at(it)) else { return };
        if let Some(pane) = (PLACES[at].write)(self) {
            pane.find(PLACES[at].key, tx);
        }
    }

    pub fn end_terminal(&self, id: TerminalId) {
        if let Some(link) = &self.link {
            link.close_terminal(id);
        }
    }

    /// The next terminal at this place, or the one before.
    pub fn step_terminal(&mut self, next: bool, tx: &mut Tx) {
        let Some((spot, rack)) = self.terminals_at_hand().zip(self.rack()) else { return };
        let Some(active) = self.group(spot).map(|it| it.active) else { return };
        let all: Vec<_> = rack.groups(spot).iter().flat_map(|it| &it.ids).copied().collect();
        let Some(at) = all.iter().position(|it| *it == active) else { return };
        let to = if next { at + 1 } else { at + all.len() - 1 } % all.len();
        self.type_in(all[to], tx);
    }

    /// Whether there are terminals below the chat.
    pub fn shows_terminal(&self) -> bool {
        self.rack().is_some_and(|it| it.open)
    }

    /// Shows the terminals below the chat, with a first one if there is none, or hides them. They go on.
    pub fn toggle_terminal(&mut self, tx: &mut Tx) {
        let Some(rack) = self.rack_mut() else { return };
        if rack.open {
            rack.open = false;
            self.look_at_terminal();
            return self.write(tx);
        }
        match rack.below().map(|it| it.active) {
            Some(id) => self.type_in(id, tx),
            None => self.open_terminal(None, Spot::Below, tx),
        }
    }

    /// A new thread goes on with what stood below its first message.
    pub fn move_terminals(&mut self, thread: ThreadId) {
        let Some(place) = self.terminal_place() else { return };
        if let Some(rack) = self.racks.iter_mut().find(|it| it.place == place) {
            rack.place = TerminalPlace::Thread { thread };
        }
    }

    /// What an input method writes, if a terminal has the keyboard.
    pub fn compose(&mut self, ime: &Ime, _: &mut Tx) -> bool {
        let Some((_, pane)) = self.panes().find(|it| it.1.is_focused()) else { return false };
        match ime {
            Ime::Commit(words) => pane.write(words),
            Ime::Preedit(words, ..) => pane.compose(words),
            _ => return false,
        }
        true
    }

    /// Writes something at the end of the message that is being written.
    pub fn add_to_draft(&mut self, words: &str, tx: &mut Tx) {
        let draft = self.draft().text.clone();
        let apart = if draft.is_empty() || draft.ends_with(char::is_whitespace) { "" } else { " " };
        *self.draft_mut() = rune::TextEdit::new(format!("{draft}{apart}{words}"));
        // Other fields have the same key.
        tx.focus_when_shown_in("composer", "input", false);
    }

    /// Puts something from a terminal or a file into the message that is being written, after this heading.
    pub fn quote(&mut self, heading: &str, words: &str, tx: &mut Tx) {
        let draft = self.written_text();
        let before =
            if draft.trim().is_empty() { String::new() } else { format!("{}\n\n", draft.trim_end()) };
        // Longer than any fence in it.
        let longest = words.split(|it| it != '`').map(str::len).max().unwrap_or_default();
        let fence = "`".repeat(longest.max(2) + 1);
        let all = format!("{before}{heading}{fence}\n{}\n{fence}\n\n", words.trim_end());
        self.rewrite(all);
        // Other fields have the same key.
        tx.focus_when_shown_in("composer", "input", false);
    }
}
