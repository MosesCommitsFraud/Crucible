//! The conversation with an agent: what was said, thought, read, run and changed.

mod asking;
mod attached;
mod bookmark;
mod callout;
mod earlier;
mod excerpt;
mod filling;
mod find;
mod flow;
mod message;
mod minimap;
mod named;
mod opened;
mod pace;
mod page;
mod pictured;
mod progress;
mod prose;
mod rows;
mod run;
mod select;
mod short;
mod steps;
mod table;
mod task;
mod turn;
mod view;

use std::collections::HashMap;

use crucible_kit::{Link, Look, Texts};
use crucible_proto::{
    Attachment, Conversation, Event, HtmlPage, Item, ItemId, ItemKind, Skill, ThreadId, Tool, ToolState,
    TurnId, cited_quotes,
};
use rune::{Image, PointerPress, Tx};
use rune_kit::diff::{self, DiffState};

pub use bookmark::{Bookmark, ROWS};
pub use filling::{Bucket, Filling, Level, Part, Piece};
pub use find::find_bar;
pub use message::sender::{TALLEST, sender_line, sender_name, sent_by_crucible};
pub use minimap::{minimap, opening};
pub use pace::Pace;
pub use page::{Page, PagePart, page};
pub use progress::{Agent, Changed, Mark, Todo};
pub use prose::{Logo, prose};
pub use rows::Calls;
use rows::Row;
pub use select::{End, Selected};
pub use table::{Copied, copied};
pub use turn::moved_from;
pub use view::{After, Around, GUTTER, transcript};

/// The open conversation and what the user opened and closed in it.
#[derive(Default)]
pub struct Chat {
    conversation: Option<(ThreadId, Conversation)>,
    /// What of it is still to come.
    earlier: Option<earlier::Earlier>,
    /// Where each item is in the conversation.
    places: HashMap<ItemId, usize>,
    rows: Vec<Row>,
    /// What the user opened or closed by hand. It stays that way.
    toggled: HashMap<String, bool>,
    diffs: HashMap<ItemId, DiffState>,
    /// How high the user made what a tool gave back.
    heights: HashMap<ItemId, f32>,
    /// What was asked for of outputs that are not here as a whole.
    rests: HashMap<ItemId, short::Rest>,
    nothing: DiffState,
    asking: asking::Asking,
    /// What the user looked for and where, and whether it was already scrolled to.
    sought: Option<(ThreadId, ItemId, bool)>,
    /// The turn the user went back to. It and all after it are not shown.
    rewound: Option<TurnId>,
    finding: Option<find::Finding>,
    selected: Option<Selected>,
    /// The end of the conversation is out of sight.
    far: bool,
    calls: Calls,
    begins: Option<bookmark::Begin>,
    /// It waits at its end for the row to begin with.
    at_end: bool,
    /// The text that is being written, once one keeps an eye on it.
    writing: Option<pace::Writing>,
    marks: minimap::Marks,
    /// The key of what scrolls it, where it is not the only one in the window.
    place: Option<&'static str>,
}

/// A table with the ways to copy it. The button that opens `menu` is already there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableShown {
    pub menu: String,
    pub source: String,
}

/// What was said on both sides, as Markdown. `you` and `agent` is what they are called.
pub fn written(items: &[Item], you: &str, agent: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut speaker = "";
    for item in items {
        let (who, said) = match &item.kind {
            ItemKind::User { text, .. } => (you, cited_quotes(text)),
            ItemKind::Text { text } => (agent, text.trim().to_owned()),
            _ => continue,
        };
        if said.is_empty() {
            continue;
        }
        // An agent says several things in a row.
        if who != speaker || who == you {
            parts.push(format!("**{who}**"));
            speaker = who;
        }
        parts.push(said);
    }
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

impl Chat {
    /// One that can stand in the window beside another.
    pub fn named(place: &'static str) -> Self {
        Self { place: Some(place), ..Self::default() }
    }

    pub fn place(&self) -> &'static str {
        self.place.unwrap_or("transcript")
    }

    pub fn show(&mut self, thread: ThreadId, conversation: Conversation) {
        self.show_parts(thread, vec![conversation]);
    }

    /// The same for one that came in several parts, the end first.
    pub fn show_parts(&mut self, thread: ThreadId, parts: Vec<Conversation>) {
        let (mut conversation, parts) = crucible_core::join(parts, thread);
        if self.thread() != Some(thread) {
            let sought = self.sought.take().filter(|it| it.0 == thread);
            let finding = self.finding.take().filter(|it| it.begins_in(thread));
            self.clear();
            (self.sought, self.finding) = (sought, finding);
        }
        self.keep_fetched(&mut conversation);
        self.conversation = Some((thread, conversation));
        self.earlier = parts.map(earlier::Earlier::new);
        self.refresh(None);
        self.uncover();
    }

    pub fn clear(&mut self) {
        // What scrolls it stays the same and only says so when that changes.
        *self = Self { calls: self.calls, place: self.place, far: self.far, ..Self::default() };
    }

    /// Which steps are shown. Returns whether that is new.
    pub fn show_calls(&mut self, calls: Calls) -> bool {
        let new = self.calls != calls;
        if new {
            self.calls = calls;
            self.arrange();
            self.search();
        }
        new
    }

    /// What the agent said on the way in the newest turn and is done with, since it went on with something else.
    pub fn remarks(&self) -> impl Iterator<Item = (ItemId, &str)> {
        let turn = self.last_turn().map(|it| it.id);
        let items = self.conversation.iter().flat_map(|it| &it.1.items);
        let mut items = items.filter(move |it| Some(it.turn) == turn).peekable();
        std::iter::from_fn(move || {
            loop {
                let item = items.next()?;
                items.peek()?;
                if let ItemKind::Text { text } = &item.kind {
                    return Some((item.id, text.as_str()));
                }
            }
        })
    }

    /// What it does right now, unless it writes.
    pub fn doing(&self, texts: &Texts) -> Option<(ItemId, String)> {
        let item = self.newest().filter(|_| self.working())?;
        match &item.kind {
            ItemKind::Thinking { .. } => Some((item.id, texts.thinking.into())),
            ItemKind::Tool(it) if matches!(it.state, ToolState::Running | ToolState::Done) => {
                Some((item.id, steps::live_label(self, texts, item.id)))
            }
            _ => None,
        }
    }

    /// Goes to a message or an answer as soon as its conversation is there, and marks it.
    pub fn seek(&mut self, thread: ThreadId, item: ItemId) {
        self.sought = Some((thread, item, false));
        self.uncover();
    }

    /// Opens the older turn that hides what is sought.
    fn uncover(&mut self) {
        let Some((_, item, _)) = self.sought.filter(|it| self.thread() == Some(it.0)) else { return };
        if !self.rows.iter().any(|it| it.holds(item))
            && let Some(turn) = self.item(item).map(|it| it.turn)
        {
            let folds = folds(self.items().iter().filter(|it| it.turn == turn));
            self.toggled.extend(folds.map(|it| (it, true)).collect::<Vec<_>>());
            self.arrange();
        }
        // One of several steps is only seen once they are listed.
        let folded = self.rows.iter().find(|it| it.holds(item) && it.key() != item.to_string());
        if let Some(key) = folded.map(Row::key) {
            self.toggled.insert(key, true);
        }
    }

    /// Scrolls to what is sought, once it can be shown. To be called whenever something is new.
    pub fn arrive(&mut self, tx: &mut Tx) {
        let (here, place) = (self.thread(), self.place());
        if self.begins.is_some() && self.sought.is_none() {
            // Another conversation is there at once, whatever led to it.
            if let Some((row, at)) = self.begins() {
                tx.instant();
                tx.scroll_key_to(format!("{place}/rows/{row}"), at);
            } else if !std::mem::replace(&mut self.at_end, true) {
                // To scroll to the bottom would let the rows grow to their heights before one's eyes.
                tx.instant();
                tx.scroll_to_instant(place, 0.0, f32::INFINITY);
            }
        }
        let whole = self.is_whole();
        let row =
            |item: ItemId| self.rows.iter().find(|it| it.holds(item)).map_or(item.to_string(), Row::key);
        if let Some((thread, item, there)) = &mut self.sought
            && !*there
            && here == Some(*thread)
            && (whole || self.places.contains_key(item))
        {
            *there = true;
            tx.scroll_center_in_instant(place, row(*item));
        }
    }

    /// Goes to the user's next or previous message and marks it, counted from the one gone to last. Without one
    /// both go to the last message.
    pub fn step_message(&mut self, forward: bool, tx: &mut Tx) {
        let Some(thread) = self.thread() else { return };
        let mine: Vec<ItemId> = self
            .rows
            .iter()
            .filter_map(|it| match it {
                Row::User(item) => Some(*item),
                _ => None,
            })
            .collect();
        let Some(last) = mine.len().checked_sub(1) else { return };
        let here =
            self.sought.filter(|it| it.0 == thread).and_then(|it| mine.iter().position(|m| *m == it.1));
        let next = match here {
            Some(at) if forward => (at + 1).min(last),
            Some(at) => at.saturating_sub(1),
            None => last,
        };
        self.sought = Some((thread, mine[next], false));
        self.arrive(tx);
    }

    pub(crate) fn tool(&self, id: ItemId) -> Option<&Tool> {
        match &self.item(id)?.kind {
            ItemKind::Tool(tool) => Some(tool),
            _ => None,
        }
    }

    /// The message gone to last with [`Self::step_message`] or [`Self::seek`].
    pub fn sought(&self) -> Option<ItemId> {
        self.sought.filter(|it| Some(it.0) == self.thread()).map(|it| it.1)
    }

    pub fn thread(&self) -> Option<ThreadId> {
        self.conversation.as_ref().map(|it| it.0)
    }

    /// Returns whether the event belongs to the open conversation.
    pub fn apply(&mut self, seq: u64, event: &Event) -> bool {
        let Some((thread, conversation)) = &mut self.conversation else { return false };
        let item = match event {
            Event::Turn(turn) if turn.thread == *thread => {
                // The conversation goes on, so what was found is no longer what matters.
                self.sought = None;
                None
            }
            Event::Cut { thread: of, .. } | Event::Unsaid { thread: of, .. } if of == thread => None,
            Event::Item(item) if item.thread == *thread => Some(item.id),
            Event::Append { thread: of, item, .. } if of == thread => Some(*item),
            _ => return false,
        };
        match &mut self.earlier {
            Some(earlier) => earlier.parts.apply(conversation, seq, event, *thread),
            None => crucible_core::fold(conversation, &[(seq, event.clone())], *thread),
        }
        self.forget_parts();
        // Streamed text changes one row's content, not which rows there are.
        if !matches!(event, Event::Append { .. }) {
            self.refresh(item);
        }
        true
    }

    /// Whether the end of the conversation is out of sight.
    pub fn is_far(&self) -> bool {
        self.far
    }

    /// Whether a turn is under way.
    pub fn working(&self) -> bool {
        self.conversation
            .as_ref()
            .is_some_and(|it| it.1.turns.last().is_some_and(|turn| turn.state.is_active()))
    }

    fn refresh(&mut self, changed: Option<ItemId>) {
        let Some((_, conversation)) = &self.conversation else { return };
        let same = changed.is_some() && self.places.len() == conversation.items.len();
        let changed = match changed {
            Some(id) => vec![id],
            None => conversation.items.iter().map(|it| it.id).collect(),
        };
        if !same {
            self.place_items();
        }
        self.read_diffs(&changed);
        self.arrange();
        self.search();
    }

    /// Notes where each item is.
    fn place_items(&mut self) {
        self.places = self.items().iter().enumerate().map(|(place, item)| (item.id, place)).collect();
    }

    fn read_diffs(&mut self, of: &[ItemId]) {
        for id in of {
            if let Some(patch) = self.tool(*id).and_then(|it| it.diff.as_deref()) {
                let files = diff::parse(patch);
                self.diffs.entry(*id).or_default().set_files(files);
            }
        }
    }

    fn arrange(&mut self) {
        let Some((_, whole)) = &self.conversation else { return };
        let mut left = None;
        if let Some(turn) = self.rewound {
            crucible_core::cut(left.insert(whole.clone()), turn);
        }
        let conversation = left.as_ref().unwrap_or(whole);
        let of = |id: ItemId| Some(conversation.items[*self.places.get(&id)?].turn);
        let opened = |key: &str| self.is_open(key, false);
        let rows = rows::rows(conversation, self.calls, self.held_back(), self.is_whole());
        // Where only the answers are shown, there is nothing left to fold up.
        self.rows = match self.calls {
            Calls::Zen => rows,
            _ => rows::fold(rows, &conversation.turns, of, opened),
        };
    }

    /// Hides everything from this turn on, or nothing.
    pub fn rewind(&mut self, to: Option<TurnId>) {
        if self.rewound != to {
            self.rewound = to;
            self.arrange();
            self.search();
        }
    }

    pub fn rewound(&self) -> Option<TurnId> {
        self.rewound
    }

    /// The message a turn began with.
    pub fn said(&self, turn: TurnId) -> Option<(&str, &[Attachment])> {
        self.items().iter().filter(|it| it.turn == turn).find_map(|it| match &it.kind {
            ItemKind::User { text, attachments } => Some((text.as_str(), attachments.as_slice())),
            _ => None,
        })
    }

    /// The turns that began with a message, the oldest first.
    pub fn asked(&self) -> Vec<TurnId> {
        let turns = self.conversation.as_ref().map_or(&[][..], |it| &it.1.turns);
        turns.iter().filter(|it| !it.on_its_own).map(|it| it.id).collect()
    }

    /// The turns that ended, the oldest first: which one of the thread each is, counted from one, and when it ended.
    pub fn ended_turns(&self) -> Vec<(TurnId, usize, crucible_proto::Time)> {
        let turns = self.conversation.as_ref().map_or(&[][..], |it| &it.1.turns);
        let counted = turns.iter().filter(|it| !it.compacts).zip(1..);
        counted.filter_map(|(it, number)| Some((it.id, number, it.ended?))).collect()
    }

    /// The turn after this one.
    pub fn after(&self, turn: TurnId) -> Option<TurnId> {
        let turns = &self.conversation.as_ref()?.1.turns;
        turns.iter().skip_while(|it| it.id != turn).nth(1).map(|it| it.id)
    }

    /// Whether the agent can go on from before this turn.
    pub fn can_go_on(&self, turn: TurnId) -> bool {
        // What was said there is written anew, so it has to be there.
        let there = self.is_whole() || self.said(turn).is_some();
        there && self.conversation.as_ref().is_some_and(|it| crucible_core::can_go_on(&it.1.turns, turn))
    }

    pub fn turns(&self) -> &[crucible_proto::Turn] {
        self.conversation.as_ref().map_or(&[], |it| &it.1.turns)
    }

    pub fn items(&self) -> &[Item] {
        self.conversation.as_ref().map_or(&[], |it| &it.1.items)
    }

    fn item(&self, id: ItemId) -> Option<&Item> {
        self.places.get(&id).and_then(|place| self.items().get(*place))
    }

    /// The blocks of an answer that are shown other than usual, by what their keys begin with.
    fn turned(&self, of: &str) -> Vec<usize> {
        let blocks = self.toggled.iter().filter(|it| *it.1);
        let mut blocks: Vec<_> = blocks.filter_map(|it| it.0.strip_prefix(of)?.parse().ok()).collect();
        blocks.sort_unstable();
        blocks
    }

    /// Whether something that can be folded is open, by its name.
    pub fn is_open(&self, key: &str, usually: bool) -> bool {
        self.toggled.get(key).copied().unwrap_or(usually)
    }

    pub fn toggle(&mut self, key: &str, usually: bool) {
        let open = self.is_open(key, usually);
        self.toggled.insert(key.to_owned(), !open);
        self.arrange();
    }

    /// What the agent said last, unless it is still at it.
    pub fn answer(&self) -> Option<String> {
        let said = |it: &Item| match &it.kind {
            ItemKind::Text { text } => Some(text.clone()),
            _ => None,
        };
        self.items().iter().rev().find_map(said).filter(|_| !self.working())
    }

    /// Shows everything there is, for stills.
    pub fn open_all(&mut self) {
        let Some((_, conversation)) = &self.conversation else { return };
        let turns = folds(conversation.items.iter());
        let items = conversation.items.iter().flat_map(|it| [it.id.to_string(), format!("step-{}", it.id)]);
        self.toggled = turns.chain(items).map(|key| (key, true)).collect();
        self.arrange();
    }

    fn diff(&self, id: ItemId) -> &DiffState {
        self.diffs.get(&id).unwrap_or(&self.nothing)
    }

    fn diff_mut(&mut self, id: ItemId) -> &mut DiffState {
        self.diffs.get_mut(&id).unwrap_or(&mut self.nothing)
    }
}

/// The keys of all lines that these items may be folded up behind.
fn folds<'a>(items: impl Iterator<Item = &'a Item>) -> impl Iterator<Item = String> {
    items.flat_map(|it| {
        let said = matches!(it.kind, ItemKind::Text { .. }).then(|| rows::update(it.id));
        [rows::worked(it.turn)].into_iter().chain(said)
    })
}

/// What is mentioned under the pointer, and where that is in the window.
pub type Pointed = (Link, [f32; 4]);

/// How the interface's state leads to its [`Chat`].
pub struct Access<S> {
    /// Whether the conversation says itself what the agent does right now and for how long. Something else may do that.
    pub says_status: bool,
    pub read: fn(&S) -> &Chat,
    pub write: fn(&mut S) -> &mut Chat,
    /// Whether the files can be brought back to how they were before a turn.
    pub can_go_back: fn(&S) -> bool,
    pub go_back: fn(&mut S, TurnId),
    /// Whether a new thread can go on from the files before a turn, where they cannot be brought back.
    pub can_branch_off: fn(&S) -> bool,
    pub branch_off: fn(&mut S, TurnId),
    /// Whether the conversation can go back to before a turn, or go on from there in another thread.
    pub can_rewind: fn(&S, TurnId) -> bool,
    pub rewind: fn(&mut S, TurnId, &mut Tx),
    /// Whether another thread can go on from after a turn.
    pub can_fork: fn(&S, TurnId) -> bool,
    pub fork: fn(&mut S, TurnId),
    /// Whether the next message can be about one answer.
    pub can_reply: fn(&S) -> bool,
    pub reply: fn(&mut S, ItemId, &mut Tx),
    /// Whether what was changed can be shown beside the conversation.
    pub shows_changes: fn(&S) -> bool,
    /// Shows what a turn changed, or one file of it.
    pub show_changes: fn(&mut S, TurnId, Option<&str>, &mut Tx),
    /// The image in this file, as soon as it is loaded.
    pub picture: fn(&S, &str) -> Option<Image>,
    /// The image that an answer names, if it is a file here.
    pub image_at: fn(&S, &str) -> Option<Attachment>,
    /// A film or a sound that an answer names, or that was sent, with what plays it.
    pub clip: fn(&S, &Look, &str) -> Option<rune::El>,
    /// A film that was sent, by its path, as a picture of this size to press.
    pub film: fn(&S, &Look, &str, [f32; 2]) -> Option<rune::El>,
    /// Shows it in full size.
    pub enlarge: fn(&mut S, Attachment),
    /// The same for one of several that belong together.
    pub enlarge_one_of: fn(&mut S, Vec<Attachment>, usize),
    /// Opens the menu for an image, by its path.
    pub offer_picture: fn(&mut S, &str, PointerPress),
    /// Whether an answer that a message quotes can be shown.
    pub has_answer: fn(&S, ItemId) -> bool,
    pub show_answer: fn(&mut S, ItemId, &mut Tx),
    /// Shows a file or an address that is mentioned.
    pub follow: fn(&mut S, Link, &mut Tx),
    /// Opens the menu for one.
    pub offer_link: fn(&mut S, Link, PointerPress),
    /// The pointer is on one, which is there in the window, or no longer on any.
    pub hover_link: fn(&mut S, Option<Pointed>, &mut Tx),
    /// Whether `#12` in a text stands for a pull request or an issue.
    pub numbers: fn(&S) -> bool,
    /// Sends the message of a turn again that failed before it began. `true` goes without what failed.
    pub retry: fn(&mut S, TurnId, bool),
    /// Shows the whole work of a subagent.
    pub open_agent: fn(&mut S, ItemId, &mut Tx),
    /// What a thread is called whose agent sent a message, if it is still there.
    pub title_of: fn(&S, ThreadId) -> Option<&str>,
    /// The skills the user may name in a message.
    pub skills: fn(&S) -> &[Skill],
    /// The logo of the agent an account runs, by its id, and its colour if it has one.
    pub logo: fn(&S, &str) -> Option<Logo>,
    /// Opens the ways to copy a table.
    pub copy_table: fn(&mut S, TableShown),
    /// Shows a diagram in the whole window.
    pub enlarge_diagram: fn(&mut S, String),
    /// A page the agent drew, so many points wide.
    pub page: fn(&S, &Look, &HtmlPage, f32) -> Page,
    /// How wide a page may be, in a chat with so much room.
    pub page_lane: fn(&S, f32) -> f32,
    pub enlarge_page: fn(&mut S, HtmlPage),
    /// Runs a command that is written in a code block.
    pub run: fn(&mut S, &str, &mut Tx),
    /// Whether the user can sign in here to a server that the agent works with.
    pub can_sign_in: fn(&S) -> bool,
    pub sign_in: fn(&mut S, &str),
}

impl<S> Clone for Access<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Access<S> {}

#[cfg(test)]
mod tests;
