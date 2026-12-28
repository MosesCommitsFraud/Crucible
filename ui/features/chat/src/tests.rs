use crucible_kit::{Dots, ENGLISH, GERMAN};
use crucible_proto::{
    COMPACTED, COMPACTS_FIRST, Context, Conversation, Event, Flow, HtmlPage, Item, ItemId, ItemKind,
    RequestId, ThreadId, Tool, ToolClass, ToolState, Turn, TurnId, TurnState, Usage,
};

use crate::filling::heading;
use crate::opened::end_of;
use crate::rows::{Calls, Row, fold, rows};
use crate::steps::summary;
use crate::{Bookmark, Chat, Mark, Pace};

struct Talk {
    thread: ThreadId,
    conversation: Conversation,
}

impl Talk {
    fn new() -> Self {
        Self { thread: ThreadId::new(), conversation: Conversation::default() }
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
            fresh: false,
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
        rows(&self.conversation, Calls::All, None, true)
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
        images: Vec::new(),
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
        fold(talk.rows(), &talk.conversation.turns, of, |_| opened)
    };
    // Both messages of the user stand together, and one line below them holds the way there.
    let folded = [Row::User(asked), Row::User(steered), Row::Worked(old), Row::Answer(answered)];
    assert_eq!(shown(&talk, false), folded);
    // While it works, the way is what matters.
    talk.conversation.turns[0].state = TurnState::Running;
    assert_eq!(shown(&talk, false), talk.rows());
    // What went wrong is said as well.
    talk.conversation.turns[0].state = TurnState::Failed;
    assert_eq!(shown(&talk, false), [&folded[..], &[Row::Ended(old)]].concat());
    // A stopped turn stays as it is until the next one. Then its line says that it was stopped.
    talk.conversation.turns[0].state = TurnState::Stopped;
    assert_eq!(shown(&talk, false), talk.rows());
    let quick = talk.turn(TurnState::Finished);
    assert_eq!(shown(&talk, false), folded);
    talk.conversation.turns[0].state = TurnState::Finished;

    let thanks = talk.add(user("thanks"));
    let welcome = talk.add(answer("gladly"));
    let rest = [Row::User(thanks), Row::Answer(welcome)];
    assert_eq!(shown(&talk, false), [&folded[..], &rest].concat());
    let opened = [
        Row::User(asked),
        Row::Worked(old),
        Row::Steps(vec![step]),
        Row::Update(between),
        Row::Answer(between),
        Row::User(steered),
        Row::Steps(vec![change]),
        Row::Answer(answered),
    ];
    assert_eq!(shown(&talk, true)[..8], opened);
    assert!(!shown(&talk, true).contains(&Row::Worked(quick)), "there is nothing to open");
}

#[test]
fn what_was_done_is_summed_up_by_what_matters_most() {
    let tools = [
        tool("a.rs", ToolClass::Read, ToolState::Done),
        tool("b.rs", ToolClass::Read, ToolState::Done),
        tool("b.rs", ToolClass::Edit, ToolState::Done),
        tool("b.rs", ToolClass::Edit, ToolState::Done),
        tool("test", ToolClass::Command, ToolState::Done),
        tool("mail", ToolClass::Other, ToolState::Done),
    ];
    let said = |tools: &[Tool], texts| summary(&tools.iter().collect::<Vec<_>>(), texts);
    assert_eq!(said(&tools[..2], &ENGLISH), "Read 2 files");
    assert_eq!(said(&tools[..3], &ENGLISH), "Read 2 files and changed 1 file");
    assert_eq!(said(&tools, &ENGLISH), "Changed 1 file, ran 1 command, and performed 3 other actions");
    assert_eq!(
        said(&tools, &GERMAN),
        "1 Datei geändert, 1 Befehl ausgeführt und 3 weitere Aktionen ausgeführt"
    );
}

#[test]
fn a_subagent_keeps_its_steps_and_is_never_grouped() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Running);
    let task = talk.add(ItemKind::Tool(tool("task", ToolClass::Task, ToolState::Running)));
    let outside = talk.add(ItemKind::Tool(tool("x", ToolClass::Command, ToolState::Done)));
    let inside = Tool { parent: Some("task".into()), ..tool("y", ToolClass::Read, ToolState::Running) };
    let inside = talk.add(ItemKind::Tool(inside));
    let turn = talk.conversation.turns[0].id;
    assert_eq!(talk.rows(), [Row::Since(turn), Row::Task(task, vec![inside]), Row::Steps(vec![outside])]);
}

/// Two turns, and a subagent of the first one that goes on during the second. With its steps, the early and the late one.
fn left_behind() -> (Talk, ItemId, [ItemId; 2]) {
    let mut talk = Talk::new();
    let first = talk.turn(TurnState::Finished);
    talk.add(user("one"));
    let task = talk.add(ItemKind::Tool(tool("task", ToolClass::Task, ToolState::Done)));
    let step = |name: &str, state| {
        ItemKind::Tool(Tool { parent: Some("task".into()), ..tool(name, ToolClass::Command, state) })
    };
    let early = talk.add(step("early", ToolState::Failed));
    talk.add(answer("It looks around"));
    talk.turn(TurnState::Running);
    talk.add(user("two"));
    talk.add(answer("Meanwhile"));
    let late = talk.add(step("late", ToolState::Running));
    talk.conversation.items.last_mut().unwrap().turn = first;
    (talk, task, [early, late])
}

#[test]
fn what_a_subagent_does_later_stands_with_it_and_not_in_the_next_turn() {
    let (mut talk, task, steps) = left_behind();
    let (first, second) = (talk.conversation.turns[0].id, talk.conversation.turns[1].id);
    let ids: Vec<_> = talk.conversation.items.iter().map(|it| it.id).collect();
    let before = [Row::User(ids[0]), Row::Task(task, steps.to_vec()), Row::Answer(ids[3])];
    let now = [Row::User(ids[4]), Row::Since(second), Row::Answer(ids[5])];
    assert_eq!(talk.rows(), [&before[..], &now].concat());
    let last = rows(&talk.conversation, Calls::Zen, None, true);
    assert_eq!(last, [&before[..1], &before[2..], &now[..1], &[Row::Working(second)]].concat());

    // It says nothing of what the agent itself is at, or writes.
    let mut chat = Chat::default();
    chat.show(talk.thread, talk.conversation.clone());
    assert_eq!(chat.newest().map(|it| it.id), Some(ids[5]));
    assert_eq!(chat.doing(&ENGLISH), None);
    assert_eq!(chat.remarks().count(), 0);
    let silent = talk.conversation.items.remove(5);
    assert_eq!(talk.rows().last(), Some(&Row::Working(second)));

    // The end of a long conversation may begin after the call that began it.
    talk.conversation.items.push(silent);
    let [end, _] = talk.split(4);
    let shown = rows(&end, Calls::All, None, false);
    assert_eq!(shown, now);
    assert!(end.items.iter().any(|it| it.turn == first));
}

#[test]
fn what_a_subagent_changes_later_counts_to_the_turn_it_began_in() {
    let (mut talk, task, steps) = left_behind();
    let (first, second) = (talk.conversation.turns[0].id, talk.conversation.turns[1].id);
    let edit = Tool { parent: Some("task".into()), ..tool("edit", ToolClass::Edit, ToolState::Done) };
    talk.add(ItemKind::Tool(edit));
    talk.conversation.items.last_mut().unwrap().turn = first;
    let mut chat = Chat::default();
    chat.show(talk.thread, talk.conversation.clone());
    assert_eq!(chat.changed_in(first).files.len(), 1);
    assert_eq!(chat.changed_in(second).files.len(), 0);
    let work = chat.of_agent(task, true).unwrap();
    assert!(steps.iter().all(|id| work.items.iter().any(|it| it.id == *id)));
}

#[test]
fn a_silent_turn_shows_that_it_works_and_a_failed_one_that_it_failed() {
    let mut talk = Talk::new();
    let failed = talk.turn(TurnState::Failed);
    let first = talk.add(user("one"));
    let working = talk.turn(TurnState::Running);
    let second = talk.add(user("two"));
    let before = [Row::User(first), Row::Ended(failed), Row::User(second), Row::Since(working)];
    assert_eq!(talk.rows(), [&before[..], &[Row::Working(working)]].concat());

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
fn a_summary_nobody_asked_for_is_one_line() {
    let mut talk = Talk::new();
    let turn = talk.turn(TurnState::Running);
    (talk.conversation.turns[0].on_its_own, talk.conversation.turns[0].compacts) = (true, true);
    talk.add(ItemKind::Notice { text: COMPACTS_FIRST.into() });
    assert_eq!(talk.rows(), [Row::Compacts(turn)]);
    talk.add(ItemKind::Notice { text: COMPACTED.into() });
    for state in [TurnState::Finished, TurnState::Failed, TurnState::Stopped] {
        talk.conversation.turns[0].state = state;
        assert_eq!(talk.rows(), [Row::Compacts(turn)]);
    }
}

#[test]
fn a_row_keeps_its_key_while_it_grows() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Running);
    talk.add(ItemKind::Tool(tool("a", ToolClass::Read, ToolState::Done)));
    let before = talk.rows()[1].key();
    talk.add(ItemKind::Tool(tool("b", ToolClass::Read, ToolState::Running)));
    assert_eq!(talk.rows()[1].key(), before);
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
    chat.turn_to_question(id, 1);
    chat.choose(id, "a", false);
    chat.choose(id, "b", false);
    assert_eq!((chat.chosen(id, 0), chat.chosen(id, 1)), (&[][..], &["b".to_owned()][..]));
    chat.turn_to_question(id, 0);
    for label in ["a", "c", "a"] {
        chat.choose(id, label, true);
    }
    assert_eq!(chat.chosen(id, 0), ["c"]);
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
    // It reads, and the other one has not begun with anything.
    assert_eq!((agents[0].does, agents[1].does), (Dots::Look, Dots::Think));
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
        let usage =
            Usage { context: Some(Context { used, size: Some(100), compacts: None }), ..Usage::default() };
        talk.conversation.turns.last_mut().unwrap().usage = Some(usage);
    }
    talk.turn(TurnState::Running);
    assert_eq!(context(&talk), Some(Context { used: 20, size: Some(100), compacts: None }));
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
fn a_message_of_another_agent_is_found_only_by_what_it_shows() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Finished);
    let sent = talk.add(user(&crucible_proto::from_agent("Tides", ThreadId::new(), "look at the docs")));
    let mut chat = Chat::default();
    chat.show(talk.thread, talk.conversation.clone());
    chat.look_for("docs");
    assert!(chat.found_in(sent).is_some());
    chat.look_for("the thread");
    assert!(chat.found_in(sent).is_none());
}

#[test]
fn a_conversation_that_was_read_again_knows_its_own_messages() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Finished);
    let before = talk.add(user("one"));
    let mut chat = Chat::default();
    chat.show(talk.thread, talk.conversation.clone());
    // The same number of messages, but others.
    talk.conversation.items.clear();
    let after = talk.add(user("two"));
    chat.show(talk.thread, talk.conversation.clone());
    assert_eq!([before, after].map(|it| chat.item(it).is_some()), [false, true]);
}

#[test]
fn a_page_stays_in_sight_and_takes_the_place_of_its_step() {
    let mut talk = Talk::new();
    let turn = talk.turn(TurnState::Finished);
    let asked = talk.add(user("draw it"));
    let failed =
        Tool { name: "mcp__crucible__html_render".into(), ..tool("a", ToolClass::Other, ToolState::Failed) };
    talk.add(ItemKind::Tool(failed.clone()));
    talk.add(ItemKind::Tool(Tool { call: "b".into(), state: ToolState::Done, ..failed }));
    let page = HtmlPage { title: "Chart".into(), path: "chart.html".into(), height: 200 };
    let page = talk.add(ItemKind::Page(page));
    let done = talk.add(answer("done"));
    let all = rows(&talk.conversation, Calls::All, None, true);
    assert_eq!(all.len(), 4, "only the attempt that failed is a step");
    let of = |it: ItemId| talk.conversation.items.iter().find(|item| item.id == it).map(|it| it.turn);
    let folded = fold(all, &talk.conversation.turns, of, |_| false);
    assert_eq!(folded, [Row::User(asked), Row::Worked(turn), Row::Page(page), Row::Answer(done)]);
}

#[test]
fn a_workflow_stays_in_sight() {
    let mut talk = Talk::new();
    let turn = talk.turn(TurnState::Finished);
    let asked = talk.add(user("look at all"));
    talk.add(ItemKind::Tool(tool("a", ToolClass::Read, ToolState::Done)));
    let flow = Flow {
        call: "w".into(),
        name: "audit".into(),
        about: String::new(),
        script: String::new(),
        phases: Vec::new(),
        agents: Vec::new(),
        state: ToolState::Running,
    };
    let flow = talk.add(ItemKind::Flow(flow));
    let done = talk.add(answer("it runs"));
    let of = |it: ItemId| talk.conversation.items.iter().find(|item| item.id == it).map(|it| it.turn);
    let folded =
        fold(rows(&talk.conversation, Calls::All, None, true), &talk.conversation.turns, of, |_| false);
    assert_eq!(folded, [Row::User(asked), Row::Worked(turn), Row::Flow(flow), Row::Answer(done)]);
}

#[test]
fn steps_are_hidden_as_far_as_the_user_wants() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Finished);
    let asked = talk.add(user("go"));
    let thought = talk.add(thought(true));
    talk.add(ItemKind::Tool(tool("a", ToolClass::Read, ToolState::Done)));
    let broken = talk.add(ItemKind::Tool(tool("b", ToolClass::Command, ToolState::Failed)));
    let between = talk.add(answer("now I know"));
    talk.add(ItemKind::Tool(tool("c", ToolClass::Edit, ToolState::Done)));
    let notice = talk.add(ItemKind::Notice { text: "careful".into() });
    let done = talk.add(answer("done"));
    let shown = |talk: &Talk, calls| rows(&talk.conversation, calls, None, true);
    let after = [Row::Answer(between), Row::Notice(notice), Row::Answer(done)];
    let with = |steps: Vec<ItemId>| [&[Row::User(asked), Row::Steps(steps)][..], &after].concat();
    assert_eq!(shown(&talk, Calls::Failed), with(vec![thought, broken]));
    assert_eq!(shown(&talk, Calls::None), with(vec![thought]));
    assert_eq!(shown(&talk, Calls::Zen), [Row::User(asked), Row::Notice(notice), Row::Answer(done)]);

    // While it works, nothing it said is known to be the last.
    let turn = talk.turn(TurnState::Running);
    let more = talk.add(user("more"));
    talk.add(answer("let me see"));
    let before = [Row::User(asked), Row::Notice(notice), Row::Answer(done)];
    assert_eq!(shown(&talk, Calls::Zen), [&before[..], &[Row::User(more), Row::Working(turn)]].concat());
}

#[test]
fn an_agent_that_waits_for_the_user_has_said_all() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Running);
    let text = talk.add(answer("Two things cost the most"));
    let mut chat = Chat::default();
    let shows = |chat: &Chat| chat.rows.contains(&Row::Answer(text));
    chat.show(talk.thread, talk.conversation.clone());
    chat.keep_pace(Pace::Whole, 0);
    assert!(!shows(&chat), "it is still being written");

    for state in [TurnState::Waiting, TurnState::Running] {
        talk.conversation.turns[0].state = state;
        chat.show(talk.thread, talk.conversation.clone());
        chat.keep_pace(Pace::Whole, 0);
        assert!(shows(&chat), "{state:?}");
    }
}

#[test]
fn the_rest_of_an_output_is_fetched_once_for_a_step_that_is_open() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Finished);
    let mut long = |call: &str, output: &str, diff: Option<&str>| {
        let class = ToolClass::Command;
        let diff = diff.map(str::to_owned);
        talk.add(ItemKind::Tool(Tool { output: output.into(), diff, ..tool(call, class, ToolState::Done) }))
    };
    let (first, other) = (long("a", "the end", None), long("b", "the end", None));
    let change = long("c", "the end", Some("--- a\n+++ a\n@@ -1 +1 @@\n-a\n+b"));
    talk.conversation.left_out = [first, other, change].map(|it| (it, 19)).into();
    let (thread, whole) = (talk.thread, "it begins\n, the end");
    let mut chat = Chat::default();
    chat.show(thread, talk.conversation.clone());
    let tokens = |chat: &Chat| chat.filling().unwrap().buckets[0].tokens;
    let before = tokens(&chat);
    assert_eq!(chat.wants(), []);
    [first, change].iter().for_each(|it| chat.toggle(&format!("step-{it}"), false));
    assert_eq!(chat.wants(), [(thread, first)]);
    assert_eq!(chat.wants(), []);
    // It is asked for again once there is a reason to.
    chat.fetched(thread, first, Err("no answer".into()));
    assert_eq!((chat.wants(), chat.tool(first).unwrap().output.as_str()), (vec![], "the end"));
    chat.ask_again();
    assert_eq!(chat.wants(), [(thread, first)]);
    chat.fetched(ThreadId::new(), first, Ok("of another thread"));
    chat.fetched(thread, first, Ok(whole));
    assert_eq!(chat.tool(first).unwrap().output, whole);
    // How much of the memory it fills does not depend on what is here of it.
    assert_eq!(tokens(&chat), before);
    // Loaded anew after a lost connection, it is still whole, and the others are still short.
    chat.show(thread, talk.conversation.clone());
    assert_eq!((chat.wants(), chat.tool(first).unwrap().output.as_str()), (vec![], whole));
    chat.toggle(&format!("step-{other}"), false);
    assert_eq!(chat.wants(), [(thread, other)]);
    // Meanwhile it came with an event, which counts.
    let mut item = chat.item(other).unwrap().clone();
    item.kind = ItemKind::Tool(tool("b", ToolClass::Command, ToolState::Done));
    chat.apply(9, &Event::Item(item));
    chat.fetched(thread, other, Ok("old"));
    assert_eq!(chat.tool(other).unwrap().output, "");
}

impl Talk {
    /// The end of it, from an item on, and what is before that.
    fn split(&self, at: usize) -> [Conversation; 2] {
        let mut end = self.conversation.clone();
        let items = end.items.drain(..at).collect();
        end.earlier = Some(7);
        [end, Conversation { seq: self.conversation.seq, items, ..Conversation::default() }]
    }
}

#[test]
fn what_was_before_the_end_of_a_long_conversation_comes_in_above_it() {
    let mut talk = Talk::new();
    let old = talk.turn(TurnState::Failed);
    talk.add(user("first word"));
    let turn = talk.turn(TurnState::Running);
    talk.add(user("go"));
    let task = talk.add(ItemKind::Tool(tool("task", ToolClass::Task, ToolState::Running)));
    let one = talk.add(ItemKind::Tool(tool("one", ToolClass::Read, ToolState::Done)));
    let two = talk.add(ItemKind::Tool(tool("two", ToolClass::Read, ToolState::Done)));
    let child = Tool { parent: Some("task".into()), ..tool("child", ToolClass::Read, ToolState::Done) };
    let child = talk.add(ItemKind::Tool(child));
    let said = talk.add(answer("a word"));
    let [end, before] = talk.split(4);

    let mut chat = Chat::default();
    chat.show(talk.thread, end);
    // Neither the end of the turn before nor the step of a subagent is there without what it belongs to.
    assert_eq!(chat.rows, [Row::Since(turn), Row::Steps(vec![two]), Row::Answer(said)]);
    assert!(!chat.is_whole());
    chat.toggle(&two.to_string(), false);
    chat.look_for("word");
    assert_eq!(chat.finds(), Some(("word", Some(said))));
    // What was said there cannot be written anew yet.
    assert!(!chat.can_go_on(turn));

    // It is asked for once, and once more if it was lost.
    assert_eq!(chat.wants_earlier(), Some((talk.thread, 7)));
    assert_eq!(chat.wants_earlier(), None);
    chat.ask_earlier_again();
    assert_eq!(chat.wants_earlier(), Some((talk.thread, 7)));
    assert!(chat.awaits(talk.thread, 7) && !chat.awaits(talk.thread, 6) && !chat.awaits(ThreadId::new(), 7));
    chat.earlier_came(7, Err("no".into()));
    assert!(!chat.is_whole() && !chat.awaits(talk.thread, 7));
    chat.ask_earlier_again();
    chat.wants_earlier();

    // Meanwhile an older step changes and the agent goes on.
    let changed = ItemKind::Tool(tool("one", ToolClass::Read, ToolState::Failed));
    let item = |id, kind| Item { id, thread: talk.thread, turn, started: None, ended: None, kind };
    chat.apply(5, &Event::Item(item(one, changed)));
    let last = ItemId::new();
    chat.apply(6, &Event::Item(item(last, answer("another word"))));
    assert_eq!(chat.items().len(), 4);

    chat.earlier_came(7, Ok(before));
    assert!(chat.is_whole() && chat.wants_earlier().is_none());
    let ids: Vec<_> = chat.items().iter().map(|it| it.id).collect();
    assert_eq!(ids[1..], [talk.conversation.items[1].id, task, one, two, child, said, last]);
    assert_eq!(chat.tool(one).map(|it| it.state), Some(ToolState::Failed));
    let first = chat.items()[0].id;
    assert_eq!(chat.rows[..2], [Row::User(first), Row::Ended(old)]);
    assert!(chat.rows.contains(&Row::Task(task, vec![child])));
    // What was open stays open, though the steps begin with another one now, and so does what was found.
    assert!(chat.rows.contains(&Row::Steps(vec![one, two])) && chat.is_open(&one.to_string(), false));
    assert_eq!(chat.finds(), Some(("word", Some(said))));
    assert_eq!(chat.found_in(first).map(|it| it.1), Some(false));
}

#[test]
fn a_thread_opens_at_a_row_that_is_still_to_come() {
    let mut talk = Talk::new();
    talk.turn(TurnState::Finished);
    let first = talk.add(user("first"));
    talk.turn(TurnState::Finished);
    talk.add(user("second"));
    let [end, before] = talk.split(1);
    let open = |mark: &Bookmark, mine| {
        let mut chat = Chat::default();
        chat.show(talk.thread, end.clone());
        chat.begin_at(Some(mark.clone()), mine);
        chat.wants_earlier();
        chat
    };
    let row = Some((first.to_string(), 12.0));
    let mut mark = Bookmark::default();
    (mark.away, mark.row) = (true, row.clone());
    let mut chat = open(&mark, false);
    // The end is not shown meanwhile, unless the rest does not come.
    assert_eq!((chat.begins(), chat.waits_to_begin()), (None, true));
    let mut fails = open(&mark, false);
    fails.earlier_came(7, Err("gone".into()));
    assert!(!fails.waits_to_begin());
    // Whoever leaves before it is there does not lose the place.
    assert_eq!(chat.bookmark(), Some(mark.clone()));
    chat.earlier_came(7, Ok(before.clone()));
    assert_eq!((chat.begins(), chat.begins()), (row, None));
    assert!(!chat.waits_to_begin());

    // Whoever scrolls meanwhile stays where they are.
    let mut chat = open(&mark, false);
    chat.is_away(true);
    chat.earlier_came(7, Ok(before));
    assert_eq!(chat.begins(), None);

    // The last message is there already.
    let last = talk.conversation.items[1].id.to_string();
    assert_eq!(open(&Bookmark::default(), true).begins().map(|it| it.0), Some(last));
}
