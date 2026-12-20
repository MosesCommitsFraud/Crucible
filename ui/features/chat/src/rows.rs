//! Which lines a conversation is shown as.

use crucible_proto::{Conversation, ItemId, ItemKind, ToolClass, ToolState, Turn, TurnId, TurnState};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    User(ItemId),
    Answer(ItemId),
    /// Thoughts and tools directly after one another.
    Steps(Vec<ItemId>),
    /// A subagent and what it did.
    Task(ItemId, Vec<ItemId>),
    Notice(ItemId),
    /// From here on, the agent worked without a message.
    OnItsOwn(TurnId),
    /// What a turn did on the way to its answer.
    Worked(TurnId),
    /// The agent works, but nothing shown so far says so.
    Working(TurnId),
    /// A turn that did not simply finish.
    Ended(TurnId),
    /// The files it changed.
    Changed(TurnId),
}

impl Row {
    /// Stays the same while the row grows.
    pub(crate) fn key(&self) -> String {
        match self {
            Self::User(id) | Self::Answer(id) | Self::Notice(id) | Self::Task(id, _) => id.to_string(),
            Self::Steps(ids) => ids[0].to_string(),
            Self::Working(turn) => format!("working-{turn}"),
            Self::Ended(turn) => format!("ended-{turn}"),
            Self::OnItsOwn(turn) => format!("own-{turn}"),
            Self::Worked(turn) => worked(*turn),
            Self::Changed(turn) => format!("changes-{turn}"),
        }
    }

    /// Whether this item is shown there, be it folded up.
    pub(crate) fn holds(&self, item: ItemId) -> bool {
        match self {
            Self::User(id) | Self::Answer(id) | Self::Notice(id) => *id == item,
            Self::Steps(ids) => ids.contains(&item),
            Self::Task(id, children) => *id == item || children.contains(&item),
            Self::OnItsOwn(_) | Self::Worked(_) | Self::Working(_) | Self::Ended(_) | Self::Changed(_) => {
                false
            }
        }
    }

    fn turn(&self, of: impl Fn(ItemId) -> Option<TurnId>) -> Option<TurnId> {
        match self {
            Self::User(id) | Self::Answer(id) | Self::Notice(id) | Self::Task(id, _) => of(*id),
            Self::Steps(ids) => of(ids[0]),
            Self::Working(turn)
            | Self::Ended(turn)
            | Self::OnItsOwn(turn)
            | Self::Worked(turn)
            | Self::Changed(turn) => Some(*turn),
        }
    }
}

/// The key of the row that opens an older turn.
pub(crate) fn worked(turn: TurnId) -> String {
    format!("worked-{turn}")
}

/// Turns that are over show what was asked and answered. The way there is one line, unless it is `opened`. The
/// newest one stays as it is while it has no answer, because then the way is all there is. What it `changed` comes
/// last.
pub(crate) fn fold(
    rows: Vec<Row>,
    turns: &[Turn],
    of: impl Fn(ItemId) -> Option<TurnId>,
    opened: impl Fn(TurnId) -> bool,
    changed: impl Fn(TurnId) -> bool,
) -> Vec<Row> {
    let newest = turns.last().map(|it| it.id);
    let is_over = |turn: TurnId, group: &[Row]| {
        let Some(state) = turns.iter().find(|it| it.id == turn).map(|it| it.state) else { return false };
        let answered = state == TurnState::Finished && matches!(group.last(), Some(Row::Answer(_)));
        !state.is_active() && (newest != Some(turn) || answered)
    };
    let mut shown = Vec::with_capacity(rows.len());
    let mut rows = rows.into_iter().peekable();
    while let Some(first) = rows.next() {
        let turn = first.turn(&of);
        let mut group = vec![first];
        while let Some(row) = rows.next_if(|it| it.turn(&of) == turn) {
            group.push(row);
        }
        match turn.filter(|turn| is_over(*turn, &group)) {
            Some(turn) => fold_turn(group, turn, opened(turn), &mut shown),
            None => shown.extend(group),
        }
        let ended = |turn: &TurnId| turns.iter().any(|it| it.id == *turn && !it.state.is_active());
        shown.extend(turn.filter(|it| ended(it) && changed(*it)).map(Row::Changed));
    }
    shown
}

fn fold_turn(group: Vec<Row>, turn: TurnId, opened: bool, shown: &mut Vec<Row>) {
    let is_answer = |it: &Row| matches!(it, Row::Answer(_));
    let end = group.iter().rposition(is_answer).map_or(0, |it| it + 1);
    let start = group[..end].iter().rposition(|it| !is_answer(it)).map_or(0, |it| it + 1);
    let stays = |place: usize, row: &Row| {
        (start..end).contains(&place) || matches!(row, Row::User(_) | Row::OnItsOwn(_) | Row::Ended(_))
    };
    let Some(first) = group.iter().enumerate().position(|(place, row)| !stays(place, row)) else {
        shown.extend(group);
        return;
    };
    for (place, row) in group.into_iter().enumerate() {
        if place == first {
            shown.push(Row::Worked(turn));
        }
        if opened || stays(place, &row) {
            shown.push(row);
        }
    }
}

pub(crate) fn rows(conversation: &Conversation) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut tasks: Vec<(&str, usize)> = Vec::new();
    let mut turns = conversation.turns.iter().peekable();
    let mut busy = false;

    for (place, item) in conversation.items.iter().enumerate() {
        let starts_turn = place == 0 || conversation.items[place - 1].turn != item.turn;
        if starts_turn {
            while turns.peek().is_some_and(|turn| turn.id != item.turn) {
                let turn = turns.next().expect("just seen");
                end(&mut rows, turn.id, turn.state);
            }
            rows.extend(turns.peek().filter(|it| it.on_its_own).map(|it| Row::OnItsOwn(it.id)));
        }
        busy = false;
        let id = item.id;
        match &item.kind {
            ItemKind::User { .. } => rows.push(Row::User(id)),
            ItemKind::Text { text } => {
                busy = true;
                if !text.trim().is_empty() {
                    rows.push(Row::Answer(id));
                }
            }
            ItemKind::Thinking { done, .. } => {
                busy = !done;
                step(&mut rows, id, starts_turn);
            }
            ItemKind::Notice { .. } => rows.push(Row::Notice(id)),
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
                    _ => step(&mut rows, id, starts_turn),
                }
            }
            ItemKind::Unknown => {}
        }
    }
    for turn in turns {
        match turn.state {
            TurnState::Starting | TurnState::Running | TurnState::Stopping if !busy => {
                rows.push(Row::Working(turn.id))
            }
            state => end(&mut rows, turn.id, state),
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

fn end(rows: &mut Vec<Row>, turn: TurnId, state: TurnState) {
    if matches!(state, TurnState::Failed | TurnState::Interrupted | TurnState::Stopped) {
        rows.push(Row::Ended(turn));
    }
}
