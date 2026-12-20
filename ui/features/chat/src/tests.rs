use crucible_proto::{
    Context, Conversation, Event, Item, ItemId, ItemKind, RequestId, ThreadId, Tool, ToolClass, ToolState,
    Turn, TurnId, TurnState, Usage,
};

use crate::rows::{Row, fold, rows};
use crate::view::{duration, end_of, heading};
use crate::{Chat, Mark};

struct Talk {
    thread: ThreadId,
    conversation: Conversation,
}

impl Talk {
    fn new() -> Self {
        Self {
            thread: ThreadId::new(),
            conversation: Conversation { seq: 0, turns: Vec::new(), items: Vec::new() },
        }
    }

    fn turn(&mut self, state: TurnState) -> TurnId {
        let id = TurnId::new();
        self.conversation.turns.push(Turn {
            id,
            thread: self.thread,
            state,
            started: 0,
            ended: None,
            usage: None,
            error: None,
            on_its_own: false,
            shared: false,
            at: None,
            compacts: false,
            using: None,
        });
        id
    }

    fn add(&mut self, kind: ItemKind) -> ItemId {
        let id = ItemId::new();
        let turn = self.conversation.turns.last().unwrap().id;
        self.conversation.items.push(Item {
            id,
            thread: self.thread,
            turn,
            started: None,
            ended: None,
            kind,
        });
        id
    }

    fn rows(&self) -> Vec<Row> {
        rows(&self.conversation)
    }
}

fn user(text: &str) -> ItemKind {
    ItemKind::User { text: text.into(), attachments: Vec::new() }
}

fn answer(text: &str) -> ItemKind {
    ItemKind::Text { text: text.into() }
}

fn thought(done: bool) -> ItemKind {
    ItemKind::Thinking { text: "hm".into(), done }
}

fn tool(call: &str, class: ToolClass, state: ToolState) -> Tool {
    Tool {
        call: call.into(),
        name: "tool".into(),
        class,
        title: call.into(),
        input: Default::default(),
        output: String::new(),
        diff: None,
        state,
        parent: None,
    }
}

#[test]
fn steps_are_grouped_only_when_nothing_is_said_between_them() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Finished);
    let said = talk.add(user("go"));
    let first = vec![
        talk.add(thought(true)),
        talk.add(ItemKind::Tool(tool("a", ToolClass::Read, ToolState::Done))),
        talk.add(ItemKind::Tool(tool("b", ToolClass::Command, ToolState::Failed))),
    ];
    let between = talk.add(answer("now I know"));
    let second = vec![
        talk.add(ItemKind::Tool(tool("c", ToolClass::Edit, ToolState::Done))),
        talk.add(ItemKind::Tool(tool("d", ToolClass::Search, ToolState::Done))),
    ];
    let said_back = talk.add(answer("done"));
    assert_eq!(
        talk.rows(),
        [
            Row::User(said),
            Row::Steps(first),
            Row::Answer(between),
            Row::Steps(second),
            Row::Answer(said_back),
        ]
    );
}

#[test]
fn a_turn_that_is_over_shows_only_its_answer_until_it_is_opened() {
    let mut talk = Talk::new();
    let old = talk.turn(TurnState::Finished);
    let asked = talk.add(user("one"));
    let step = talk.add(ItemKind::Tool(tool("a", ToolClass::Command, ToolState::Done)));
    let between = talk.add(answer("first I look"));
    let steered = talk.add(user("look there too"));
    let change = talk.add(ItemKind::Tool(tool("b", ToolClass::Command, ToolState::Done)));
    let answered = talk.add(answer("done"));
    let shown = |talk: &Talk, opened: bool| {
        let items = &talk.conversation.items;
        let of = |id| items.iter().find(|it| it.id == id).map(|it| it.turn);
        fold(talk.rows(), &talk.conversation.turns, of, |_| opened, |_| false)
    };
    let folded = [Row::User(asked), Row::Worked(old), Row::User(steered), Row::Answer(answered)];
    assert_eq!(shown(&talk, false), folded);
    // Without an answer, the way is all there is to see. And while it works, it is what matters.
    for state in [TurnState::Failed, TurnState::Running] {
        talk.conversation.turns[0].state = state;
        assert_eq!(shown(&talk, false), talk.rows());
    }
    talk.conversation.turns[0].state = TurnState::Finished;

    let quick = talk.turn(TurnState::Finished);
    let thanks = talk.add(user("thanks"));
    let welcome = talk.add(answer("gladly"));
    talk.turn(TurnState::Running);
    let next = talk.add(user("two"));
    let rest = [Row::User(thanks), Row::Answer(welcome), Row::User(next)];
    assert_eq!(shown(&talk, false)[..7], [&folded[..], &rest[..]].concat());
    let opened = [
        Row::User(asked),
        Row::Worked(old),
        Row::Steps(vec![step]),
        Row::Answer(between),
        Row::User(steered),
        Row::Steps(vec![change]),
        Row::Answer(answered),
    ];
    assert_eq!(shown(&talk, true)[..7], opened);
    assert!(!shown(&talk, true).contains(&Row::Worked(quick)), "there is nothing to open");
}

#[test]
fn a_subagent_keeps_its_steps_and_is_never_grouped() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Running);
    let task = talk.add(ItemKind::Tool(tool("task", ToolClass::Task, ToolState::Running)));
    let outside = talk.add(ItemKind::Tool(tool("x", ToolClass::Command, ToolState::Done)));
    let inside = Tool { parent: Some("task".into()), ..tool("y", ToolClass::Read, ToolState::Running) };
    let inside = talk.add(ItemKind::Tool(inside));
    assert_eq!(talk.rows(), [Row::Task(task, vec![inside]), Row::Steps(vec![outside])]);
}

#[test]
fn a_silent_turn_shows_that_it_works_and_a_failed_one_that_it_failed() {
    let mut talk = Talk::new();
    let failed = talk.turn(TurnState::Failed);
    let first = talk.add(user("one"));
    let working = talk.turn(TurnState::Running);
    let second = talk.add(user("two"));
    assert_eq!(talk.rows(), [Row::User(first), Row::Ended(failed), Row::User(second), Row::Working(working)]);

    let text = talk.add(answer("now it streams"));
    assert_eq!(talk.rows().last(), Some(&Row::Answer(text)));
    talk.conversation.turns[1].state = TurnState::Finished;
    assert_eq!(talk.rows().len(), 4);

    let own = talk.turn(TurnState::Finished);
    talk.conversation.turns[2].on_its_own = true;
    let text = talk.add(answer("the build is done"));
    assert_eq!(talk.rows()[4..], [Row::OnItsOwn(own), Row::Answer(text)]);
}

#[test]
fn a_row_keeps_its_key_while_it_grows() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Running);
    talk.add(ItemKind::Tool(tool("a", ToolClass::Read, ToolState::Done)));
    let before = talk.rows()[0].key();
    talk.add(ItemKind::Tool(tool("b", ToolClass::Read, ToolState::Running)));
    assert_eq!(talk.rows()[0].key(), before);
}

#[test]
fn only_events_of_the_open_conversation_count() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Running);
    let id = talk.add(answer("a"));
    let mut chat = Chat::default();
    chat.show(talk.thread, talk.conversation.clone());
    let append = |thread| Event::Append { thread, item: id, text: "b".into() };
    assert!(!chat.apply(1, &append(ThreadId::new())));
    assert!(chat.apply(1, &append(talk.thread)));
    assert!(matches!(&chat.item(id).unwrap().kind, ItemKind::Text { text } if text == "ab"));

    // What was opened by hand survives a reconnect, but not another conversation.
    chat.toggle("row", false);
    chat.show(talk.thread, talk.conversation.clone());
    assert!(chat.is_open("row", false));
    chat.show(ThreadId::new(), talk.conversation.clone());
    assert!(!chat.is_open("row", false));
}

#[test]
fn a_question_takes_one_answer_unless_it_allows_more() {
    let mut chat = Chat::default();
    let id = RequestId::new();
    chat.choose((id, 1, 2), "a", false);
    chat.choose((id, 1, 2), "b", false);
    assert_eq!(chat.chosen[&id], [vec![], vec!["b".to_owned()]]);
    chat.choose((id, 0, 2), "a", true);
    chat.choose((id, 0, 2), "c", true);
    chat.choose((id, 0, 2), "a", true);
    assert_eq!(chat.chosen[&id][0], ["c"]);
}

#[test]
fn headings_paths_and_long_output_are_cut_correctly() {
    assert_eq!(heading("**Plan**\ntext\n## Next step\nmore **bold** text"), Some("Next step"));
    assert_eq!(heading("**Plan**\nabc"), Some("Plan"));
    assert_eq!(heading("#!/bin/sh\n#hash"), None);
    assert_eq!(end_of("ää\nbc", 5), "bc");
    assert_eq!(end_of("abc", 5), "abc");
}

#[test]
fn times_are_short_to_read() {
    let of = |seconds: u64| duration(seconds * 1000);
    assert_eq!(duration(999), None);
    assert_eq!(of(1).unwrap(), "1 s");
    assert_eq!(of(60).unwrap(), "1 min");
    assert_eq!(of(125).unwrap(), "2 min 5 s");
    assert_eq!(of(3600).unwrap(), "1 h");
    assert_eq!(of(3720).unwrap(), "1 h 2 min");
}

#[test]
fn the_state_of_the_work_comes_from_the_conversation() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Finished);
    let list = |output: &str| {
        ItemKind::Tool(Tool { output: output.into(), ..tool("plan", ToolClass::Todo, ToolState::Done) })
    };
    talk.add(list("- [x] Read"));
    talk.add(list("- [x] Read\n- [~] Write\n- [ ] Test"));
    let mut chat = Chat::default();
    chat.show(talk.thread, talk.conversation.clone());
    let marks = |chat: &Chat| chat.todos().iter().map(|it| it.mark).collect::<Vec<_>>();
    assert_eq!(marks(&chat), [Mark::Done, Mark::Current, Mark::Open]);

    talk.add(list("- [x] Read\n- [x] Write\n- [x] Test"));
    chat.show(talk.thread, talk.conversation.clone());
    assert_eq!(marks(&chat).len(), 3);
    // Old news in the next turn.
    talk.turn(TurnState::Running);
    let running = |call: &str, class| tool(call, class, ToolState::Running);
    talk.add(ItemKind::Tool(running("a", ToolClass::Task)));
    talk.add(ItemKind::Tool(Tool { parent: Some("a".into()), ..running("b", ToolClass::Read) }));
    talk.add(ItemKind::Tool(running("c", ToolClass::Task)));
    chat.show(talk.thread, talk.conversation.clone());
    assert!(chat.todos().is_empty());
    let agents = chat.agents(0);
    assert_eq!(agents.iter().map(|it| it.call).collect::<Vec<_>>(), ["a", "c"]);
    assert_eq!((agents[0].step, agents[1].step), (Some("b"), None));
}

#[test]
fn the_context_is_what_the_last_turn_said_that_knew_it() {
    let mut talk = Talk::new();
    let context = |talk: &Talk| {
        let mut chat = Chat::default();
        chat.show(talk.thread, talk.conversation.clone());
        chat.context()
    };
    assert_eq!(context(&talk), None);
    for used in [10, 20] {
        talk.turn(TurnState::Finished);
        let usage = Usage { context: Some(Context { used, size: Some(100) }), ..Usage::default() };
        talk.conversation.turns.last_mut().unwrap().usage = Some(usage);
    }
    talk.turn(TurnState::Running);
    assert_eq!(context(&talk), Some(Context { used: 20, size: Some(100) }));
}

#[test]
fn an_answer_is_found_only_by_what_it_shows() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Finished);
    let said = talk.add(user("look at the docs"));
    let shown = talk.add(answer("See [the docs](https://example.org/docs) and **bold** words."));
    let mut chat = Chat::default();
    chat.show(talk.thread, talk.conversation.clone());
    let found = |chat: &mut Chat, words: &str| {
        chat.look_for(words);
        [said, shown].map(|it| chat.found_in(it).is_some())
    };
    assert_eq!(found(&mut chat, "docs"), [true, true]);
    // The address of a link and the stars around a word are not shown, so they are not found.
    assert_eq!(found(&mut chat, "example.org"), [false, false]);
    assert_eq!(found(&mut chat, "**bold"), [false, false]);
    assert_eq!(found(&mut chat, "bold words"), [false, true]);
}

#[test]
fn a_turn_that_is_over_ends_with_what_it_changed() {
    let mut talk = Talk::new();
    let turn = talk.turn(TurnState::Running);
    let edit = |title: &str, patch: &str, state| {
        ItemKind::Tool(Tool {
            title: title.into(),
            diff: Some(patch.into()),
            ..tool(title, ToolClass::Edit, state)
        })
    };
    let small = "--- a/a.rs\n+++ b/a.rs\n@@ -1 +1 @@\n-x\n+y\n";
    let new = "--- /dev/null\n+++ b/b.rs\n@@ -0,0 +1,4 @@\n+1\n+2\n+3\n+4\n";
    talk.add(edit("a.rs", small, ToolState::Done));
    talk.add(edit("b.rs", new, ToolState::Done));
    talk.add(edit("a.rs", small, ToolState::Done));
    talk.add(edit("c.rs", small, ToolState::Failed));
    talk.add(answer("done"));
    let mut chat = Chat::default();
    chat.show(talk.thread, talk.conversation.clone());
    // While it works there is more to come.
    assert!(!chat.rows.contains(&Row::Changed(turn)));

    talk.conversation.turns[0].state = TurnState::Finished;
    chat.show(talk.thread, talk.conversation.clone());
    assert_eq!(chat.rows.last(), Some(&Row::Changed(turn)));
    let files: Vec<_> =
        chat.changed[&turn].iter().map(|it| (it.path.as_str(), it.added, it.removed)).collect();
    // The same file twice is one, and a refused edit changed nothing. With the same size, the first comes first.
    assert_eq!(files, [("a.rs", 2, 2), ("b.rs", 4, 0)]);
}
