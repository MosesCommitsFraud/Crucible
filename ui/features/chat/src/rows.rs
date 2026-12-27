//! Which lines a conversation is shown as.

use std::collections::{HashMap, HashSet};

use crucible_proto::{Conversation, Item, ItemId, ItemKind, ToolClass, ToolState, Turn, TurnId, TurnState};
use serde::{Deserialize, Serialize};

/// Which of the agent's steps are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Calls {
    #[default]
    All,
    /// None that went well.
    Failed,
    None,
    /// Only what it says at the end.
    Zen,
}

impl Calls {
    /// Whether an item is left out. `last` says that nothing else is said after it.
    fn hides(self, item: &ItemKind, last: bool) -> bool {
        match (self, item) {
            // The page stands there itself.
            (_, ItemKind::Tool(tool))
                if tool.name.ends_with("html_render") && tool.state == ToolState::Done =>
            {
                true
            }
            (Self::Zen, ItemKind::Text { .. }) => !last,
            (Self::Zen, it) => {
                matches!(it, ItemKind::Tool(_) | ItemKind::Flow(_) | ItemKind::Thinking { .. })
            }
            (_, ItemKind::Tool(tool)) if matches!(tool.class, ToolClass::Task | ToolClass::Todo) => false,
            (Self::Failed, ItemKind::Tool(tool)) => tool.state == ToolState::Done,
            (Self::None, ItemKind::Tool(_)) => true,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    User(ItemId),
    Answer(ItemId),
    /// What the agent said on the way to its answer, in one line. Opened, all of it stands below.
    Update(ItemId),
    /// Thoughts and tools directly after one another.
    Steps(Vec<ItemId>),
    /// The agent's list of things to do, which is never one of several steps.
    Todo(ItemId),
    /// A subagent and what it did.
    Task(ItemId, Vec<ItemId>),
    Flow(ItemId),
    Notice(ItemId),
    Page(ItemId),
    /// A turn that only sums up the conversation, and that nobody asked for.
    Compacts(TurnId),
    /// From here on, the agent worked without a message.
    OnItsOwn(TurnId),
    /// What a turn did on the way to its answer.
    Worked(TurnId),
    /// How long the turn under way has lasted.
    Since(TurnId),
    /// The agent works, but nothing shown so far says so.
    Working(TurnId),
    /// A turn that did not simply finish.
    Ended(TurnId),
}

impl Row {
    /// Stays the same while the row grows.
    pub(crate) fn key(&self) -> String {
        match self {
            Self::User(id)
            | Self::Answer(id)
            | Self::Notice(id)
            | Self::Page(id)
            | Self::Todo(id)
            | Self::Flow(id)
            | Self::Task(id, _) => id.to_string(),
            Self::Steps(ids) => ids[0].to_string(),
            Self::Working(turn) => format!("working-{turn}"),
            Self::Since(turn) => format!("since-{turn}"),
            Self::Ended(turn) => format!("ended-{turn}"),
            Self::OnItsOwn(turn) => format!("own-{turn}"),
            Self::Compacts(turn) => format!("compacts-{turn}"),
            Self::Worked(turn) => worked(*turn),
            Self::Update(id) => update(*id),
        }
    }

    /// Whether this item is shown there, be it folded up.
    pub(crate) fn holds(&self, item: ItemId) -> bool {
        match self {
            Self::User(id)
            | Self::Answer(id)
            | Self::Notice(id)
            | Self::Page(id)
            | Self::Todo(id)
            | Self::Flow(id)
            | Self::Update(id) => *id == item,
            Self::Steps(ids) => ids.contains(&item),
            Self::Task(id, children) => *id == item || children.contains(&item),
            Self::OnItsOwn(_)
            | Self::Compacts(_)
            | Self::Worked(..)
            | Self::Since(_)
            | Self::Working(_)
            | Self::Ended(_) => false,
        }
    }

    /// Whether it says what the agent did, and not what it said. A workflow can still go on, so it is not folded away.
    pub(crate) fn is_step(&self) -> bool {
        matches!(
            self,
            Self::Steps(_)
                | Self::Todo(_)
                | Self::Task(..)
                | Self::Working(_)
                | Self::Notice(_)
                | Self::Update(_)
        )
    }

    fn turn(&self, of: impl Fn(ItemId) -> Option<TurnId>) -> Option<TurnId> {
        match self {
            Self::User(id)
            | Self::Answer(id)
            | Self::Notice(id)
            | Self::Page(id)
            | Self::Todo(id)
            | Self::Flow(id)
            | Self::Update(id)
            | Self::Task(id, _) => of(*id),
            Self::Steps(ids) => of(ids[0]),
            Self::Working(turn)
            | Self::Since(turn)
            | Self::Ended(turn)
            | Self::OnItsOwn(turn)
            | Self::Compacts(turn)
            | Self::Worked(turn) => Some(*turn),
        }
    }
}

/// The key of the row that opens what a turn did.
pub(crate) fn worked(turn: TurnId) -> String {
    format!("worked-{turn}")
}

/// The key of the line that opens what the agent said on the way.
pub(crate) fn update(item: ItemId) -> String {
    format!("update-{item}")
}

/// Turns that are over show what was asked and answered. The way there is one line, unless it is `opened`. Only a
/// turn that the user stopped stays as it is while it is the newest.
pub(crate) fn fold(
    rows: Vec<Row>,
    turns: &[Turn],
    of: impl Fn(ItemId) -> Option<TurnId>,
    opened: impl Fn(&str) -> bool,
) -> Vec<Row> {
    let newest = turns.last().map(|it| it.id);
    let state = |turn: TurnId| turns.iter().find(|it| it.id == turn).map(|it| it.state);
    let is_over = |turn: TurnId| {
        let stays = newest == Some(turn) && state(turn) == Some(TurnState::Stopped);
        state(turn).is_some_and(|it| !it.is_active()) && !stays
    };
    let mut shown = Vec::with_capacity(rows.len());
    let mut rows = rows.into_iter().peekable();
    while let Some(first) = rows.next() {
        let turn = first.turn(&of);
        let mut group = vec![first];
        while let Some(row) = rows.next_if(|it| it.turn(&of) == turn) {
            group.push(row);
        }
        match turn.filter(|turn| is_over(*turn)) {
            Some(turn) => {
                let from = shown.len();
                fold_turn(group, turn, &opened, &mut shown);
                // The line about the whole turn says already that the user stopped it.
                let said = shown[from..].contains(&Row::Worked(turn));
                if said && state(turn) == Some(TurnState::Stopped) {
                    shown.pop_if(|it| matches!(it, Row::Ended(_)));
                }
            }
            None => shown.extend(group),
        }
    }
    shown
}

fn fold_turn(group: Vec<Row>, turn: TurnId, opened: impl Fn(&str) -> bool, shown: &mut Vec<Row>) {
    let is_answer = |it: &Row| matches!(it, Row::Answer(_));
    let end = group.iter().rposition(is_answer).map_or(0, |it| it + 1);
    let start = group[..end].iter().rposition(|it| !is_answer(it)).map_or(0, |it| it + 1);
    let stays = |place: usize, row: &Row| {
        (start..end).contains(&place)
            || matches!(
                row,
                Row::User(_)
                    | Row::OnItsOwn(_)
                    | Row::Compacts(_)
                    | Row::Ended(_)
                    | Row::Notice(_)
                    | Row::Page(_)
                    | Row::Flow(_)
            )
    };
    let open = opened(&worked(turn));
    let mut folded = false;
    for (place, row) in group.into_iter().enumerate() {
        let stays = stays(place, &row);
        if !stays && !folded {
            shown.push(Row::Worked(turn));
            folded = true;
        }
        if stays && !open && matches!(row, Row::User(_)) && shown.last() == Some(&Row::Worked(turn)) {
            // What the user wrote in between stays with what they wrote first.
            shown.insert(shown.len() - 1, row);
        } else if stays {
            shown.push(row);
        } else if open {
            let said = if let Row::Answer(id) = row { Some(id) } else { None };
            shown.extend(said.map(Row::Update));
            if said.is_none_or(|it| opened(&update(it))) {
                shown.push(row);
            }
        }
    }
}

/// The items as they are shown, those of a turn together: a subagent may go on in the background while the next turns
/// come. If the conversation is not `whole`, what is of a subagent that is still to come waits for it.
fn in_order(conversation: &Conversation, whole: bool) -> Vec<&Item> {
    let mut items: Vec<&Item> = conversation.items.iter().collect();
    if !whole {
        let tasks: HashSet<&str> = items.iter().filter_map(|it| task(it)).collect();
        items.retain(|it| parent(it).is_none_or(|it| tasks.contains(it)));
    }
    let places: HashMap<TurnId, usize> =
        conversation.turns.iter().enumerate().map(|(place, it)| (it.id, place)).collect();
    let place = |it: &&Item| places.get(&it.turn).copied().unwrap_or(usize::MAX);
    if !items.is_sorted_by_key(place) {
        items.sort_by_key(place);
    }
    items
}

/// The name of the call, if it began a subagent.
fn task(item: &Item) -> Option<&str> {
    match &item.kind {
        ItemKind::Tool(it) if it.class == ToolClass::Task => Some(&it.call),
        _ => None,
    }
}

/// The call of the subagent that did or said this.
fn parent(item: &Item) -> Option<&str> {
    match &item.kind {
        ItemKind::Tool(it) => it.parent.as_deref(),
        ItemKind::Said { parent, .. } => Some(parent),
        _ => None,
    }
}

/// The last thing the agent said before each message and in each turn that is over.
fn last_words(conversation: &Conversation, items: &[&Item]) -> HashSet<ItemId> {
    let mut last = HashSet::new();
    let mut said = None;
    let mut before = None;
    for item in items {
        if before.replace(item.turn).is_some_and(|it| it != item.turn) {
            last.extend(said.take());
        }
        match &item.kind {
            ItemKind::User { .. } => last.extend(said.take()),
            ItemKind::Text { text } if !text.trim().is_empty() => said = Some(item.id),
            _ => {}
        }
    }
    let works = conversation.turns.last().is_some_and(|it| it.state.is_active() && before == Some(it.id));
    last.extend(said.filter(|_| !works));
    last
}

/// `held` is a text of which nothing can be seen yet. If the conversation is not `whole`, its beginning is still to come.
pub(crate) fn rows(conversation: &Conversation, calls: Calls, held: Option<ItemId>, whole: bool) -> Vec<Row> {
    let items = in_order(conversation, whole);
    let last = if calls == Calls::Zen { last_words(conversation, &items) } else { HashSet::new() };
    let mut rows: Vec<Row> = Vec::new();
    let mut tasks: Vec<(&str, usize)> = Vec::new();
    let mut turns = conversation.turns.iter().peekable();
    if !whole && let Some(first) = items.first().map(|it| it.turn) {
        // How those before it ended is said once they are there.
        let from = conversation.turns.iter().position(|it| it.id == first).unwrap_or(0);
        turns = conversation.turns[from..].iter().peekable();
    }
    let mut busy = false;
    let active = conversation.turns.last().filter(|it| it.state.is_active()).map(|it| it.id);
    // Where the turn under way begins, or goes on after a message that came in between.
    let mut since = None;
    let mut sums_up = false;
    // No step was shown in the turn yet.
    let mut first = true;

    for (place, item) in items.iter().enumerate() {
        let starts_turn = place == 0 || items[place - 1].turn != item.turn;
        if starts_turn {
            while turns.peek().is_some_and(|turn| turn.id != item.turn) {
                let turn = turns.next().expect("just seen");
                end(&mut rows, turn);
            }
            sums_up = turns.peek().is_some_and(|it| only_compacts(it));
            let begins = if sums_up { Row::Compacts } else { Row::OnItsOwn };
            rows.extend(turns.peek().filter(|it| it.on_its_own).map(|it| begins(it.id)));
            since = (active == Some(item.turn)).then_some(rows.len());
            first = true;
        }
        busy = false;
        // Its one line says it all.
        if sums_up {
            since = None;
            continue;
        }
        let id = item.id;
        if calls.hides(&item.kind, last.contains(&id)) {
            continue;
        }
        match &item.kind {
            ItemKind::User { .. } => {
                rows.push(Row::User(id));
                since = since.map(|_| rows.len());
            }
            ItemKind::Text { text } => {
                busy = held != Some(id);
                if busy && !text.trim().is_empty() {
                    rows.push(Row::Answer(id));
                }
            }
            ItemKind::Thinking { done, .. } => {
                busy = !done;
                step(&mut rows, id, std::mem::take(&mut first));
            }
            ItemKind::Said { parent, .. } => {
                let owner = tasks.iter().find(|it| it.0 == parent);
                if let Some(Row::Task(_, children)) = owner.map(|it| &mut rows[it.1]) {
                    children.push(id);
                }
            }
            ItemKind::Notice { .. } | ItemKind::Retry(_) => rows.push(Row::Notice(id)),
            ItemKind::Page(_) => rows.push(Row::Page(id)),
            ItemKind::Flow(_) => rows.push(Row::Flow(id)),
            ItemKind::Tool(tool) => {
                busy = tool.state == ToolState::Running;
                let owner = tool.parent.as_deref().and_then(|parent| tasks.iter().find(|it| it.0 == parent));
                if let Some((_, row)) = owner {
                    if let Row::Task(_, children) = &mut rows[*row] {
                        children.push(id);
                    }
                    continue;
                }
                match tool.class {
                    ToolClass::Task => {
                        tasks.push((&tool.call, rows.len()));
                        rows.push(Row::Task(id, Vec::new()));
                    }
                    ToolClass::Todo => rows.push(Row::Todo(id)),
                    _ => step(&mut rows, id, std::mem::take(&mut first)),
                }
            }
            ItemKind::Unknown => {}
        }
    }
    // What a subagent does since an older turn says nothing about this one.
    busy &= items.last().is_some_and(|it| active == Some(it.turn));
    if let (Some(turn), Some(place)) = (active, since.filter(|_| calls != Calls::Zen)) {
        rows.insert(place, Row::Since(turn));
    }
    for turn in turns {
        match turn.state {
            TurnState::Starting | TurnState::Running | TurnState::Stopping
                if !busy && !only_compacts(turn) =>
            {
                rows.push(Row::Working(turn.id))
            }
            _ => end(&mut rows, turn),
        }
    }
    rows
}

fn step(rows: &mut Vec<Row>, id: ItemId, starts_turn: bool) {
    match rows.last_mut() {
        Some(Row::Steps(ids)) if !starts_turn => ids.push(id),
        _ => rows.push(Row::Steps(vec![id])),
    }
}

fn end(rows: &mut Vec<Row>, turn: &Turn) {
    let short = matches!(turn.state, TurnState::Failed | TurnState::Interrupted | TurnState::Stopped);
    if short && !only_compacts(turn) {
        rows.push(Row::Ended(turn.id));
    }
}

fn only_compacts(turn: &Turn) -> bool {
    turn.on_its_own && turn.compacts
}
