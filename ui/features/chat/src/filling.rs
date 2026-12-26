//! What fills the model's memory of a conversation, part by part. Follows the context view of OpenCode Desktop
//! (MIT, see `tools/licenses.toml`): what the provider says about itself is taken as it is, and the conversation
//! is estimated from its items and fitted into what is left.

use std::collections::BTreeMap;

use crucible_proto::{
    Context, FRESH, Item, ItemId, ItemKind, Share, ShareKind, Tool, ToolClass, TurnId, compacted_in,
};
use serde_json::Value;

use crate::Chat;

/// How many characters make a token, in prose and in code.
const PROSE: f32 = 4.0;
const CODE: f32 = 3.5;
/// Roughly what providers count for an image of the size they scale to.
const IMAGE: u64 = 1_500;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Files,
    Commands,
    Subagents,
    Web,
    Others,
    Images,
    Messages,
    Thoughts,
    System,
    Tools,
    Mcp,
    Agents,
    Rules,
    Skills,
    /// Known to be there, but not what it is.
    Rest,
}

impl Part {
    /// Whether it is there before anyone has said something.
    pub fn is_setup(self) -> bool {
        self >= Self::System
    }
}

/// One thing in a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece<'a> {
    pub name: &'a str,
    pub tokens: u64,
    /// Where it is in the conversation.
    pub item: Option<ItemId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bucket<'a> {
    pub part: Part,
    pub tokens: u64,
    /// The largest first.
    pub pieces: Vec<Piece<'a>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Filling<'a> {
    pub context: Context,
    /// The provider said how much it is in all. Otherwise all of it is estimated.
    pub measured: bool,
    /// The largest first.
    pub buckets: Vec<Bucket<'a>>,
}

/// How full the memory was at the end of a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub turn: TurnId,
    pub used: u64,
}

fn estimate(bytes: usize, per_token: f32) -> u64 {
    (bytes as f32 / per_token).ceil() as u64
}

/// How much is written in a tool's input, without the marks around it.
fn written(value: &Value) -> usize {
    match value {
        Value::String(text) => text.len(),
        Value::Array(list) => list.iter().map(written).sum(),
        Value::Object(fields) => fields.iter().map(|(key, value)| key.len() + written(value)).sum(),
        Value::Null => 0,
        _ => 4,
    }
}

fn of_tool(tool: &Tool, output: usize) -> (Part, u64) {
    let part = match tool.class {
        ToolClass::Read | ToolClass::Search | ToolClass::Edit => Part::Files,
        ToolClass::Command => Part::Commands,
        ToolClass::Web => Part::Web,
        ToolClass::Task => Part::Subagents,
        ToolClass::Todo | ToolClass::Other if tool.name == "Skill" => Part::Skills,
        ToolClass::Todo | ToolClass::Other => Part::Others,
    };
    let diff = tool.diff.as_ref().map_or(0, String::len);
    (part, estimate(written(&tool.input) + output + diff, CODE))
}

fn first_line(text: &str) -> &str {
    text.trim().lines().next().unwrap_or_default()
}

/// What one item takes up, and what it is called.
fn of_item<'a>(item: &'a Item, left_out: &BTreeMap<ItemId, u64>) -> Vec<(Part, Piece<'a>)> {
    let piece = |part, name, tokens| (part, Piece { name, tokens, item: Some(item.id) });
    match &item.kind {
        ItemKind::User { text, attachments } => attachments
            .iter()
            .map(|it| {
                if it.image {
                    piece(Part::Images, &it.name, IMAGE)
                } else {
                    // The agent only gets the path and reads the file by itself.
                    piece(Part::Messages, &it.name, estimate(it.path.len(), PROSE))
                }
            })
            .chain([piece(Part::Messages, first_line(text), estimate(text.len(), PROSE))])
            .collect(),
        ItemKind::Text { text } => {
            vec![piece(Part::Messages, first_line(text), estimate(text.len(), PROSE))]
        }
        ItemKind::Thinking { text, .. } => {
            let name = heading(text).unwrap_or_else(|| first_line(text));
            vec![piece(Part::Thoughts, name, estimate(text.len(), PROSE))]
        }
        // What a subagent does stays in its own memory.
        ItemKind::Tool(tool) if tool.parent.is_none() => {
            let (part, tokens) =
                of_tool(tool, left_out.get(&item.id).map_or(tool.output.len(), |it| *it as usize));
            let name = if tool.title.is_empty() { &tool.name } else { &tool.title };
            vec![piece(part, name, tokens)]
        }
        ItemKind::Flow(flow) => {
            vec![piece(Part::Subagents, &flow.name, estimate(flow.script.len(), CODE))]
        }
        _ => Vec::new(),
    }
}

fn of_share(share: &Share) -> Part {
    match share.kind {
        ShareKind::System => Part::System,
        ShareKind::Tools => Part::Tools,
        ShareKind::Mcp => Part::Mcp,
        ShareKind::Agents => Part::Agents,
        ShareKind::Rules => Part::Rules,
        ShareKind::Skills => Part::Skills,
        ShareKind::Other => Part::Rest,
    }
}

fn add<'a>(
    buckets: &mut Vec<Bucket<'a>>,
    part: Part,
    tokens: u64,
    pieces: impl IntoIterator<Item = Piece<'a>>,
) {
    let at = buckets.iter().position(|it| it.part == part).unwrap_or_else(|| {
        buckets.push(Bucket { part, tokens: 0, pieces: Vec::new() });
        buckets.len() - 1
    });
    buckets[at].tokens += tokens;
    buckets[at].pieces.extend(pieces.into_iter().filter(|it| !it.name.is_empty()));
}

fn scale(tokens: u64, by: f64) -> u64 {
    (tokens as f64 * by).round() as u64
}

/// Fits the conversation into what the provider counted, and names what stays over.
pub(crate) fn fill<'a>(
    context: Option<Context>,
    setup: &'a [Share],
    items: &'a [Item],
    left_out: &BTreeMap<ItemId, u64>,
) -> Option<Filling<'a>> {
    let summed_up = |it: &Item| matches!(&it.kind, ItemKind::Notice { text } if compacted_in(text).is_some() || text == FRESH);
    let start = items.iter().rposition(summed_up).map_or(0, |it| it + 1);
    let mut said: Vec<_> =
        items[start..].iter().flat_map(|it| of_item(it, left_out)).filter(|it| it.1.tokens > 0).collect();
    let brought: u64 = setup.iter().map(|it| it.tokens).sum();
    let mut estimated: u64 = said.iter().map(|it| it.1.tokens).sum();
    let measured = context.is_some_and(|it| it.used > 0);
    if !measured && brought + estimated == 0 {
        return None;
    }
    let used = context.map_or(0, |it| it.used);
    if measured && estimated > used.saturating_sub(brought) {
        // Providers drop older output by themselves, and characters are only a guess.
        let by = used.saturating_sub(brought) as f64 / estimated as f64;
        said.iter_mut().for_each(|it| it.1.tokens = scale(it.1.tokens, by));
        estimated = said.iter().map(|it| it.1.tokens).sum();
    }
    let mut buckets = Vec::new();
    for share in setup {
        let pieces = share.pieces.iter().map(|it| Piece { name: &it.name, tokens: it.tokens, item: None });
        add(&mut buckets, of_share(share), share.tokens, pieces);
    }
    for (part, piece) in said {
        add(&mut buckets, part, piece.tokens, [piece]);
    }
    let rest = if measured { used.saturating_sub(brought + estimated) } else { 0 };
    if rest > 0 {
        add(&mut buckets, Part::Rest, rest, []);
    }
    buckets.retain(|it| it.tokens > 0);
    buckets.iter_mut().for_each(|it| it.pieces.sort_by_key(|it| std::cmp::Reverse(it.tokens)));
    buckets.sort_by_key(|it| std::cmp::Reverse(it.tokens));
    let used = if measured { used } else { brought + estimated };
    Some(Filling {
        context: Context {
            used,
            size: context.and_then(|it| it.size),
            compacts: context.and_then(|it| it.compacts),
        },
        measured,
        buckets,
    })
}

impl Chat {
    /// What fills the model's memory now. `None` without a conversation.
    pub fn filling(&self) -> Option<Filling<'_>> {
        let conversation = &self.conversation.as_ref()?.1;
        let mut usages = conversation.turns.iter().rev().filter_map(|it| it.usage.as_ref());
        let setup = usages.find(|it| !it.setup.is_empty()).map_or(&[][..], |it| &it.setup);
        fill(self.context(), setup, &conversation.items, &conversation.left_out)
    }

    /// How full it was after each turn, the latest last.
    pub fn levels(&self) -> Vec<Level> {
        let turns = self.conversation.as_ref().map_or(&[][..], |it| &it.1.turns);
        let level = |it: &crucible_proto::Turn| {
            Some(Level { turn: it.id, used: it.usage.as_ref()?.context.filter(|it| it.used > 0)?.used })
        };
        turns.iter().filter_map(level).collect()
    }

    /// How much of what the model read came from the provider's cache, of 1. `None` if nothing is known.
    pub fn cached(&self) -> Option<f32> {
        let turns = &self.conversation.as_ref()?.1.turns;
        let sum = |of: fn(&crucible_proto::Usage) -> u64| -> u64 {
            turns.iter().filter_map(|it| it.usage.as_ref()).map(of).sum()
        };
        let read = sum(|it| it.cache_read);
        let all = read + sum(|it| it.input) + sum(|it| it.cache_write);
        (read > 0).then(|| read as f32 / all as f32)
    }

    pub fn last_turn(&self) -> Option<&crucible_proto::Turn> {
        self.conversation.as_ref()?.1.turns.last()
    }

    /// The first thing said in a turn, to go there.
    pub fn first_of(&self, turn: TurnId) -> Option<ItemId> {
        self.items().iter().find(|it| it.turn == turn).map(|it| it.id)
    }
}

/// The last heading of some thoughts: a Markdown heading or a line that is bold as a whole.
pub(crate) fn heading(thoughts: &str) -> Option<&str> {
    thoughts.lines().rev().find_map(|line| {
        let line = line.trim();
        let heading = match line.strip_prefix('#') {
            Some(rest) => rest.trim_start_matches('#').strip_prefix(' ')?,
            None => line.strip_prefix("**")?.strip_suffix("**")?,
        };
        let heading = heading.trim();
        (!heading.is_empty() && !heading.contains("**")).then_some(heading)
    })
}

#[cfg(test)]
mod tests {
    use crucible_proto::{ThreadId, ToolState};

    use super::*;

    fn item(kind: ItemKind) -> Item {
        let (thread, turn) = (ThreadId::new(), TurnId::new());
        Item { id: ItemId::new(), thread, turn, started: None, ended: None, kind }
    }

    fn said(length: usize) -> Item {
        item(ItemKind::Text { text: "a".repeat(length) })
    }

    fn tool(class: ToolClass, length: usize, parent: Option<&str>) -> Item {
        item(ItemKind::Tool(Tool {
            call: "c".into(),
            name: "Tool".into(),
            class,
            title: "src/main.rs".into(),
            input: Value::Null,
            output: "a".repeat(length),
            diff: None,
            state: ToolState::Done,
            parent: parent.map(str::to_owned),
            images: Vec::new(),
        }))
    }

    fn told(filling: &Filling<'_>) -> Vec<(Part, u64)> {
        filling.buckets.iter().map(|it| (it.part, it.tokens)).collect()
    }

    fn share(kind: ShareKind, tokens: u64) -> Share {
        Share { kind, tokens, pieces: Vec::new() }
    }

    #[test]
    fn what_is_not_known_is_named_as_such() {
        let items = [said(400), tool(ToolClass::Read, 700, None), tool(ToolClass::Read, 9_000, Some("c"))];
        let setup = [share(ShareKind::System, 300)];
        let full = Some(Context { used: 1_000, size: Some(2_000), compacts: None });
        let filling = fill(full, &setup, &items, &BTreeMap::new()).unwrap();
        let parts = [(Part::Rest, 400), (Part::System, 300), (Part::Files, 200), (Part::Messages, 100)];
        assert_eq!(told(&filling), parts);
        assert_eq!(filling.buckets[2].pieces[0].item, Some(items[1].id));
    }

    #[test]
    fn the_parts_never_are_more_than_the_whole() {
        let items = [said(4_000), tool(ToolClass::Command, 10_500, None)];
        let setup = [share(ShareKind::Skills, 200)];
        let filling =
            fill(Some(Context { used: 1_000, size: None, compacts: None }), &setup, &items, &BTreeMap::new())
                .unwrap();
        let parts = [(Part::Commands, 600), (Part::Skills, 200), (Part::Messages, 200)];
        assert_eq!(told(&filling), parts);
    }

    #[test]
    fn only_what_came_after_a_summary_counts() {
        let notice = item(ItemKind::Notice { text: crucible_proto::COMPACTED.into() });
        let items = [said(8_000), notice, said(40)];
        let filling = fill(None, &[], &items, &BTreeMap::new()).unwrap();
        assert!(!filling.measured);
        assert_eq!((told(&filling), filling.context.used), (vec![(Part::Messages, 10)], 10));
        assert!(fill(None, &[], &[], &BTreeMap::new()).is_none());
    }

    #[test]
    fn what_belongs_together_is_one_part() {
        let mut skill = tool(ToolClass::Other, 70, None);
        if let ItemKind::Tool(tool) = &mut skill.kind {
            tool.name = "Skill".into();
        }
        let items = [skill];
        let setup = [share(ShareKind::Skills, 30), share(ShareKind::Mcp, 5), share(ShareKind::Mcp, 6)];
        let filling =
            fill(Some(Context { used: 61, size: None, compacts: None }), &setup, &items, &BTreeMap::new())
                .unwrap();
        assert_eq!(told(&filling), [(Part::Skills, 50), (Part::Mcp, 11)]);
    }
}
