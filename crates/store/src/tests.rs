use crucible_core::{Context, Effect, Ended, Input, ProviderEvent, State, fold};
use crucible_proto::*;

use crate::{
    Connection, EVENT_WINDOW, MIGRATIONS, Store, StoreError, back_up, cargo_commands, is_usable, outdated,
    search, spent,
};

struct World {
    store: Store,
    state: State,
    thread: ThreadId,
}

fn create(thread: ThreadId) -> Command {
    Command::CreateThread {
        id: thread,
        project: None,
        account: "test".into(),
        workdir: "/work".into(),
        branch: None,
        base: None,
        origin: None,
        beside: None,
        remote: None,
        model: None,
        effort: None,
        mode: Mode::Supervised,
    }
}

impl World {
    fn new(store: Store) -> Self {
        let mut world = Self { store, state: State::default(), thread: ThreadId::new() };
        world.step(Input::Command(create(world.thread)));
        world
    }

    fn step(&mut self, input: Input) {
        let command = if let Input::Command(it) = &input { Some(it.clone()) } else { None };
        let decision = self.state.decide(Context { now: 5, ..Context::default() }, input).unwrap();
        self.store.commit(5, command.as_ref().map(|it| (CommandId::new(), it)), &decision).unwrap();
        decision.events.iter().for_each(|event| self.state.apply(event));
    }

    fn send(&mut self, text: &str) {
        let command = Command::Send {
            thread: self.thread,
            text: text.into(),
            attachments: Vec::new(),
            delivery: Delivery::Queue,
        };
        self.step(Input::Command(command));
    }

    fn report(&mut self, event: ProviderEvent) {
        self.step(Input::Provider { thread: self.thread, generation: 0, event });
    }
}

#[test]
fn a_reopened_database_holds_the_same_state() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let mut world = World::new(Store::open(&path).unwrap());
    world.step(Input::Command(Command::SetTerms {
        terms: Terms { settle: 0, clean: 9, forget: 1, ..Terms::default() },
    }));
    world.step(Input::Command(Command::SetDefaults {
        defaults: Box::new(Defaults { folder: "~/code".into(), ..Defaults::default() }),
    }));
    world.step(Input::Command(Command::SetTrees {
        trees: Box::new(Trees { remote: false, ..Trees::default() }),
    }));
    world.step(Input::Command(Command::SetRepos {
        repos: Box::new(Repos { pull: true, ..Repos::default() }),
    }));
    world.send("hello");
    let thought = ItemId::new();
    world.report(ProviderEvent::Item {
        id: thought,
        kind: ItemKind::Thinking { text: "a".into(), done: false },
    });
    world.report(ProviderEvent::Append { id: thought, text: "b".into() });
    world.report(ProviderEvent::RequestOpened {
        id: RequestId::new(),
        native: "n".into(),
        kind: RequestKind::Plan { plan: "p".into() },
    });
    let World { store, state, thread } = world;
    drop(store);

    let store = Store::open(&path).unwrap();
    assert_eq!(store.load().unwrap(), state);
    let conversation = store.conversation(thread).unwrap();
    assert_eq!(conversation.items.len(), 2);
    assert_eq!(conversation.items[1].kind, ItemKind::Thinking { text: "ab".into(), done: false });
}

#[test]
fn a_repeated_command_gets_its_first_receipt() {
    let mut store = Store::in_memory().unwrap();
    let (id, command) = (CommandId::new(), create(ThreadId::new()));
    assert_eq!(store.receipt(id, &command).unwrap(), None);
    let decision = State::default().decide(Context::default(), Input::Command(command.clone())).unwrap();
    let (seq, _) = store.commit(1, Some((id, &command)), &decision).unwrap();
    assert_eq!(store.receipt(id, &command).unwrap(), Some(seq));
    assert!(matches!(store.receipt(id, &create(ThreadId::new())), Err(StoreError::DifferentCommand)));
}

#[test]
fn events_fill_a_gap_until_they_leave_the_window() {
    let mut world = World::new(Store::in_memory().unwrap());
    let start = world.store.conversation(world.thread).unwrap();
    world.send("hello");
    let text = ItemId::new();
    world.report(ProviderEvent::Item { id: text, kind: ItemKind::Text { text: String::new() } });
    world.report(ProviderEvent::Append { id: text, text: "hi".into() });

    let events = world.store.events_after(start.seq).unwrap().unwrap();
    let mut caught_up = start.clone();
    fold(&mut caught_up, &events, world.thread);
    fold(&mut caught_up, &events, world.thread);
    assert_eq!(caught_up, world.store.conversation(world.thread).unwrap());

    let last = world.store.last_seq().unwrap();
    assert_eq!(world.store.events_after(last).unwrap(), Some(Vec::new()));
    assert_eq!(world.store.events_after(last + 1).unwrap(), None);
    world
        .store
        .db
        .execute("UPDATE sqlite_sequence SET seq = seq + ?1 WHERE name = 'events'", [EVENT_WINDOW])
        .unwrap();
    world.report(ProviderEvent::Append { id: text, text: "!".into() });
    assert_eq!(world.store.events_after(start.seq).unwrap(), None);
}

#[test]
fn who_missed_too_much_gets_everything_anew() {
    let mut world = World::new(Store::in_memory().unwrap());
    let start = world.store.last_seq().unwrap();
    let mut rename = |times: usize| {
        for number in 0..times {
            let title = format!("{number}{}", "long ".repeat(200_000));
            world.step(Input::Command(Command::Rename { thread: world.thread, title }));
        }
        world.store.events_after(start).unwrap().map(|it| it.len())
    };
    assert_eq!(rename(3), Some(3));
    assert_eq!(rename(3), None);
    // What was missed since then is little.
    assert_eq!(world.store.events_after(start + 5).unwrap().unwrap().len(), 1);
}

#[test]
fn unconfirmed_effects_are_handed_out_once_and_confirmed_ones_never() {
    let mut store = Store::in_memory().unwrap();
    let thread = ThreadId::new();
    let decision = crucible_core::Decision {
        events: Vec::new(),
        effects: vec![Effect::Kill { thread }, Effect::Close { thread }],
    };
    let (_, pending) = store.commit(1, None, &decision).unwrap();
    store.done(pending[0].id).unwrap();
    assert_eq!(store.take_unclear().unwrap(), [pending[1].clone()]);
    assert!(store.take_unclear().unwrap().is_empty());
    let left: u64 = store.db.query_row("SELECT count(*) FROM outbox", [], |row| row.get(0)).unwrap();
    assert_eq!(left, 0, "what was said in a thread would stay after it is deleted");
}

#[test]
fn a_failed_commit_leaves_nothing_behind() {
    let mut store = Store::in_memory().unwrap();
    let (id, command) = (CommandId::new(), create(ThreadId::new()));
    let decision = State::default().decide(Context::default(), Input::Command(command.clone())).unwrap();
    store.commit(1, Some((id, &command)), &decision).unwrap();
    let (seq, state) = (store.last_seq().unwrap(), store.load().unwrap());
    // The receipt already exists, after the events were written.
    let other = State::default().decide(Context::default(), Input::Command(create(ThreadId::new()))).unwrap();
    assert!(store.commit(1, Some((id, &command)), &other).is_err());
    assert_eq!((store.last_seq().unwrap(), store.load().unwrap()), (seq, state));
}

#[test]
fn a_backup_opens_in_an_empty_profile_and_damage_is_noticed() {
    let dir = tempfile::tempdir().unwrap();
    let mut world = World::new(Store::open(&dir.path().join("state.db")).unwrap());
    (0..200).for_each(|_| world.send("a message long enough to fill a few pages of the database"));
    let copy = dir.path().join("copy.db");
    back_up(&dir.path().join("state.db"), &copy).unwrap();
    assert_eq!(Store::open(&copy).unwrap().load().unwrap(), world.state);

    let mut bytes = std::fs::read(&copy).unwrap();
    let half = bytes.len() / 2;
    bytes[half..].fill(0xAA);
    let damaged = dir.path().join("damaged.db");
    std::fs::write(&damaged, bytes).unwrap();
    assert!(Store::open(&damaged).is_err());
    assert!(Store::open(&damaged).err().unwrap().is_damage());
    assert!(is_usable(&copy) && !is_usable(&damaged));
    // A copy of it would be of no use.
    let next = dir.path().join("next.db");
    assert!(back_up(&damaged, &next).is_err());
    assert!(!next.exists() && !next.with_extension("part").exists());
}

/// An agent that writes commits many times a second, for as long as it likes.
#[test]
fn a_backup_ends_while_the_store_is_written_to() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let mut world = World::new(Store::open(&path).unwrap());
    // Many steps of the copy.
    world.store.db.execute_batch("CREATE TABLE large AS SELECT zeroblob(50000000)").unwrap();

    let over = std::sync::atomic::AtomicBool::new(false);
    let is_over = || over.load(std::sync::atomic::Ordering::Relaxed);
    let copy = dir.path().join("copy.db");
    let began = std::time::Instant::now();
    let (written, was_over) = std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let mut written = 0;
            while !is_over() && began.elapsed().as_secs() < 30 {
                let title = format!("title {written}");
                world.step(Input::Command(Command::Rename { thread: world.thread, title }));
                written += 1;
            }
            (written, is_over())
        });
        back_up(&path, &copy).unwrap();
        over.store(true, std::sync::atomic::Ordering::Relaxed);
        writer.join().unwrap()
    });
    assert!(was_over && written > 0, "it only ended after the last of {written} commits");
    assert!(Store::open(&copy).unwrap().load().unwrap().threads.contains_key(&world.thread));
    assert_eq!(world.store.load().unwrap(), world.state);
}

#[test]
fn an_older_database_is_brought_up_to_date() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let old = Connection::open(&path).unwrap();
    old.execute_batch(MIGRATIONS[0]).unwrap();
    old.pragma_update(None, "user_version", 1).unwrap();
    drop(old);
    assert_eq!(outdated(&path).unwrap(), Some(1));
    assert_eq!(Store::open(&path).unwrap().load().unwrap(), State::default());
    assert_eq!(outdated(&path).unwrap(), None);
    assert_eq!(outdated(&dir.path().join("none.db")).unwrap(), None);
}

#[test]
fn who_let_whole_worktrees_go_still_does() {
    let dir = tempfile::tempdir().unwrap();
    for (name, said, settled) in [
        ("on", r#"{"clean":3,"worktrees":true}"#, Some(3)),
        ("off", r#"{"clean":3,"worktrees":false}"#, None),
        ("never", r#"{"clean":0,"worktrees":true}"#, None),
    ] {
        let path = dir.path().join(name);
        let old = Connection::open(&path).unwrap();
        MIGRATIONS[..4].iter().for_each(|it| old.execute_batch(it).unwrap());
        old.execute("INSERT INTO terms VALUES ('all', ?1)", [said]).unwrap();
        old.pragma_update(None, "user_version", 4).unwrap();
        drop(old);
        let trees = Store::open(&path).unwrap().load().unwrap().trees;
        assert_eq!(trees.clearing.settled, settled, "{name}");
        assert_eq!(trees.clearing.keep == Keep::Any, settled.is_some());
    }
}

#[test]
fn a_newer_database_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    Store::open(&path).unwrap().db.pragma_update(None, "user_version", 99).unwrap();
    assert!(matches!(Store::open(&path), Err(StoreError::Newer { found: 99, .. })));
}

#[test]
fn attachments_are_found_where_they_are_sent_or_waiting() {
    let mut world = World::new(Store::in_memory().unwrap());
    assert!(world.store.attachments().unwrap().is_empty());
    for path in ["/sent", "/waiting"] {
        let file = Attachment { name: "it".into(), path: path.into(), image: true };
        world.step(Input::Command(Command::Send {
            thread: world.thread,
            text: String::new(),
            attachments: vec![file],
            delivery: Delivery::Queue,
        }));
    }
    assert_eq!(world.store.attachments().unwrap(), ["/sent", "/waiting"].map(String::from).into());
    let tool = Tool {
        call: "a".into(),
        name: "Read".into(),
        class: ToolClass::Read,
        title: "a.png".into(),
        input: Default::default(),
        output: String::new(),
        diff: None,
        state: ToolState::Done,
        parent: None,
        images: vec![Attachment { name: "it".into(), path: "/given".into(), image: true }],
    };
    let id = ItemId::new();
    let event = ProviderEvent::Item { id, kind: ItemKind::Tool(tool) };
    world.step(Input::Provider { thread: world.thread, generation: 0, event });
    assert!(world.store.attachments().unwrap().contains("/given"));
    assert!(world.store.item(world.thread, id).unwrap().is_some_and(|it| it.id == id));
    assert_eq!(world.store.item(ThreadId::new(), id).unwrap(), None);
}

#[test]
fn what_was_said_is_found_in_every_thread() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let mut world = World::new(Store::open(&path).unwrap());
    world.send("Öffne die Log-Datei");
    let first = world.thread;
    world.thread = ThreadId::new();
    world.step(Input::Command(create(world.thread)));
    world.send("Welche DATEI ist offen?\nDie log.txt?");
    world.send("Danke");

    let words = |words: &str| words.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let found = |looked: &str, most, each| search(&path, &words(looked), None, most, each).unwrap();
    let (hits, cut) = found("datei LOG", 10, 10);
    assert_eq!(hits.iter().map(|it| it.thread).collect::<Vec<_>>(), [world.thread, first]);
    assert_eq!((hits[1].text.as_str(), cut), ("Öffne die Log-Datei", false));
    assert!(hits.iter().all(|it| it.own));
    assert_eq!(found("öffne", 10, 10).0.len(), 1);
    assert_eq!(found("", 10, 10), (Vec::new(), false));
    let (hits, cut) = found("datei", 1, 10);
    assert_eq!((hits.len(), cut), (1, true));

    // Before and after the turn is over, and however it is accented. Two letters are too few for the index.
    for over in [false, true] {
        if over {
            world.report(ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None });
            let sorted = |it: &World| -> u32 {
                it.store.db.query_row("SELECT count(*) FROM said_docsize", [], |row| row.get(0)).unwrap()
            };
            assert_eq!(sorted(&world), 1);
        }
        assert_eq!(found("offne log", 10, 10).0.len(), 1);
        assert_eq!(found("welche di", 10, 10).0.len(), 1);
        assert_eq!(found("di", 10, 10).0.len(), 2);
        assert_eq!(found("welche nicht", 10, 10).0, Vec::new());
        assert_eq!(found("\"log", 10, 10).0, Vec::new());
    }
    world.step(Input::Command(Command::DeleteThread { thread: world.thread }));
    assert_eq!(found("log", 10, 10).0.iter().map(|it| it.thread).collect::<Vec<_>>(), [first]);
}

#[test]
fn an_older_database_gets_an_index_and_can_get_smaller() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let thread = ThreadId::new();
    let old = Connection::open(&path).unwrap();
    MIGRATIONS[..6].iter().for_each(|it| old.execute_batch(it).unwrap());
    old.pragma_update(None, "user_version", 6).unwrap();
    let text = "The bridge is open. ".repeat(500);
    // In one go, as each on its own waits for the disk.
    old.execute_batch("BEGIN").unwrap();
    for at in 0..2000 {
        let kind = ItemKind::Text { text: format!("{text}{at}") };
        let item = Item { id: ItemId::new(), thread, turn: TurnId::new(), started: None, ended: None, kind };
        old.execute(
            "INSERT INTO items (id, thread, data) VALUES (?1, ?2, ?3)",
            [item.id.to_string(), thread.to_string(), serde_json::to_string(&item).unwrap()],
        )
        .unwrap();
    }
    old.execute_batch("COMMIT").unwrap();
    drop(old);
    let store = Store::open(&path).unwrap();
    let (hits, _) = search(&path, &["1234".into(), "bridge".into()], None, 10, 10).unwrap();
    assert_eq!(hits.iter().filter(|it| it.text.ends_with("1234")).count(), 1);

    store.db.execute("DELETE FROM items", []).unwrap();
    let pages = || -> u32 { store.db.pragma_query_value(None, "page_count", |row| row.get(0)).unwrap() };
    let before = pages();
    store.shrink().unwrap();
    assert!(pages() <= before - 1000);
}

/// Otherwise everything gets slower the longer a thread is and the more commands there were.
#[test]
fn nothing_that_happens_all_the_time_reads_everything() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("state.db")).unwrap();
    let plan = |query: &str, values: &[&str]| -> String {
        let mut query = store.db.prepare(&format!("EXPLAIN QUERY PLAN {query}")).unwrap();
        let steps =
            query.query_map(rusqlite::params_from_iter(values), |row| row.get::<_, String>(3)).unwrap();
        steps.map(Result::unwrap).collect::<Vec<_>>().join("\n")
    };
    let (receipts, said) = (plan(crate::OLD_RECEIPTS, &["1"]), plan(crate::SORT_IN, &["a", "b"]));
    assert!(receipts.contains("receipts_by_time (at<?)"), "{receipts}");
    assert!(said.contains("items_by_turn (thread=? AND <expr>=?)"), "{said}");
}

#[test]
fn commands_of_cargo_are_found_also_without_a_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let world = World::new(Store::open(&path).unwrap());
    let add = |id: &str, more: &str| {
        let data = format!(r#"{{"id":"{id}","kind":"tool",{more}}}"#);
        let row = (id, world.thread.to_string(), data);
        world.store.db.execute("INSERT INTO items (id, thread, data) VALUES (?1, ?2, ?3)", row).unwrap();
    };
    add("a", r#""class":"command","input":{"command":"cargo build"}"#);
    add("b", r#""started":7,"class":"command","input":{"command":"CARGO_TARGET_DIR=x make"}"#);
    add("c", r#""started":8,"class":"command","input":{"command":"ls"}"#);
    add("d", r#""started":9,"class":"read","input":{"path":"cargo.md"}"#);
    let found = cargo_commands(&path).unwrap();
    let expected = [(0, "cargo build"), (7, "CARGO_TARGET_DIR=x make")];
    assert_eq!(found, expected.map(|(at, it)| (world.thread, at, it.to_owned())));
}

#[test]
fn what_was_used_is_known_for_each_turn() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let mut world = World::new(Store::open(&path).unwrap());
    let five = Limit {
        window: "five_hour".into(),
        lasts: None,
        used: Some(0.5),
        resets: Some(9),
        warned: false,
        reached: false,
    };
    let usage = Usage {
        input: 30,
        output: 4,
        cache_read: 200,
        cost: Some(0.25),
        limits: vec![five],
        ..Usage::default()
    };
    world.send("one");
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: Some(usage.clone()) });
    // One that does not say it counts for nothing.
    world.send("two");
    world.report(ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None });

    let turns = spent(&path, 0).unwrap();
    assert_eq!(turns.len(), 1);
    assert_eq!((turns[0].thread, turns[0].started, &turns[0].usage), (world.thread, 5, &Some(usage)));
    assert_eq!(spent(&path, 5).unwrap().len(), 1);
    assert_eq!(spent(&path, 6).unwrap(), Vec::new());
}

#[test]
fn nothing_of_a_deleted_thread_stays_but_what_it_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let mut world = World::new(Store::open(&path).unwrap());
    let thread = world.thread;
    world.send("a secret");
    let usage = Some(Usage { input: 3, ..Usage::default() });
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage });
    world.step(Input::Command(create(ThreadId::new())));
    world.step(Input::Command(Command::DeleteThread { thread }));
    assert_eq!(world.state.threads.len(), 1);
    assert_eq!(Store::open(&path).unwrap().load().unwrap(), world.state);
    let left = world.store.conversation(thread).unwrap();
    assert_eq!((left.turns.len(), left.items.len()), (0, 0));
    assert_eq!(spent(&path, 0).unwrap().len(), 1, "it was paid for");
    for (table, column) in [("events", "data"), ("receipts", "body")] {
        let left = format!("SELECT count(*) FROM {table} WHERE {column} LIKE '%secret%'");
        let left: u64 = world.store.db.query_row(&left, [], |row| row.get(0)).unwrap();
        assert_eq!(left, 0, "in {table}");
    }
}

#[test]
fn what_was_taken_back_is_gone_but_stays_counted() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.db");
    let mut world = World::new(Store::open(&path).unwrap());
    let thread = world.thread;
    for text in ["one", "two"] {
        world.send(text);
        world.report(ProviderEvent::Session { native: "s".into() });
        world.report(ProviderEvent::Reached { at: text.into() });
        let usage = Some(Usage { input: 3, ..Usage::default() });
        world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage });
    }
    let conversation = world.store.conversation(thread).unwrap();
    let command = Command::GoBack { thread, turn: Some(conversation.turns[1].id) };
    world.step(Input::InConversation { command, conversation, workdir: None });
    world.send("three");
    let left = world.store.conversation(thread).unwrap();
    assert_eq!((left.turns.len(), left.items.len()), (2, 2));
    assert!(matches!(&left.items[1].kind, ItemKind::User { text, .. } if text == "three"));
    assert_eq!(crate::natives(&path).unwrap(), std::collections::HashMap::from([("s".to_owned(), 0)]));
    assert_eq!(spent(&path, 0).unwrap().len(), 2, "both were paid for");
    assert_eq!(Store::open(&path).unwrap().load().unwrap(), world.state);
}

#[test]
fn a_long_conversation_is_read_in_parts() {
    let mut world = World::new(Store::in_memory().unwrap());
    world.send("begin");
    let mut say = |text: String| {
        world.report(ProviderEvent::Item { id: ItemId::new(), kind: ItemKind::Text { text } });
    };
    // One is longer than a part, and even than a frame may be.
    for at in 0..40 {
        say(if at == 20 { "long".repeat(5_000_000) } else { at.to_string().repeat(20_000) });
    }
    world.send("again");
    let whole = world.store.conversation(world.thread).unwrap();
    let (mut parts, mut before) = (Vec::new(), None);
    loop {
        let part = world.store.part(world.thread, before, true).unwrap();
        before = part.earlier;
        assert_eq!(part.turns.is_empty(), !parts.is_empty());
        let sizes: Vec<_> = part.items.iter().map(|it| serde_json::to_string(it).unwrap().len()).collect();
        // Without the item that fills it, no part is full.
        assert!(sizes[1..].iter().sum::<usize>() < 512 * 1024, "{sizes:?}");
        parts.push(part);
        if before.is_none() {
            break;
        }
    }
    assert!(parts.len() > 2, "{}", parts.len());
    assert_eq!(crucible_core::join(parts, world.thread), (whole, None));
}
