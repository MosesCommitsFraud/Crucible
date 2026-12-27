use crucible_proto::*;

use crate::{Context, Decision, Effect, Ended, Goals, Input, ProviderEvent, State};

const DAY: Time = 24 * 60 * 60 * 1000;
/// What is set unless the user changes it.
const SETTLED_AFTER: Time = 7 * DAY;
const CLEANED_AFTER: Time = 3 * DAY;

struct World {
    state: State,
    thread: ThreadId,
    now: Time,
    steer: bool,
    goals: Goals,
}

impl World {
    fn new() -> Self {
        let thread = ThreadId::new();
        let mut world = Self { state: State::default(), thread, now: 1, steer: false, goals: Goals::Unknown };
        world.run(Command::CreateThread {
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
        });
        world
    }

    fn input(&mut self, input: Input) -> Result<Decision, Failure> {
        self.now += 1;
        let context = Context { now: self.now, steer: self.steer, reads: self.steer, goals: self.goals };
        let decision = self.state.decide(context, input)?;
        for event in &decision.events {
            self.state.apply(event);
        }
        Ok(decision)
    }

    fn run(&mut self, command: Command) -> Decision {
        self.input(Input::Command(command)).unwrap()
    }

    fn refused(&mut self, command: Command) -> FailureKind {
        let before = self.state.clone();
        let failure = self.input(Input::Command(command)).unwrap_err();
        assert_eq!(self.state, before);
        failure.kind
    }

    fn send(&mut self, text: &str) -> Decision {
        self.run(Command::Send {
            thread: self.thread,
            text: text.into(),
            attachments: Vec::new(),
            delivery: Delivery::Queue,
        })
    }

    fn report(&mut self, event: ProviderEvent) -> Decision {
        let generation = self.record().generation;
        self.input(Input::Provider { thread: self.thread, generation, event }).unwrap()
    }

    fn ask(&mut self) -> RequestId {
        let id = RequestId::new();
        let kind = RequestKind::Permission {
            tool: "Bash".into(),
            class: ToolClass::Command,
            title: "ls".into(),
            input: Default::default(),
            lasting: false,
            always: None,
        };
        self.report(ProviderEvent::RequestOpened { id, native: "n1".into(), kind });
        id
    }

    fn record(&self) -> &Thread {
        &self.state.threads[&self.thread]
    }

    fn turn(&self) -> TurnState {
        self.state.turns[&self.thread].state
    }
}

fn finished() -> ProviderEvent {
    ProviderEvent::TurnEnded { how: Ended::Finished, usage: None }
}

fn tool(state: ToolState) -> ItemKind {
    ItemKind::Tool(Tool {
        call: "c".into(),
        name: "Bash".into(),
        class: ToolClass::Command,
        title: "ls".into(),
        input: Default::default(),
        output: String::new(),
        diff: None,
        state,
        parent: None,
        images: Vec::new(),
    })
}

#[test]
fn a_message_becomes_a_turn_and_names_the_thread() {
    let mut world = World::new();
    let decision = world.send("Fix the build\nand the tests");
    assert!(matches!(decision.effects.as_slice(), [Effect::Deliver { .. }]));
    assert_eq!(world.record().title, "Fix the build");
    assert_eq!(world.turn(), TurnState::Starting);
    world.report(ProviderEvent::Working);
    assert_eq!(world.turn(), TurnState::Running);
    world.report(finished());
    assert_eq!(world.turn(), TurnState::Finished);
    assert!(world.record().unread);
    let thread = world.record().id;
    for (command, unread) in [(Command::MarkRead { thread }, false), (Command::MarkUnread { thread }, true)] {
        world.run(command);
        assert_eq!(world.record().unread, unread);
    }
}

#[test]
fn a_turn_keeps_what_its_thread_was_set_to_when_it_began() {
    let mut world = World::new();
    let using = |world: &World| world.state.turns[&world.thread].using.clone().unwrap();
    world.send("first");
    assert_eq!(using(&world), Using::default(), "what the agent takes by itself");
    // A change while it runs is for the next one.
    let thread = world.thread;
    let (model, effort) = (Some("large".to_owned()), Some("high".to_owned()));
    world.run(Command::Configure {
        thread,
        model: model.clone(),
        effort: effort.clone(),
        mode: Mode::Supervised,
    });
    assert_eq!(using(&world), Using::default());
    world.report(finished());
    world.send("second");
    assert_eq!(using(&world), Using { model, effort, speed: None });
}

#[test]
fn what_a_model_is_told_besides_stays_when_the_rest_changes() {
    let mut world = World::new();
    let thread = world.thread;
    let extras: Extras = [(Extra::Speed, "fast".to_owned())].into();
    world.run(Command::SetExtras { thread, extras: extras.clone() });
    // A client that knows nothing of it only sends this.
    world.run(Command::Configure { thread, model: None, effort: None, mode: Mode::Full });
    assert_eq!(world.state.threads[&thread].extras, extras);
    world.run(Command::SetExtras { thread, extras: Extras::new() });
    assert!(world.state.threads[&thread].extras.is_empty());
}

#[test]
fn messages_queue_while_a_turn_runs_and_start_when_it_finished() {
    let mut world = World::new();
    world.send("one");
    assert!(world.send("two").effects.is_empty());
    world.send("three");
    let decision = world.report(finished());
    assert!(matches!(decision.effects.as_slice(), [Effect::Deliver { text, .. }] if text == "two"));
    assert_eq!(world.record().queue.len(), 1);
}

#[test]
fn a_waiting_message_changes_and_moves_without_leaving_the_queue() {
    let mut world = World::new();
    let thread = world.thread;
    for text in ["one", "two", "three", "four"] {
        world.send(text);
    }
    let said = |world: &World| world.record().queue.iter().map(|it| it.text.clone()).collect::<Vec<_>>();
    let [two, three, four] = [0, 1, 2].map(|at| world.record().queue[at].turn);
    world.run(Command::ChangeQueued { thread, turn: three, text: "3".into(), attachments: Vec::new() });
    assert_eq!(said(&world), ["two", "3", "four"]);
    world.run(Command::MoveQueued { thread, turn: four, before: Some(two) });
    assert_eq!(said(&world), ["four", "two", "3"]);
    world.run(Command::MoveQueued { thread, turn: four, before: Some(three) });
    assert_eq!(said(&world), ["two", "four", "3"]);
    world.run(Command::MoveQueued { thread, turn: two, before: None });
    assert_eq!(said(&world), ["four", "3", "two"]);
    world.run(Command::MoveQueued { thread, turn: four, before: Some(four) });
    assert_eq!(said(&world), ["four", "3", "two"]);

    let empty = Command::ChangeQueued { thread, turn: two, text: " ".into(), attachments: Vec::new() };
    assert_eq!(world.refused(empty), FailureKind::Invalid);
    world.report(finished());
    let late = Command::ChangeQueued { thread, turn: four, text: "4".into(), attachments: Vec::new() };
    assert_eq!(world.refused(late), FailureKind::Conflict);
    assert_eq!(
        world.refused(Command::MoveQueued { thread, turn: four, before: None }),
        FailureKind::Conflict
    );
}

#[test]
fn a_fresh_message_begins_a_session_that_knows_nothing() {
    let mut world = World::new();
    let thread = world.thread;
    world.send("one");
    world.report(ProviderEvent::Session { native: "old".into() });
    let fresh = |text: &str| Command::Send {
        thread,
        text: text.into(),
        attachments: Vec::new(),
        delivery: Delivery::Fresh,
    };
    // It waits like any other, although the agent could be steered.
    world.steer = true;
    world.report(ProviderEvent::Working);
    assert!(world.run(fresh("two")).effects.is_empty());
    let before = world.record().clone();
    assert!(before.queue[0].fresh);
    let decision = world.report(finished());
    assert!(matches!(
        decision.effects.as_slice(),
        [Effect::Close { .. }, Effect::Deliver { text, .. }] if text == "two"
    ));
    let after = world.record();
    assert_eq!((after.native.clone(), after.generation), (None, before.generation + 1));
    assert!(world.state.turns[&thread].fresh);
    let notices = decision.events.iter().filter(
        |it| matches!(it, Event::Item(Item { kind: ItemKind::Notice { text }, .. }) if text == FRESH),
    );
    assert_eq!(notices.count(), 1);
}

#[test]
fn a_stopped_turn_never_starts_queued_messages() {
    let mut world = World::new();
    world.send("one");
    world.send("two");
    let decision = world.run(Command::Stop { thread: world.thread });
    assert!(matches!(decision.effects.as_slice(), [Effect::Interrupt { .. }]));
    assert_eq!(world.turn(), TurnState::Stopping);
    // The provider finished just before it saw the stop.
    assert!(world.report(finished()).effects.is_empty());
    assert_eq!(world.turn(), TurnState::Stopped);
    assert_eq!(world.record().queue.len(), 1);
}

#[test]
fn steering_needs_a_provider_that_can() {
    let mut world = World::new();
    world.send("one");
    let steer = Command::Send {
        thread: world.thread,
        text: "more".into(),
        attachments: Vec::new(),
        delivery: Delivery::Steer,
    };
    assert!(world.run(steer.clone()).effects.is_empty());
    world.steer = true;
    // Nobody has heard of the turn yet, so the message waits for its end.
    assert!(world.run(steer.clone()).effects.is_empty());
    assert_eq!(world.record().queue.len(), 2);
    world.report(ProviderEvent::Working);
    assert!(matches!(world.run(steer).effects.as_slice(), [Effect::Steer { .. }]));
}

#[test]
fn a_steering_message_is_unread_until_the_agent_says_so() {
    let mut world = World::new();
    let steer = |text: &str| Command::Send {
        thread: world.thread,
        text: text.into(),
        attachments: Vec::new(),
        delivery: Delivery::Steer,
    };
    let (more, again) = (steer("more"), steer("again"));
    world.send("one");
    world.report(ProviderEvent::Working);
    world.steer = true;
    let item = |decision: &Decision| match &decision.events[..] {
        [Event::Item(it)] => it.clone(),
        other => panic!("{other:?}"),
    };
    let first = item(&world.run(more));
    let second = item(&world.run(again));
    assert!(first.unread() && second.unread());
    let read = item(&world.report(ProviderEvent::Read));
    assert!(read.id == first.id && !read.unread());
    // What it never read is said once more, right after the turn.
    world.send("later");
    let end = world.report(finished());
    assert!(end.events.contains(&Event::Unsaid { thread: world.thread, item: second.id }));
    assert!(matches!(&end.effects[..], [Effect::Deliver { text, .. }] if text == "again"));
    assert_eq!(world.record().queue.iter().map(|it| &it.text).collect::<Vec<_>>(), ["later"]);
    assert!(world.state.open_items.is_empty());
    assert!(world.report(ProviderEvent::Read).events.is_empty());
}

#[test]
fn an_answer_counts_once_and_only_for_the_session_that_asked() {
    let mut world = World::new();
    world.send("one");
    let first = world.ask();
    let second = world.ask();
    assert_eq!(world.turn(), TurnState::Waiting);
    let answer = |request| Command::Answer { thread: world.thread, request, answer: Answer::Allow };
    let (allow_first, allow_second) = (answer(first), answer(second));
    assert_eq!(world.run(allow_first.clone()).effects.len(), 1);
    assert_eq!(world.turn(), TurnState::Waiting);
    assert_eq!(world.refused(allow_first), FailureKind::Conflict);
    world.report(ProviderEvent::Exited { error: Some("crash".into()) });
    assert_eq!(world.refused(allow_second), FailureKind::Conflict);
    assert_eq!(world.turn(), TurnState::Interrupted);
}

#[test]
fn an_answer_has_to_fit_the_request() {
    let mut world = World::new();
    world.send("one");
    let request = world.ask();
    let thread = world.thread;
    // Nor does one that lasts, where the agent cannot keep it.
    for answer in [Answer::Choices { choices: vec![vec!["yes".into()]] }, Answer::AllowSession] {
        assert_eq!(world.refused(Command::Answer { thread, request, answer }), FailureKind::Invalid);
    }
}

#[test]
fn a_request_after_a_stop_is_denied_without_asking() {
    let mut world = World::new();
    world.send("one");
    world.run(Command::Stop { thread: world.thread });
    world.ask();
    assert!(world.state.requests.is_empty());
    assert_eq!(world.turn(), TurnState::Stopping);
}

#[test]
fn a_stop_without_confirmation_ends_the_process() {
    let mut world = World::new();
    world.send("one");
    let thread = world.thread;
    let turn = world.state.turns[&thread].id;
    let timeout = Input::StopTimedOut { thread, turn };
    assert!(world.input(timeout.clone()).unwrap().effects.is_empty());
    world.run(Command::Stop { thread });
    assert_eq!(world.input(timeout).unwrap().effects, [Effect::Kill { thread }]);
    world.report(ProviderEvent::Exited { error: None });
    assert_eq!(world.turn(), TurnState::Stopped);
}

#[test]
fn a_restart_interrupts_running_turns_and_starts_nothing() {
    let mut world = World::new();
    world.send("one");
    world.send("two");
    world.report(ProviderEvent::Item { id: ItemId::new(), kind: tool(ToolState::Running) });
    world.ask();
    let decision = world.input(Input::Recover).unwrap();
    assert!(decision.effects.is_empty());
    assert_eq!(world.turn(), TurnState::Interrupted);
    assert!(world.state.requests.is_empty() && world.state.open_items.is_empty());
    assert_eq!(world.record().generation, 1);
    assert_eq!(world.input(Input::Recover).unwrap(), Decision::default());
}

#[test]
fn agents_only_work_in_trusted_projects() {
    let mut world = World::new();
    let (project, thread) = (ProjectId::new(), ThreadId::new());
    world.run(Command::AddProject { id: project, name: "p".into(), root: "/p".into() });
    world.run(Command::CreateThread {
        id: thread,
        project: Some(project),
        account: "test".into(),
        workdir: "/p".into(),
        branch: None,
        base: None,
        origin: None,
        beside: None,
        remote: None,
        model: None,
        effort: None,
        mode: Mode::Full,
    });
    let send =
        Command::Send { thread, text: "go".into(), attachments: Vec::new(), delivery: Delivery::Queue };
    assert_eq!(world.refused(send.clone()), FailureKind::NotAllowed);
    assert_eq!(world.refused(Command::RemoveProject { project }), FailureKind::Conflict);
    world.run(Command::TrustProject { project, trusted: true });
    let folder = |name: &str| Input::Folder { project, folder: name.into() };
    world.input(folder("a")).unwrap();
    assert!(world.input(folder("a")).unwrap().events.is_empty());
    assert_eq!(world.run(send.clone()).effects.len(), 1);

    // Trust ends at the user's wish, but not under a working agent, and with the folder it was given to.
    let distrust = Command::TrustProject { project, trusted: false };
    assert_eq!(world.refused(distrust.clone()), FailureKind::Conflict);
    world.thread = thread;
    world.report(finished());
    world.input(folder("b")).unwrap();
    assert_eq!(world.refused(send.clone()), FailureKind::NotAllowed);
    world.input(folder("b")).unwrap();
    assert!(!world.state.projects[&project].trusted);
    world.run(Command::TrustProject { project, trusted: true });
    world.input(folder("b")).unwrap();
    assert!(world.state.projects[&project].trusted);
    world.run(distrust);
    assert_eq!(world.refused(send), FailureKind::NotAllowed);
}

#[test]
fn a_running_thread_cannot_be_settled_and_a_message_reopens_a_settled_one() {
    let mut world = World::new();
    let settle = Command::SetState { thread: world.thread, state: ThreadState::Settled };
    world.send("one");
    assert_eq!(world.refused(settle.clone()), FailureKind::Conflict);
    world.report(finished());
    world.run(settle);
    assert_eq!(world.record().state, ThreadState::Settled);
    world.send("again");
    assert_eq!(world.record().state, ThreadState::Active);
}

/// Long generated sequences, including late and stale events, never leave an impossible state.
#[test]
fn generated_sequences_keep_the_rules() {
    for seed in 0..200_u64 {
        let mut random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = |below: u64| {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            random % below
        };
        let mut world = World::new();
        let mut replayed = world.state.clone();
        for _ in 0..120 {
            let thread = world.thread;
            let stale = next(8) == 0;
            let generation = world.record().generation.saturating_sub(stale.into());
            let provider = |event| Input::Provider { thread, generation, event };
            let request = world.state.requests.keys().next().copied().unwrap_or_else(RequestId::new);
            let item = world.state.open_items.keys().next().copied().unwrap_or_else(ItemId::new);
            let input = match next(13) {
                0..=2 => {
                    let delivery = if next(2) == 0 { Delivery::Queue } else { Delivery::Steer };
                    Input::Command(Command::Send {
                        thread,
                        text: "go".into(),
                        attachments: Vec::new(),
                        delivery,
                    })
                }
                3 => Input::Command(Command::Stop { thread }),
                4 => Input::Command(Command::Answer { thread, request, answer: Answer::Allow }),
                5 => provider(ProviderEvent::Item { id: ItemId::new(), kind: tool(ToolState::Running) }),
                6 => provider(ProviderEvent::Item { id: item, kind: tool(ToolState::Done) }),
                7 => provider(ProviderEvent::RequestOpened {
                    id: RequestId::new(),
                    native: "n".into(),
                    kind: RequestKind::Plan { plan: "p".into() },
                }),
                8 => provider(ProviderEvent::RequestClosed { id: request }),
                9 => provider(finished()),
                10 => provider(ProviderEvent::Exited { error: None }),
                11 => Input::Recover,
                _ => Input::Command(Command::SetState { thread, state: ThreadState::Settled }),
            };
            world.steer = next(2) == 0;
            if let Ok(decision) = world.input(input) {
                decision.events.iter().for_each(|event| replayed.apply(event));
            }
            let state = &world.state;
            assert_eq!(*state, replayed, "seed {seed}: events carry the whole change");
            let turn = state.turns.get(&thread).map(|turn| turn.state);
            let active = turn.is_some_and(TurnState::is_active);
            let asks = !state.requests.is_empty();
            assert!(asks || turn != Some(TurnState::Waiting), "seed {seed}: waits for nothing");
            assert!(!asks || turn != Some(TurnState::Stopping), "seed {seed}: asks while it stops");
            assert!(active || state.open_items.is_empty(), "seed {seed}: open items without a turn");
            assert!(
                !active || world.record().state == ThreadState::Active,
                "seed {seed}: settled while running"
            );
        }
    }
}

#[test]
fn what_takes_time_says_when_it_began_and_ended() {
    let mut world = World::new();
    world.send("go");
    let times = |decision: &Decision| {
        let item = decision.events.iter().rev().find_map(|event| match event {
            Event::Item(item) => Some((item.started, item.ended)),
            _ => None,
        });
        item.unwrap()
    };
    let (slow, cut) = (ItemId::new(), ItemId::new());
    let began = times(&world.report(ProviderEvent::Item { id: slow, kind: tool(ToolState::Running) }));
    let start = began.0.unwrap();
    assert_eq!(began.1, None);
    // Another report about the same tool does not start it again.
    let still = times(&world.report(ProviderEvent::Item { id: slow, kind: tool(ToolState::Running) }));
    assert_eq!(still, began);
    let done = times(&world.report(ProviderEvent::Item { id: slow, kind: tool(ToolState::Done) }));
    assert_eq!(done, (Some(start), Some(start + 2)));

    // What comes finished took no time anyone saw.
    let at_once = ProviderEvent::Item { id: ItemId::new(), kind: tool(ToolState::Done) };
    assert_eq!(times(&world.report(at_once)), (None, None));

    let began = times(&world.report(ProviderEvent::Item { id: cut, kind: tool(ToolState::Running) }));
    let end = world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: None });
    assert_eq!(times(&end), (began.0, began.0.map(|it| it + 1)));
}

#[test]
fn the_files_of_a_turn_are_kept_once_until_they_are_not() {
    let mut world = World::new();
    let (thread, turn) = (world.thread, TurnId::new());
    for (keep, kept) in [(true, vec![turn]), (true, vec![turn]), (false, vec![]), (false, vec![])] {
        world.run(Command::KeepFiles { thread, turn, keep });
        assert_eq!(world.state.threads[&thread].kept, kept);
    }
}

#[test]
fn a_linked_pull_request_is_linked_once_and_kept_as_last_seen() {
    let mut world = World::new();
    let (thread, project) = (world.thread, ProjectId::new());
    let pull = |title: &str| {
        LinkedItem::Pull(Box::new(Pull { number: 7, title: title.to_owned(), ..Pull::default() }))
    };
    let link = |title: &str| Command::Link { thread, project, item: pull(title) };
    world.refused(link("Before"));
    world.run(Command::AddProject { id: project, name: "notes".into(), root: "/notes".into() });
    world.run(link("Before"));
    let since = world.state.threads[&thread].links[0].at;
    world.now += 10;
    world.run(link("After"));
    let links = world.state.threads[&thread].links.clone();
    assert_eq!(links, [Linked { project, item: pull("After"), at: since }]);

    let key = links[0].key();
    world.run(Command::Unlink { thread, link: LinkKey { issue: true, ..key } });
    assert_eq!(world.state.threads[&thread].links.len(), 1, "an issue may have the same number");
    world.run(Command::Unlink { thread, link: key });
    assert!(world.state.threads[&thread].links.is_empty());
}

#[test]
fn only_threads_that_nobody_needs_are_stale() {
    let stale = |prepare: &dyn Fn(&mut World)| {
        let mut world = World::new();
        prepare(&mut world);
        world.state.stale(world.now + SETTLED_AFTER) == [world.thread]
    };
    assert!(stale(&|_| {}));
    let world = World::new();
    assert_eq!(world.state.stale(world.now + SETTLED_AFTER - 10), []);

    assert!(!stale(&|it| drop(it.send("go on"))));
    assert!(!stale(&|it| drop(it.run(Command::Pin { thread: it.thread, pinned: true }))));
    assert!(!stale(&|it| drop(it.run(Command::SettleAlone { thread: it.thread, on: false }))));
    let later = Some(SETTLED_AFTER);
    assert!(!stale(&|it| drop(it.run(Command::Snooze { thread: it.thread, until: later }))));
    for state in [ThreadState::Settled, ThreadState::Archived] {
        assert!(!stale(&|it| drop(it.run(Command::SetState { thread: it.thread, state }))));
    }
}

#[test]
fn a_thread_that_was_brought_back_stays_for_a_while() {
    let mut world = World::new();
    let thread = world.thread;
    world.now += SETTLED_AFTER;
    assert_eq!(world.state.stale(world.now), [thread]);
    world.run(Command::SetState { thread, state: ThreadState::Settled });
    let updated = world.record().updated;
    world.run(Command::SetState { thread, state: ThreadState::Active });
    assert_eq!(world.state.stale(world.now), []);
    // Looking at it again is no work, so its place in the list stays.
    assert_eq!(world.record().updated, updated);
    assert_eq!(world.state.stale(world.now + SETTLED_AFTER), [thread]);
}

#[test]
fn an_agent_that_goes_on_by_itself_has_a_turn_of_its_own() {
    let mut world = World::new();
    world.run(Command::SetState { thread: world.thread, state: ThreadState::Settled });
    let own = TurnId::new();
    world.report(ProviderEvent::OwnTurn { turn: own });
    let turn = world.state.turns[&world.thread].clone();
    assert_eq!((turn.id, turn.state, turn.on_its_own), (own, TurnState::Running, true));
    assert_eq!(world.record().state, ThreadState::Active);
    world.ask();
    assert_eq!(world.state.turns[&world.thread].state, TurnState::Waiting);
    // Only its own end ends it.
    let ended = |turn| ProviderEvent::OwnTurnEnded { turn, how: Ended::Finished, usage: None };
    assert_eq!(world.report(ended(TurnId::new())), Decision::default());
    world.report(ended(own));
    assert!(world.state.active_turn(world.thread).is_none() && world.state.requests.is_empty());

    // A message that was sent first keeps its turn until its own end.
    world.run(Command::Send {
        thread: world.thread,
        text: "go".into(),
        attachments: Vec::new(),
        delivery: Delivery::default(),
    });
    let users = world.state.turns[&world.thread].id;
    assert_eq!(world.report(ProviderEvent::OwnTurn { turn: own }), Decision::default());
    assert_eq!(world.report(ended(own)), Decision::default());
    assert_eq!(world.state.active_turn(world.thread).map(|it| it.id), Some(users));
}

#[test]
fn a_running_turn_says_how_full_the_context_is() {
    let mut world = World::new();
    let full =
        |used| ProviderEvent::Context(crucible_proto::Context { used, size: Some(100), compacts: None });
    assert_eq!(world.report(full(1)), Decision::default(), "no turn runs");
    world.send("go");
    world.report(full(40));
    let context = |world: &World| world.state.turns[&world.thread].usage.as_ref().and_then(|it| it.context);
    assert_eq!(context(&world).map(|it| it.used), Some(40));
    assert_eq!(world.report(full(40)), Decision::default(), "nothing new");
    // Without its own end, the last one stays.
    world.report(ProviderEvent::Exited { error: None });
    assert_eq!(world.state.turns[&world.thread].state, TurnState::Interrupted);
    assert_eq!(context(&world).map(|it| it.used), Some(40));
}

#[test]
fn what_the_agent_brings_along_stays_with_the_turn() {
    use crucible_proto::{Share, ShareKind};
    let mut world = World::new();
    let setup = vec![Share { kind: ShareKind::Skills, tokens: 900, pieces: Vec::new() }];
    let event = || ProviderEvent::Setup(setup.clone());
    assert_eq!(world.report(event()), Decision::default(), "there is no turn yet");
    world.send("go");
    world.report(event());
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: Some(Usage::default()) });
    let known = |world: &World| world.state.turns[&world.thread].usage.clone().unwrap_or_default().setup;
    assert_eq!(known(&world), setup);
    assert_eq!(world.report(event()), Decision::default(), "nothing new");
    // An answer that comes late belongs to the turn it was asked in.
    world.report(ProviderEvent::Setup(Vec::new()));
    assert!(known(&world).is_empty());
}

#[test]
fn what_goes_on_in_the_background_is_known_and_ends_with_the_session() {
    let mut world = World::new();
    let mut tasks = vec![Background {
        call: None,
        file: None,
        id: "b1".into(),
        title: "npm run dev".into(),
        class: ToolClass::Command,
        since: 0,
    }];
    world.report(ProviderEvent::Background(tasks.clone()));
    tasks[0].since = world.now;
    assert_eq!(world.record().background, tasks);
    assert_eq!(world.report(ProviderEvent::Background(tasks.clone())), Decision::default());

    let (thread, id) = (world.thread, String::from("b1"));
    let stop = world.run(Command::StopBackground { thread, id: id.clone() });
    assert_eq!(stop.effects, [Effect::StopBackground { thread, id }]);
    let unknown = Command::StopBackground { thread, id: "b2".into() };
    assert_eq!(world.input(Input::Command(unknown)).unwrap_err().reason, Some(Reason::NothingRuns));

    world.report(ProviderEvent::Exited { error: None });
    assert!(world.record().background.is_empty());
    world.report(ProviderEvent::Background(tasks));
    world.input(Input::Recover).unwrap();
    assert!(world.record().background.is_empty());
}

#[test]
fn a_workflow_goes_on_after_its_turn_until_the_session_is_over() {
    use crucible_proto::{Flow, FlowAgent};
    let mut world = World::new();
    world.send("go");
    let begun = world.state.turns[&world.thread].id;
    let id = ItemId::new();
    let flow = |name: &str| {
        let agent = FlowAgent {
            index: 1,
            name: "one".into(),
            phase: None,
            model: None,
            attempt: 1,
            state: Some(ToolState::Running),
            started: Some(1),
            ended: None,
            task: String::new(),
            result: String::new(),
        };
        let (call, name) = ("w".into(), name.into());
        let (about, script) = Default::default();
        let state = ToolState::Running;
        ItemKind::Flow(Flow { call, name, about, script, phases: Vec::new(), agents: vec![agent], state })
    };
    world.report(ProviderEvent::Item { id, kind: flow("a") });
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: None });
    let ItemKind::Flow(open) = &world.state.open_items[&id].kind else { panic!("it goes on") };
    assert_eq!(open.state, ToolState::Running);
    // What it says later stays where it began, also while another turn runs.
    for name in ["b", "c"] {
        let told = world.report(ProviderEvent::Item { id, kind: flow(name) });
        assert!(told.events.iter().any(|it| matches!(it, Event::Item(it) if it.turn == begun)), "{told:?}");
        world.send("and this");
    }
    let over = world.report(ProviderEvent::Exited { error: None });
    let ended = over.events.iter().find_map(|it| match it {
        Event::Item(Item { kind: ItemKind::Flow(flow), ended, .. }) => Some((flow, ended)),
        _ => None,
    });
    let (flow, ended) = ended.expect("the session is over");
    assert_eq!((flow.state, flow.agents[0].state), (ToolState::Cancelled, Some(ToolState::Cancelled)));
    assert!(ended.is_some() && world.state.open_items.is_empty());
}

/// A step of the call `parent`, or one of the agent itself.
fn call(name: &str, parent: Option<&str>, class: ToolClass, state: ToolState) -> ItemKind {
    let ItemKind::Tool(it) = tool(state) else { unreachable!() };
    ItemKind::Tool(Tool { call: name.into(), class, parent: parent.map(str::to_owned), ..it })
}

fn helpers(calls: &[&str]) -> ProviderEvent {
    let task = |it: &&str| Background {
        id: format!("task-{it}"),
        call: Some((*it).into()),
        file: None,
        title: "Look".into(),
        class: ToolClass::Task,
        since: 0,
    };
    ProviderEvent::Background(calls.iter().map(task).collect())
}

/// The items of a decision, with the state of those that are calls.
fn told(decision: &Decision) -> Vec<(ItemId, TurnId, Option<ToolState>)> {
    let items = decision.events.iter().filter_map(|it| match it {
        Event::Item(item) => Some(item),
        _ => None,
    });
    let state = |it: &ItemKind| if let ItemKind::Tool(it) = it { Some(it.state) } else { None };
    items.map(|it| (it.id, it.turn, state(&it.kind))).collect()
}

/// A subagent that goes on in the background, with a step that runs. The turn it began in is over.
fn helped() -> (World, TurnId, ItemId) {
    let mut world = World::new();
    world.send("go");
    let turn = world.state.turns[&world.thread].id;
    let task = |state| call("task", None, ToolClass::Task, state);
    let (id, step) = (ItemId::new(), ItemId::new());
    world.report(ProviderEvent::Item { id, kind: task(ToolState::Running) });
    let kind = call("step", Some("task"), ToolClass::Command, ToolState::Running);
    world.report(ProviderEvent::Item { id: step, kind });
    world.report(ProviderEvent::Item { id, kind: task(ToolState::Done) });
    world.report(helpers(&["task"]));
    world.report(finished());
    (world, turn, step)
}

#[test]
fn a_step_of_a_subagent_in_the_background_ends_as_it_really_did() {
    let mut world = World::new();
    world.send("go");
    let turn = world.state.turns[&world.thread].id;
    let (own, step, other, deep) = (ItemId::new(), ItemId::new(), ItemId::new(), ItemId::new());
    let running = ToolState::Running;
    let report = |world: &mut World, id, kind| world.report(ProviderEvent::Item { id, kind });
    for name in ["task", "waits"] {
        report(&mut world, ItemId::new(), call(name, None, ToolClass::Task, ToolState::Done));
    }
    report(&mut world, own, call("own", None, ToolClass::Command, running));
    report(&mut world, step, call("step", Some("task"), ToolClass::Command, running));
    report(&mut world, other, call("other", Some("waits"), ToolClass::Command, running));
    // A subagent of that subagent, for which it waits.
    let nested = ItemId::new();
    report(&mut world, nested, call("nested", Some("task"), ToolClass::Task, running));
    report(&mut world, deep, call("deep", Some("nested"), ToolClass::Command, running));
    world.report(helpers(&["task"]));

    let over = world.report(finished());
    let done = Some(ToolState::Done);
    assert_eq!(told(&over).len(), 2, "{over:?}");
    assert!(told(&over).contains(&(own, turn, done)) && told(&over).contains(&(other, turn, done)));
    let rested = (world.record().clone(), world.state.turns[&world.thread].clone());

    let more = world.report(ProviderEvent::Append { id: step, text: "one line".into() });
    assert!(matches!(&more.events[..], [Event::Append { item, .. }] if *item == step));
    let failed = report(&mut world, step, call("step", Some("task"), ToolClass::Command, ToolState::Failed));
    assert_eq!(told(&failed), [(step, turn, Some(ToolState::Failed))]);
    let Event::Item(item) = &failed.events[0] else { panic!("{failed:?}") };
    assert!(item.started.is_some() && item.ended == Some(world.now));
    // It goes on with new ones, also deeper down.
    let next = ItemId::new();
    let begun = report(&mut world, next, call("next", Some("nested"), ToolClass::Read, running));
    assert_eq!(told(&begun), [(next, turn, Some(running))]);
    let said = ItemKind::Said { text: "Found it.".into(), parent: "task".into() };
    assert_eq!(told(&report(&mut world, ItemId::new(), said)).len(), 1);
    // The turn stays as it ended, and so does the thread.
    assert_eq!((world.record(), &world.state.turns[&world.thread]), (&rested.0, &rested.1));
    // The agent itself, and a subagent that ended with the turn, have nothing more to say.
    let late = call("own", None, ToolClass::Command, ToolState::Failed);
    assert_eq!(report(&mut world, own, late), Decision::default());
    let late = call("other", Some("waits"), ToolClass::Command, ToolState::Failed);
    assert_eq!(report(&mut world, other, late), Decision::default());

    // What it leaves behind is closed, for nobody will tell of it.
    let over = world.report(helpers(&[]));
    let closed = told(&over);
    assert_eq!(closed.len(), 3, "{closed:?}");
    for left in [nested, deep, next] {
        assert!(closed.contains(&(left, turn, Some(ToolState::Cancelled))), "{closed:?}");
    }
    assert!(world.state.open_items.is_empty());
    let late = call("step", Some("task"), ToolClass::Command, running);
    assert_eq!(report(&mut world, ItemId::new(), late), Decision::default());
}

#[test]
fn late_steps_stay_in_the_turn_of_their_subagent() {
    let (mut world, first, step) = helped();
    world.state.threads.get_mut(&world.thread).unwrap().restored = true;
    world.send("and this");
    let second = world.state.turns[&world.thread].id;
    let new = ItemId::new();
    let kind = |name, state| call(name, Some("task"), ToolClass::Command, state);
    let begun = world.report(ProviderEvent::Item { id: new, kind: kind("new", ToolState::Running) });
    assert_eq!(told(&begun), [(new, first, Some(ToolState::Running))]);
    // It says nothing about the agent, which has not begun with the new message.
    assert!(world.turn() == TurnState::Starting && world.record().restored);
    world.report(ProviderEvent::Working);
    let ended = world.report(ProviderEvent::Item { id: step, kind: kind("step", ToolState::Done) });
    assert_eq!(told(&ended), [(step, first, Some(ToolState::Done))]);

    // One that it starts in the background itself belongs there as well.
    let task = |state| call("inner", Some("task"), ToolClass::Task, state);
    let inner = ItemId::new();
    world.report(ProviderEvent::Item { id: inner, kind: task(ToolState::Running) });
    world.report(ProviderEvent::Item { id: inner, kind: task(ToolState::Done) });
    world.report(helpers(&["task", "inner"]));
    let over = world.report(finished());
    assert!(told(&over).is_empty(), "{over:?}");
    let over = world.report(helpers(&["inner"]));
    assert_eq!(told(&over), [(new, first, Some(ToolState::Cancelled))]);
    let kind = call("deep", Some("inner"), ToolClass::Read, ToolState::Running);
    let begun = world.report(ProviderEvent::Item { id: ItemId::new(), kind });
    assert_eq!(told(&begun)[0].1, first);
    assert_ne!(first, second);
}

#[test]
fn a_subagent_goes_on_when_only_the_turn_is_stopped() {
    let (mut world, first, step) = helped();
    world.send("and this");
    let own = ItemId::new();
    let kind = call("own", None, ToolClass::Command, ToolState::Running);
    world.report(ProviderEvent::Item { id: own, kind });
    world.run(Command::Stop { thread: world.thread });
    let over = world.report(ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None });
    assert_eq!(
        told(&over).iter().map(|it| (it.0, it.2)).collect::<Vec<_>>(),
        [(own, Some(ToolState::Cancelled))]
    );
    let kind = call("step", Some("task"), ToolClass::Command, ToolState::Done);
    let ended = world.report(ProviderEvent::Item { id: step, kind });
    assert_eq!(told(&ended), [(step, first, Some(ToolState::Done))]);
}

#[test]
fn nothing_of_a_subagent_runs_longer_than_its_session() {
    let cancelled = Some(ToolState::Cancelled);
    let closes = |world: &World, decision: &Decision, step, turn| {
        assert_eq!(
            told(decision).iter().filter(|it| it.0 == step).collect::<Vec<_>>(),
            [&(step, turn, cancelled)]
        );
        assert!(world.state.open_items.values().all(|it| it.id != step), "{decision:?}");
    };
    // The process is gone, at rest and during another turn.
    let (mut world, turn, step) = helped();
    let over = world.report(ProviderEvent::Exited { error: None });
    closes(&world, &over, step, turn);
    let (mut world, turn, step) = helped();
    world.send("and this");
    let over = world.report(ProviderEvent::Exited { error: None });
    closes(&world, &over, step, turn);
    // The daemon starts anew.
    let (mut world, turn, step) = helped();
    let over = world.input(Input::Recover).unwrap();
    closes(&world, &over, step, turn);
    // A new session begins, or the turn is taken back. Then it is closed before it is cut out.
    let (mut world, turn, step) = helped();
    let thread = world.thread;
    let (text, attachments, delivery) = ("new".into(), Vec::new(), Delivery::Fresh);
    let over = world.run(Command::Send { thread, text, attachments, delivery });
    closes(&world, &over, step, turn);
    let (mut world, turn, step) = helped();
    world.state.threads.get_mut(&world.thread).unwrap().rewound = Some(Rewound { turn, to: None });
    let over = world.send("again");
    closes(&world, &over, step, turn);
    assert!(matches!(over.events[0], Event::Item(_)));
    // Deleting the thread leaves nothing.
    let (mut world, ..) = helped();
    world.run(Command::DeleteThread { thread: world.thread });
    assert_eq!(world.state, State::default());
}

#[test]
fn a_late_step_goes_on_in_the_thread_and_not_in_its_fork() {
    let (mut world, mut conversation) = talked(&["one"]);
    let thread = world.thread;
    let (id, turn) = (ItemId::new(), conversation.turns[0].id);
    let kind = call("step", Some("task"), ToolClass::Command, ToolState::Running);
    conversation.items.push(Item { id, thread, turn, started: Some(1), ended: None, kind });
    let fork = Command::Fork { id: ThreadId::new(), thread, before: None, branch: None, side: false };
    let forked = world.input(within(fork, &conversation)).unwrap();
    assert!(told(&forked).iter().any(|it| it.2 == Some(ToolState::Cancelled)), "{forked:?}");
}

#[test]
fn the_user_decides_when_crucible_tidies_up() {
    let mut world = World::new();
    let thread = world.thread;
    world.run(Command::SetTerms { terms: Terms { settle: 1, clean: 0, forget: 0, ..Terms::default() } });
    assert_eq!(world.state.stale(world.now + DAY), [thread]);
    world.run(Command::SetTerms { terms: Terms { settle: 0, clean: 1, forget: 0, ..Terms::default() } });
    assert_eq!(world.state.stale(world.now + 1000 * DAY), []);

    let project = ProjectId::new();
    world.run(Command::AddProject { id: project, name: "p".into(), root: "/p".into() });
    world.run(Command::SetState { thread, state: ThreadState::Settled });
    let record = world.state.threads.get_mut(&thread).unwrap();
    (record.project, record.branch) = (Some(project), Some("work".into()));
    let unused = |world: &World| world.state.unused_worktrees(world.now + 1000 * DAY).len();
    assert_eq!(unused(&world), 1);
    world.run(Command::KeepBuilds { project, keep: true });
    assert_eq!(unused(&world), 0);
    world.run(Command::KeepBuilds { project, keep: false });
    world.run(Command::RenameProject { project, name: " Harbor ".into() });
    assert_eq!(world.state.projects[&project].name, "Harbor");
    assert_eq!(world.refused(Command::RenameProject { project, name: " ".into() }), FailureKind::Invalid);
    let icon = |name: &str| Some(ProjectIcon::Icon { name: name.into(), color: "teal".into() });
    world.run(Command::SetIcon { project, icon: icon("rocket") });
    assert_eq!(world.state.projects[&project].icon, icon("rocket"));
    assert_eq!(world.refused(Command::SetIcon { project, icon: icon("<svg>") }), FailureKind::Invalid);
    world.run(Command::PinProject { project, pinned: true });
    world.run(Command::ArchiveProject { project, archived: true });
    let known = &world.state.projects[&project];
    assert!(known.pinned && known.archived);
    let action = |name: &str, command: &str| ProjectAction {
        name: name.into(),
        command: command.into(),
        ..Default::default()
    };
    let actions = vec![action("Test", "cargo test"), action("Start", "cargo run")];
    world.run(Command::SetActions { project, actions: actions.clone() });
    assert_eq!(world.state.projects[&project].actions, actions);
    for actions in [vec![action("Test", " ")], vec![action("a", "b"), action("a", "c")]] {
        assert_eq!(world.refused(Command::SetActions { project, actions }), FailureKind::Invalid);
    }
    // Without any it goes by none, until it takes those for all projects again.
    let all = vec![action("Lint", "cargo clippy")];
    let defaults = Box::new(Defaults { actions: all.clone(), ..Defaults::default() });
    world.run(Command::SetDefaults { defaults });
    let used = |world: &World| world.state.defaults.actions_of(&world.state.projects[&project]).to_vec();
    assert_eq!(used(&world), actions);
    world.run(Command::SetActions { project, actions: Vec::new() });
    assert!(used(&world).is_empty());
    world.run(Command::ShareActions { project });
    assert_eq!(used(&world), all);
    world.run(Command::SetTerms { terms: Terms { settle: 1, clean: 0, forget: 0, ..Terms::default() } });
    assert_eq!(unused(&world), 0);
}

#[test]
fn a_worktree_is_unused_a_while_after_its_last_thread_was_settled() {
    let mut world = World::new();
    let thread = world.thread;
    let record = |world: &mut World, change: &dyn Fn(&mut Thread)| {
        change(world.state.threads.get_mut(&thread).unwrap())
    };
    let unused = |world: &World, later: Time| world.state.unused_worktrees(world.now + later).len();
    world.run(Command::SetState { thread, state: ThreadState::Settled });
    // The folder is the user's unless the thread has a branch of its own.
    assert_eq!(unused(&world, CLEANED_AFTER), 0);
    record(&mut world, &|it| it.branch = Some("work".into()));
    assert_eq!(unused(&world, CLEANED_AFTER), 1);
    assert_eq!(unused(&world, CLEANED_AFTER - 10), 0);

    // Archiving goes on counting, and bringing it back starts over.
    let settled = world.state.threads[&thread].settled;
    world.now += 1000;
    world.run(Command::SetState { thread, state: ThreadState::Archived });
    assert_eq!(world.state.threads[&thread].settled, settled);
    world.run(Command::SetState { thread, state: ThreadState::Active });
    assert_eq!(unused(&world, CLEANED_AFTER), 0);
    world.now += 1000;
    world.run(Command::SetState { thread, state: ThreadState::Settled });
    assert!(world.state.threads[&thread].settled > settled);

    // Everyone in it has to be done.
    let other =
        Thread { id: ThreadId::new(), state: ThreadState::Active, ..world.state.threads[&thread].clone() };
    world.state.threads.insert(other.id, other);
    assert_eq!(unused(&world, 2 * CLEANED_AFTER), 0);
}

#[test]
fn a_branch_gets_another_name_only_if_the_thread_is_still_on_it() {
    let mut world = World::new();
    let branched = |was: &str, branch: &str| Input::Branched {
        thread: world.thread,
        was: was.into(),
        branch: branch.into(),
    };
    let (first, second) = (branched("one", "two"), branched("two", "three"));
    assert_eq!(world.input(first.clone()).unwrap(), Decision::default(), "it has none");
    let (thread, project, workdir) = (world.thread, world.record().project, "/tree".into());
    world.input(Input::Moved { thread, project, workdir, branch: Some("one".into()) }).unwrap();
    world.send("a turn may run meanwhile");
    world.input(first.clone()).unwrap();
    assert_eq!(world.input(first).unwrap(), Decision::default());
    world.input(second).unwrap();
    assert_eq!(world.record().branch.as_deref(), Some("three"));
}

#[test]
fn an_agent_whose_files_went_back_is_told_until_it_has_worked() {
    let mut world = World::new();
    let restored = Input::Restored { thread: world.thread };
    // Without a session there is nothing it could remember.
    assert_eq!(world.input(restored.clone()).unwrap(), Decision::default());
    world.report(ProviderEvent::Session { native: "one".into() });
    world.input(restored.clone()).unwrap();
    assert!(world.record().restored);

    // The message did not reach it.
    world.send("first");
    world.report(ProviderEvent::Exited { error: Some("not signed in".into()) });
    assert!(world.record().restored);

    world.send("second");
    world.report(ProviderEvent::Working);
    assert!(!world.record().restored);
    assert_eq!(world.turn(), TurnState::Running);
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: None });

    // A turn may end without having said that it runs, and the next one starts at once.
    world.input(restored).unwrap();
    world.send("third");
    world.send("fourth");
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: None });
    assert!(!world.record().restored);
}

#[test]
fn summing_up_the_conversation_tells_the_agent_nothing_else() {
    let mut world = World::new();
    world.report(ProviderEvent::Session { native: "one".into() });
    world.input(Input::Restored { thread: world.thread }).unwrap();
    world.send(COMPACT);
    world.report(ProviderEvent::Working);
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: None });
    assert!(world.record().restored);
    world.send("go on");
    world.report(ProviderEvent::Working);
    assert!(!world.record().restored);
}

#[test]
fn the_conversation_is_summed_up_without_a_message() {
    let mut world = World::new();
    world.send("one");
    let compact = |idle| Command::Compact { thread: world.thread, idle };
    let (first, idle) = (compact(false), compact(true));
    assert_eq!(world.refused(first.clone()), FailureKind::Conflict);
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: None });
    let before = world.record().clone();
    let decision = world.run(first);
    assert!(matches!(&decision.effects[..], [Effect::Deliver { text, .. }] if text == COMPACT));
    assert!(
        decision.events.iter().all(|it| !matches!(it, Event::Item(Item { kind: ItemKind::User { .. }, .. })))
    );
    assert_eq!(*world.record(), before, "nothing of it is news");
    // What is sent meanwhile waits, also where it could go into a turn.
    world.steer = true;
    world.report(ProviderEvent::Working);
    world.run(Command::Send {
        thread: world.thread,
        text: "two".into(),
        attachments: Vec::new(),
        delivery: Delivery::Steer,
    });
    assert_eq!(world.record().queue.len(), 1);
    let full = |kept| {
        let context = Some(crucible_proto::Context { used: Idle::LEAST, size: None, compacts: None });
        Some(Usage { context, kept: Some(kept), ..Usage::default() })
    };
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: full(1_000_000) });
    assert!(world.record().queue.is_empty());
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: full(1_000_000) });

    // Shortly before it is forgotten, if the user wants that, and once.
    assert_eq!(world.state.to_compact(990_000, |_| None), []);
    world.state.terms.idle = Idle::Expiring;
    assert_eq!(world.state.to_compact(500_000, |_| None), []);
    assert_eq!(world.state.to_compact(1_000_000, |_| None), [], "it is too late");
    assert_eq!(world.state.to_compact(990_000, |_| None), std::slice::from_ref(&idle));
    assert_eq!(world.state.to_compact(990_000, |_| Some(Idle::Never)), [], "the account has its own rule");
    world.run(idle);
    assert_eq!(world.state.to_compact(990_000, |_| None), []);
    world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: full(1_000_000) });
    assert_eq!(world.state.to_compact(990_000, |_| None), []);
}

#[test]
fn attachments_stay_with_their_message() {
    let mut world = World::new();
    let image = |name: &str| Attachment { name: name.into(), path: format!("/{name}"), image: true };
    let send = |thread, name: &str| Command::Send {
        thread,
        text: String::new(),
        attachments: vec![image(name)],
        delivery: Delivery::Queue,
    };
    let decision = world.run(send(world.thread, "plan.png"));
    assert!(
        matches!(decision.effects.as_slice(), [Effect::Deliver { attachments, .. }] if *attachments == [image("plan.png")])
    );
    assert_eq!(world.state.threads[&world.thread].title, "plan.png");
    world.run(send(world.thread, "next.png"));
    assert_eq!(world.state.threads[&world.thread].queue[0].attachments, [image("next.png")]);
    world.report(ProviderEvent::Working);
    let decision = world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: None });
    let said = decision.events.iter().find_map(|it| match it {
        Event::Item(Item { kind: ItemKind::User { attachments, .. }, .. }) => Some(attachments.clone()),
        _ => None,
    });
    assert_eq!(said, Some(vec![image("next.png")]));
}

#[test]
fn a_thread_starts_at_another_one_only_on_a_branch_in_the_same_project() {
    let mut world = World::new();
    let (project, other) = (ProjectId::new(), ProjectId::new());
    for (id, root) in [(project, "/p"), (other, "/o")] {
        world.run(Command::AddProject { id, name: "p".into(), root: root.into() });
    }
    let create = |project, branch: Option<&str>, base: Option<&str>, origin| {
        let id = ThreadId::new();
        let command = Command::CreateThread {
            id,
            project,
            account: "test".into(),
            workdir: "/p".into(),
            branch: branch.map(Into::into),
            base: base.map(Into::into),
            origin,
            beside: None,
            remote: None,
            model: None,
            effort: None,
            mode: Mode::Full,
        };
        (id, command)
    };
    let (first, command) = create(Some(project), None, None, None);
    world.run(command);
    let origin = Some(Origin { thread: first, turn: TurnId::new() });
    let free = Some(Origin { thread: world.thread, turn: TurnId::new() });
    let unknown = Some(Origin { thread: ThreadId::new(), turn: TurnId::new() });
    for refused in [
        create(Some(project), None, None, origin),
        create(Some(project), Some("b"), Some("main"), origin),
        create(Some(other), Some("b"), None, origin),
        create(None, Some("b"), None, free),
    ] {
        assert_eq!(world.refused(refused.1), FailureKind::Invalid);
    }
    let (_, command) = create(Some(project), Some("b"), None, unknown);
    assert_eq!(world.refused(command), FailureKind::NotFound);
    let (second, command) = create(Some(project), Some("b"), None, origin);
    world.run(command);
    assert_eq!(world.state.threads[&second].origin, origin);
}

#[test]
fn a_project_in_another_folder_is_not_trusted_there() {
    let mut world = World::new();
    let (project, other) = (ProjectId::new(), ProjectId::new());
    for (id, root) in [(project, "/p"), (other, "/o")] {
        world.run(Command::AddProject { id, name: "p".into(), root: root.into() });
    }
    world.run(Command::TrustProject { project, trusted: true });
    let to = |root: &str| Input::Rooted { project, root: root.into() };
    assert_eq!(world.input(to("/o")).unwrap_err().reason, Some(Reason::KnownProject));
    world.input(to("/n")).unwrap();
    let moved = &world.state.projects[&project];
    assert_eq!((&*moved.root, moved.trusted), ("/n", false));
}

#[test]
fn turns_in_the_same_folder_at_the_same_time_share_their_changes() {
    let mut world = World::new();
    let first = world.thread;
    let mut add = |workdir: &str| {
        let id = ThreadId::new();
        world.run(Command::CreateThread {
            id,
            project: None,
            account: "test".into(),
            workdir: workdir.into(),
            branch: None,
            base: None,
            origin: None,
            beside: None,
            remote: None,
            model: None,
            effort: None,
            mode: Mode::Supervised,
        });
        id
    };
    let (second, elsewhere) = (add("/work"), add("/other"));
    let shared = |world: &World, thread: ThreadId| world.state.turns[&thread].shared;
    for thread in [first, elsewhere] {
        world.thread = thread;
        world.send("one");
    }
    assert!(!shared(&world, first) && !shared(&world, elsewhere));
    world.thread = second;
    world.send("two");
    assert!(shared(&world, first) && shared(&world, second) && !shared(&world, elsewhere));

    // It stays that way to the end, and the next one is alone again.
    world.thread = first;
    world.report(finished());
    world.thread = second;
    world.report(finished());
    assert!(shared(&world, first) && shared(&world, second));
    world.send("three");
    assert!(!shared(&world, second) && shared(&world, first));
}

#[test]
fn only_a_resting_thread_on_its_own_branch_is_settled_by_its_pull_request() {
    let settles = |prepare: &dyn Fn(&mut World)| {
        let mut world = World::new();
        world.state.threads.get_mut(&world.thread).unwrap().branch = Some("work".into());
        prepare(&mut world);
        let found: Vec<_> = world.state.may_settle_by_pull().iter().map(|it| it.id).collect();
        found == [world.thread]
    };
    assert!(settles(&|_| {}));
    // Without a branch of its own there is no pull request that is only its own.
    assert!(!settles(&|it| it.state.threads.get_mut(&it.thread).unwrap().branch = None));
    assert!(!settles(&|it| drop(it.send("go on"))));
    assert!(!settles(&|it| drop(it.run(Command::Pin { thread: it.thread, pinned: true }))));
    let later = Some(SETTLED_AFTER);
    assert!(!settles(&|it| drop(it.run(Command::Snooze { thread: it.thread, until: later }))));
    assert!(!settles(&|it| drop(
        it.run(Command::SetState { thread: it.thread, state: ThreadState::Archived })
    )));
    // That it settles after some days is another matter.
    assert!(settles(&|it| it.state.terms.settle = 0));
}

#[test]
fn a_worktree_goes_only_where_nobody_works_and_the_user_wants_it() {
    const DAY: Time = 24 * 60 * 60 * 1000;
    let due = |rules: Clearing, prepare: &dyn Fn(&mut World)| {
        let mut world = World::new();
        let thread = world.state.threads.get_mut(&world.thread).unwrap();
        (thread.branch, thread.workdir) = (Some("work".into()), "/trees/one".into());
        thread.updated = 10 * DAY;
        world.state.trees.clearing = rules;
        prepare(&mut world);
        world.state.resting_worktrees(13 * DAY).iter().map(|it| it.due).collect::<Vec<_>>()
    };
    let idle = |days| Clearing { idle: Some(days), ..Clearing::default() };
    assert_eq!(due(Clearing::default(), &|_| {}), [false]);
    assert_eq!((due(idle(3), &|_| {}), due(idle(4), &|_| {})), (vec![true], vec![false]));
    assert!(due(idle(3), &|it| drop(it.send("go on"))).is_empty());
    let settled = Clearing { settled: Some(0), ..Clearing::default() };
    assert_eq!(due(settled, &|_| {}), [false]);
    let settle = |it: &mut World| it.state.threads.get_mut(&it.thread).unwrap().state = ThreadState::Settled;
    assert_eq!(due(settled, &settle), [true]);
    // Without a branch of its own, the folder is the user's.
    assert!(due(idle(1), &|it| it.state.threads.get_mut(&it.thread).unwrap().branch = None).is_empty());
}

/// The turn of the thread fails, with a limit that is reached until then.
fn limited(world: &mut World, resets: Time) -> TurnId {
    world.send("work");
    let limit = Limit {
        window: "five_hour".into(),
        lasts: None,
        used: Some(1.0),
        resets: Some(resets),
        warned: false,
        reached: true,
    };
    let usage = Usage { limits: vec![limit], ..Usage::default() };
    world.report(ProviderEvent::TurnEnded { how: Ended::Failed("limit".into()), usage: Some(usage) });
    world.state.turns[&world.thread].id
}

#[test]
fn a_thread_that_a_limit_stopped_waits_and_goes_on_as_the_user_wants_it() {
    const RESETS: Time = 1_000;
    let mut world = World::new();
    let turn = limited(&mut world, RESETS);
    let thread = world.thread;
    let goes_on = |state: &State, now| {
        let commands = state.after_limits(now);
        matches!(&commands[..], [Command::Send { thread: it, .. }] if *it == thread)
    };
    assert_eq!(world.state.resumes(thread), Some((RESETS, false)));
    assert_eq!(world.state.after_limits(RESETS), []);

    // Out of sight until then, unless the user brings it back.
    world.state.terms.put_off = true;
    let away = Command::Snooze { thread, until: Some(RESETS) };
    assert_eq!(world.state.after_limits(10), std::slice::from_ref(&away));
    world.run(away);
    assert_eq!(world.state.after_limits(11), []);
    world.run(Command::Snooze { thread, until: None });
    assert_eq!(world.state.after_limits(12), []);

    // It goes on by itself only when it is time, not days later, and not against the user's word.
    world.state.terms.resume = true;
    assert!(!goes_on(&world.state, RESETS - 1) && goes_on(&world.state, RESETS));
    assert!(!goes_on(&world.state, RESETS + 2 * SETTLED_AFTER));
    world.run(Command::Resume { thread, turn, resumes: false });
    assert!(!goes_on(&world.state, RESETS));
    world.state.terms.resume = false;
    world.run(Command::Resume { thread, turn, resumes: true });
    assert!(goes_on(&world.state, RESETS));

    // What the user said counts for this turn alone. A limit that was over before is none.
    let next = limited(&mut world, RESETS);
    assert!(!goes_on(&world.state, RESETS));
    assert!(world.input(Input::Command(Command::Resume { thread, turn, resumes: true })).is_err());
    world.now = RESETS + 1;
    let late = limited(&mut world, RESETS);
    assert!(late != next && world.state.resumes(thread).is_none());
}

#[test]
fn a_turn_that_was_stopped_can_go_on() {
    let can = |world: &World| world.state.carry_on(world.thread).is_some();
    let mut world = World::new();
    world.send("work");
    world.run(Command::Stop { thread: world.thread });
    world.report(ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None });
    assert!(!can(&world), "its agent never began");

    world.send("work");
    world.report(ProviderEvent::Session { native: "it".into() });
    assert!(!can(&world), "it still works");
    world.run(Command::Stop { thread: world.thread });
    world.report(ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None });
    assert!(can(&world));
    let go_on = world.state.carry_on(world.thread).unwrap();
    world.run(go_on);
    world.report(ProviderEvent::TurnEnded { how: Ended::Failed("broken".into()), usage: None });
    assert!(!can(&world), "going on would only fail again");
    limited(&mut world, 1_000);
    assert!(can(&world));
}

#[test]
fn a_turn_that_ended_with_the_daemon_goes_on_if_nothing_else_happened() {
    let left = |prepare: &dyn Fn(&mut World)| {
        let mut world = World::new();
        world.send("work");
        let cut = world.state.cut_short();
        world.input(Input::Recover).unwrap();
        prepare(&mut world);
        world.state.go_on(&cut, world.now).len()
    };
    assert_eq!(left(&|_| {}), 1);
    assert_eq!(left(&|it| it.state.terms.carry_on = false), 0);
    assert_eq!(left(&|it| drop(it.send("something else"))), 0);
    let later = Some(SETTLED_AFTER);
    assert_eq!(left(&|it| drop(it.run(Command::Snooze { thread: it.thread, until: later }))), 0);
    let state = ThreadState::Settled;
    assert_eq!(left(&|it| drop(it.run(Command::SetState { thread: it.thread, state }))), 0);
    // An agent that never began gets the message itself, the others only hear that they may go on.
    for began in [false, true] {
        let mut world = World::new();
        world.send("work");
        if began {
            world.report(ProviderEvent::Working);
        }
        let cut = world.state.cut_short();
        world.input(Input::Recover).unwrap();
        let again = world.state.go_on(&cut, world.now).remove(0);
        assert_eq!(matches!(again, Input::Again { .. }), !began);
        let effects = world.input(again).unwrap().effects;
        assert_eq!(matches!(&effects[..], [Effect::Again { .. }]), !began);
        assert_eq!(world.turn(), TurnState::Starting);
    }
    // One that was stopped or never ran has nothing to go on with.
    let mut world = World::new();
    assert_eq!(world.state.cut_short(), []);
    world.send("work");
    world.run(Command::Stop { thread: world.thread });
    assert_eq!(world.state.cut_short(), []);
}

#[test]
fn a_session_that_is_lost_is_replaced_once() {
    let mut world = World::new();
    let lost = || ProviderEvent::Lost { error: Some("no such session".into()) };
    world.send("one");
    world.report(ProviderEvent::Session { native: "old".into() });
    world.report(finished());
    world.send("two");
    let turn = world.state.turns[&world.thread].id;
    let decision = world.report(lost());
    assert_eq!(decision.effects, [Effect::Again { thread: world.thread, turn }]);
    assert!(world.record().lost && world.turn() == TurnState::Starting);
    // It counts as told once the new one works.
    world.report(ProviderEvent::Session { native: "new".into() });
    assert!(world.record().lost);
    world.report(ProviderEvent::Working);
    assert!(!world.record().lost);
    assert_eq!(world.record().native.as_deref(), Some("new"));
    world.report(finished());

    // A new one that is lost as well only shows why.
    world.send("three");
    world.report(lost());
    assert!(world.report(lost()).effects.is_empty());
    assert_eq!(world.turn(), TurnState::Interrupted);
}

#[test]
fn a_question_outlives_the_daemon_and_its_answer_becomes_a_message() {
    let asked = || {
        let mut world = World::new();
        world.send("work");
        let id = RequestId::new();
        let question = Question {
            header: "Color".into(),
            text: "Which color?".into(),
            multiple: true,
            options: Vec::new(),
        };
        let kind = RequestKind::Question { questions: vec![question] };
        world.report(ProviderEvent::RequestOpened { id, native: "q".into(), kind });
        // A permission is for a call that is gone.
        world.ask();
        world.input(Input::Recover).unwrap();
        assert_eq!(world.turn(), TurnState::Interrupted);
        assert_eq!(world.state.requests.keys().collect::<Vec<_>>(), [&id]);
        (world, id)
    };
    let (mut world, request) = asked();
    let thread = world.thread;
    let answer = |answer| Command::Answer { thread, request, answer };
    assert_eq!(world.refused(answer(Answer::Allow)), FailureKind::Conflict);
    let choices = vec![vec!["red".into(), "blue".into()]];
    let sent = world.run(answer(Answer::Choices { choices }));
    let [Effect::Deliver { text, .. }] = &sent.effects[..] else { panic!("{sent:?}") };
    assert_eq!(text, "**Which color?**\nred, blue");
    assert!(world.state.requests.is_empty());

    let (mut world, request) = asked();
    let deny = Answer::Deny { reason: String::new() };
    let decision = world.run(Command::Answer { thread: world.thread, request, answer: deny });
    assert!(decision.effects.is_empty() && world.state.requests.is_empty());
    let (mut world, _) = asked();
    world.send("something else");
    assert!(world.state.requests.is_empty());
}

#[test]
fn work_in_the_background_can_ask_without_a_turn() {
    let agent = Background {
        id: "a".into(),
        call: None,
        file: None,
        title: "Look around".into(),
        class: ToolClass::Task,
        since: 0,
    };
    let begun = || {
        let mut world = World::new();
        world.send("work");
        world.report(ProviderEvent::Background(vec![agent.clone()]));
        world
    };
    let allow = |world: &mut World, request| {
        let answer = Answer::Allow;
        world.run(Command::Answer { thread: world.thread, request, answer }).effects
    };
    let native = "n1".to_owned();

    // Once the turn is over.
    let mut world = begun();
    world.report(finished());
    let request = world.ask();
    assert_eq!((world.turn(), world.state.requests.len()), (TurnState::Finished, 1));
    // A message goes its way meanwhile, and its turn does not take the question along when it ends.
    world.send("more");
    world.report(finished());
    let thread = world.thread;
    assert_eq!(
        allow(&mut world, request),
        [Effect::Answer { thread, native: native.clone(), answer: Answer::Allow }]
    );
    assert!(world.state.requests.is_empty() && world.turn() == TurnState::Finished);

    // Asked shortly before.
    let mut world = begun();
    let request = world.ask();
    world.report(finished());
    assert_eq!(allow(&mut world, request).len(), 1);

    // It ends with the work, with the session, and with the daemon.
    for end in 0..3 {
        let mut world = begun();
        world.report(finished());
        let request = world.ask();
        match end {
            0 => drop(world.report(ProviderEvent::Background(Vec::new()))),
            1 => drop(world.report(ProviderEvent::Exited { error: None })),
            _ => drop(world.input(Input::Recover).unwrap()),
        }
        assert!(world.state.requests.is_empty());
        let answer = Command::Answer { thread: world.thread, request, answer: Answer::Allow };
        world.refused(answer);
    }

    // Whoever stopped the thread is not asked.
    let mut world = begun();
    world.run(Command::Stop { thread: world.thread });
    world.report(ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None });
    world.ask();
    assert!(world.state.requests.is_empty());
}

#[test]
fn an_agent_hears_of_work_that_ended_with_its_session() {
    let mut world = World::new();
    world.send("work");
    let server = Background {
        id: "b".into(),
        call: None,
        title: "npm run dev".into(),
        class: ToolClass::Command,
        since: 0,
        file: None,
    };
    world.report(ProviderEvent::Background(vec![server]));
    world.report(finished());
    world.input(Input::Recover).unwrap();
    assert!(world.record().background.is_empty());
    assert_eq!(world.record().dropped.iter().map(|it| &it.title).collect::<Vec<_>>(), ["npm run dev"]);
    world.send("go on");
    assert_eq!(world.record().dropped.len(), 1);
    world.report(ProviderEvent::Working);
    assert!(world.record().dropped.is_empty());
}

/// A thread with a finished turn for each of these messages, and its conversation.
fn talked(messages: &[&str]) -> (World, Conversation) {
    let mut world = World::new();
    let mut conversation = Conversation::default();
    let mut seq = 0;
    for text in messages {
        let at = (*text).to_owned();
        let sent = world.send(text);
        let opened = world.report(ProviderEvent::Session { native: "s".into() });
        let reached = world.report(ProviderEvent::Reached { at });
        let used = Usage { input: 7, ..Usage::default() };
        let ended = world.report(ProviderEvent::TurnEnded { how: Ended::Finished, usage: Some(used) });
        for event in [sent, opened, reached, ended].into_iter().flat_map(|it| it.events) {
            seq += 1;
            crate::fold(&mut conversation, &[(seq, event)], world.thread);
        }
    }
    (world, conversation)
}

fn within(command: Command, conversation: &Conversation) -> Input {
    Input::InConversation { command, conversation: conversation.clone(), workdir: None }
}

#[test]
fn going_back_is_undone_or_cuts_with_the_next_message() {
    let (mut world, mut conversation) = talked(&["one", "two", "three"]);
    let thread = world.thread;
    let second = conversation.turns[1].id;
    let back = Command::GoBack { thread, turn: Some(second) };
    world.input(within(back.clone(), &conversation)).unwrap();
    assert_eq!(world.record().rewound.as_ref().map(|it| it.turn), Some(second));
    world.run(Command::GoBack { thread, turn: None });
    assert_eq!((&world.record().rewound, world.record().native.as_deref()), (&None, Some("s")));

    world.input(within(back, &conversation)).unwrap();
    let generation = world.record().generation;
    let sent = world.send("other");
    assert!(matches!(sent.effects[..], [Effect::Close { .. }, Effect::Deliver { .. }]));
    let record = world.record();
    assert_eq!(record.from, Some(Point { native: "s".into(), at: "one".into() }));
    assert!(record.native.is_none() && record.rewound.is_none() && record.ahead);
    assert!(record.generation > generation, "nothing of the old session counts any more");
    let seq = conversation.seq;
    let events: Vec<_> = (seq + 1..).zip(sent.events).collect();
    crate::fold(&mut conversation, &events, thread);
    let said = conversation.items.iter().filter_map(|it| match &it.kind {
        ItemKind::User { text, .. } => Some(text.as_str()),
        _ => None,
    });
    assert_eq!(said.collect::<Vec<_>>(), ["one", "other"]);
    assert_eq!(conversation.turns.len(), 2);

    world.report(ProviderEvent::Session { native: "t".into() });
    world.report(ProviderEvent::Working);
    assert_eq!((world.record().from.as_ref(), world.record().native.as_deref()), (None, Some("t")));
    assert!(!world.record().ahead, "it was told");
    // Not while the agent works.
    let back = Command::GoBack { thread, turn: Some(conversation.turns[0].id) };
    let failure = world.input(within(back, &conversation)).unwrap_err();
    assert_eq!(failure.reason, Some(Reason::Running));
}

#[test]
fn nobody_goes_back_to_where_the_agent_cannot_go_on() {
    let (mut world, mut conversation) = talked(&["one", "two"]);
    let thread = world.thread;
    let back = |turn| Command::GoBack { thread, turn: Some(turn) };
    let (first, second) = (conversation.turns[0].id, conversation.turns[1].id);
    conversation.turns[0].at = None;
    let failure = world.input(within(back(second), &conversation)).unwrap_err();
    assert_eq!(failure.reason, Some(Reason::NoWayBack));
    assert!(!crate::can_go_on(&conversation.turns, second) && crate::can_go_on(&conversation.turns, first));
    // Before the first message there is nothing to go on from, and one that failed left nothing.
    world.input(within(back(first), &conversation)).unwrap();
    assert_eq!(world.record().rewound.as_ref().unwrap().to, None);
    conversation.turns[0].state = TurnState::Failed;
    world.input(within(back(second), &conversation)).unwrap();
    assert!(world.input(within(back(TurnId::new()), &conversation)).is_err());
}

#[test]
fn a_side_chat_begins_while_the_agent_works() {
    let (mut world, conversation) = talked(&["one", "two"]);
    let thread = world.thread;
    world.run(Command::Send {
        thread,
        text: "three".into(),
        attachments: Vec::new(),
        delivery: Delivery::Queue,
    });
    let running = world.state.active_turn(thread).unwrap().clone();
    let mut conversation = conversation;
    conversation.turns.push(running.clone());
    let fork = |before| Command::Fork { id: ThreadId::new(), thread, before, branch: None, side: true };
    let failure = world.input(within(fork(None), &conversation)).unwrap_err();
    assert_eq!(failure.reason, Some(Reason::Running));
    let made = world.input(within(fork(Some(running.id)), &conversation)).unwrap();
    let Event::Thread(aside) = &made.events[0] else { panic!() };
    assert_eq!((aside.side, aside.title.as_str(), aside.ahead), (Some(thread), "", true));
    assert_eq!(aside.from.as_ref().unwrap().at, "two");
}

#[test]
fn a_fork_says_the_same_and_costs_nothing() {
    let (mut world, conversation) = talked(&["one", "two"]);
    let thread = world.thread;
    let fork = |before| Command::Fork { id: ThreadId::new(), thread, before, branch: None, side: false };
    let whole = world.input(within(fork(None), &conversation)).unwrap();
    let [Event::Thread(copy), rest @ ..] = &whole.events[..] else { panic!() };
    assert_eq!((copy.title.as_str(), copy.ahead), ("one (2)", false));
    assert_eq!(copy.from, Some(Point { native: "s".into(), at: "two".into() }));
    let turns: Vec<_> =
        rest.iter().filter_map(|it| if let Event::Turn(it) = it { Some(it) } else { None }).collect();
    assert_eq!(turns.len(), 2);
    assert!(turns.iter().all(|it| it.thread == copy.id && it.usage.as_ref().unwrap().input == 0));
    assert!(conversation.turns.iter().all(|old| turns.iter().all(|new| new.id != old.id)));

    let before = world.input(within(fork(Some(conversation.turns[1].id)), &conversation)).unwrap();
    let Event::Thread(copy) = &before.events[0] else { panic!() };
    assert!(copy.ahead && copy.from.as_ref().is_some_and(|it| it.at == "one"));
    let first = world.input(within(fork(Some(conversation.turns[0].id)), &conversation)).unwrap();
    assert!(matches!(&first.events[..], [Event::Thread(it)] if it.title.is_empty() && it.from.is_none()));

    let (id, branch) = (ThreadId::new(), Some("apart".to_owned()));
    let turn = conversation.turns[1].id;
    let command = Command::Fork { id, thread, before: Some(turn), branch, side: false };
    let apart = Input::InConversation { command, conversation, workdir: Some("/tree".into()) };
    world.input(apart).unwrap();
    let copy = &world.state.threads[&id];
    assert_eq!((copy.workdir.as_str(), copy.origin), ("/tree", Some(Origin { thread, turn })));
    assert!(!copy.ahead && copy.moved);
}

#[test]
fn a_workflow_goes_on_in_the_thread_and_not_in_its_fork() {
    let (mut world, mut conversation) = talked(&["one"]);
    let thread = world.thread;
    let flow = Flow {
        call: "c".into(),
        name: "look".into(),
        about: String::new(),
        script: String::new(),
        phases: Vec::new(),
        agents: Vec::new(),
        state: ToolState::Running,
    };
    let (id, turn, kind) = (ItemId::new(), conversation.turns[0].id, ItemKind::Flow(flow));
    conversation.items.push(Item { id, thread, turn, started: Some(1), ended: None, kind });
    let fork = Command::Fork { id: ThreadId::new(), thread, before: None, branch: None, side: false };
    let forked = world.input(within(fork, &conversation)).unwrap();
    let copied = forked.events.iter().find_map(|it| match it {
        Event::Item(Item { ended, kind: ItemKind::Flow(flow), .. }) => Some((ended.is_some(), flow.state)),
        _ => None,
    });
    assert_eq!(copied, Some((true, ToolState::Cancelled)), "nobody would tell of its end");
}

#[test]
fn a_fork_is_brought_back_once_and_only_to_a_thread_at_rest() {
    let (mut world, conversation) = talked(&["one"]);
    let (thread, id) = (world.thread, ThreadId::new());
    let fork = Command::Fork { id, thread, before: None, branch: None, side: false };
    world.input(within(fork, &conversation)).unwrap();
    assert_eq!(world.state.threads[&id].forked, Some(thread));
    let back =
        |world: &mut World, story: &str| world.input(Input::MergeBack { thread: id, story: story.into() });
    let refused = |made: Result<Decision, Failure>| made.unwrap_err().reason;
    assert_eq!(refused(back(&mut world, " ")), Some(Reason::NothingNew));
    world.send("more");
    assert_eq!(refused(back(&mut world, "User: two")), Some(Reason::OriginWorks));
    world.report(finished());
    back(&mut world, "User: two").unwrap();
    // Brought back again, only the latest counts.
    back(&mut world, "User: three").unwrap();
    let stories =
        |world: &World| -> Vec<String> { world.record().merged.iter().map(|it| it.story.clone()).collect() };
    assert_eq!(stories(&world), ["User: three"]);
    world.send("go on");
    assert_eq!(stories(&world).len(), 1);
    world.report(ProviderEvent::Working);
    assert!(stories(&world).is_empty(), "the agent read it with the message");
    world.report(finished());
    world.run(Command::SetState { thread, state: ThreadState::Archived });
    assert_eq!(refused(back(&mut world, "User: four")), Some(Reason::NoFork));
}

#[test]
fn a_watched_thread_notes_what_its_agent_was_told() {
    let mut world = World::new();
    let thread = world.thread;
    let told = |keys: &[&str], since| Command::Told {
        thread,
        told: keys.iter().map(|it| it.to_string()).collect(),
        since,
    };
    assert_eq!(world.refused(told(&["check:Tests:a1"], 5)), FailureKind::Invalid, "only while it is watched");
    world.run(Command::Watch { thread, on: true });
    let began = world.record().watching.clone().expect("it is watched").since;
    assert_eq!(began, world.now, "what was said before is not told");
    world.run(told(&["check:Tests:a1"], began + 50));
    // Starting again changes nothing, and an older look does not go back.
    world.run(Command::Watch { thread, on: true });
    world.run(told(&["conflicts:a1"], began));
    let watching = world.record().watching.clone().unwrap();
    assert_eq!(watching.since, began + 50);
    assert_eq!(
        watching.told.iter().map(String::as_str).collect::<Vec<_>>(),
        ["check:Tests:a1", "conflicts:a1"]
    );
    world.run(Command::Watch { thread, on: false });
    assert_eq!(world.record().watching, None);
}

#[test]
fn a_thread_is_handed_over_only_at_rest_and_then_only_read() {
    let mut world = World::new();
    let (thread, id) = (world.thread, HandoverId::new());
    world.send("go");
    world.report(ProviderEvent::Working);
    let out = |world: &mut World, id| world.input(Input::HandOut { thread, id });
    assert_eq!(out(&mut world, id).unwrap_err().reason, Some(Reason::Running));
    world.report(finished());
    out(&mut world, id).unwrap();
    // Asked twice, as after an answer that got lost.
    assert!(out(&mut world, id).unwrap().events.is_empty());
    assert_eq!(out(&mut world, HandoverId::new()).unwrap_err().reason, Some(Reason::OtherHandover));
    assert_eq!(
        world.refused(Command::Send {
            thread,
            text: "more".into(),
            attachments: Vec::new(),
            delivery: Delivery::Queue,
        }),
        FailureKind::Conflict
    );
    // Given back, it goes on here.
    world.input(Input::HandBack { thread, id }).unwrap();
    assert_eq!(world.record().gone, None);
    world.send("more");
    world.report(finished());
    // Given up for good, it stays here only to be read.
    let id = HandoverId::new();
    out(&mut world, id).unwrap();
    world.input(Input::HandedOver { thread, id, to: "server".into() }).unwrap();
    assert_eq!(world.record().gone, Some(Gone { id, to: Some("server".into()) }));
    assert_eq!(world.input(Input::HandBack { thread, id }).unwrap_err().reason, Some(Reason::HandedOver));
    let other = Input::HandedOver { thread, id: HandoverId::new(), to: "server".into() };
    assert_eq!(world.input(other).unwrap_err().reason, Some(Reason::OtherHandover));
}

#[test]
fn a_thread_that_came_waits_until_it_was_given_up_and_tells_the_agent_once() {
    let mut world = World::new();
    let id = HandoverId::new();
    let mut came = world.record().clone();
    came.id = ThreadId::new();
    came.came =
        Some(Came { id, from: "laptop".into(), open: false, story: Some("We fixed the build.".into()) });
    let thread = came.id;
    world.input(Input::TakenOver { thread: Box::new(came.clone()) }).unwrap();
    // Asked again, nothing changes. Another thread of that id is refused.
    assert!(world.input(Input::TakenOver { thread: Box::new(came.clone()) }).unwrap().events.is_empty());
    let mut other = came.clone();
    other.came = None;
    assert!(world.input(Input::TakenOver { thread: Box::new(other) }).is_err());
    world.thread = thread;
    let send =
        Command::Send { thread, text: "go on".into(), attachments: Vec::new(), delivery: Delivery::Queue };
    assert_eq!(world.refused(send), FailureKind::Conflict);
    let wrong = Input::Arrived { thread, id: HandoverId::new() };
    assert_eq!(world.input(wrong).unwrap_err().reason, Some(Reason::OtherHandover));
    world.input(Input::Arrived { thread, id }).unwrap();
    assert!(world.record().came.as_ref().unwrap().open);
    world.send("go on");
    assert!(world.record().came.as_ref().unwrap().story.is_some());
    world.report(ProviderEvent::Working);
    // The agent read it with the message.
    assert_eq!(world.record().came.as_ref().unwrap().story, None);
}

#[test]
fn a_thread_is_deleted_with_all_it_has_but_not_while_it_works() {
    let mut world = World::new();
    let thread = world.thread;
    world.send("first");
    world.ask();
    assert_eq!(world.refused(Command::DeleteThread { thread }), FailureKind::Conflict);
    world.report(finished());
    let decision = world.run(Command::DeleteThread { thread });
    let folder = "/work".to_owned();
    assert_eq!(decision.effects, [Effect::Close { thread }, Effect::Forget { thread, folder }]);
    assert_eq!(world.state, State { terms: world.state.terms, ..State::default() });
}

#[test]
fn work_can_go_to_a_machine_and_come_back() {
    let mut world = World::new();
    let thread = world.thread;
    let on = |vm: Option<&str>| Some(WorkOn { machine: "atlas".into(), vm: vm.map(str::to_owned) });
    world.run(Command::WorkOn { thread, on: on(None) });
    assert_eq!(world.state.threads[&thread].work_on, on(None));
    world.run(Command::WorkOn { thread, on: on(Some("builder")) });
    assert_eq!(world.state.threads[&thread].work_on, on(Some("builder")));
    world.run(Command::WorkOn { thread, on: None });
    // No agent was told of it so far.
    let record = &world.state.threads[&thread];
    assert!(record.work_on.is_none() && !record.was_away);
}

#[test]
fn a_thread_knows_the_branch_it_last_worked_on() {
    let mut world = World::new();
    let (thread, updated) = (world.thread, world.record().updated);
    world.now += 5;
    let ran = |branch: &str| Input::RanOn { thread, branch: Some(branch.into()) };
    world.input(ran("main")).unwrap();
    assert_eq!((world.record().ran_on.as_deref(), world.record().updated), (Some("main"), updated));
    assert!(world.input(ran("main")).unwrap().events.is_empty());
}

#[test]
fn a_conversation_is_brought_in_once() {
    let mut world = World::new();
    let id = ThreadId::new();
    let past = Thread { id, native: Some("past".into()), brought: Some(5), ..world.record().clone() };
    let turn = Turn {
        id: TurnId::new(),
        thread: id,
        state: TurnState::Finished,
        started: 1,
        ended: Some(2),
        usage: None,
        error: None,
        on_its_own: false,
        shared: false,
        compacts: false,
        fresh: false,
        using: None,
        at: None,
    };
    let kind = ItemKind::Text { text: "Done.".into() };
    let item = Item { id: ItemId::new(), thread: id, turn: turn.id, started: None, ended: None, kind };
    let bring = |thread: Thread| Input::Brought {
        thread: Box::new(thread),
        turns: vec![turn.clone()],
        items: vec![item.clone()],
    };
    let decision = world.input(bring(past.clone())).unwrap();
    assert_eq!((decision.events.len(), decision.effects.len()), (3, 0));
    // Another thread for the same conversation is not made, and neither is one without any.
    let again = Thread { id: ThreadId::new(), ..past.clone() };
    assert!(world.input(bring(again)).unwrap().events.is_empty());
    let none = Thread { id: ThreadId::new(), native: None, ..past };
    assert!(world.input(bring(none)).unwrap().events.is_empty());
}

#[test]
fn leave_for_good_is_only_given_where_it_is_offered() {
    let ask = |world: &mut World, always: Option<&str>| {
        let request = RequestId::new();
        let kind = RequestKind::Permission {
            tool: "crucible".into(),
            class: ToolClass::Other,
            title: "Start a thread?".into(),
            input: Default::default(),
            lasting: true,
            always: always.map(Into::into),
        };
        world.report(ProviderEvent::RequestOpened { id: request, native: "n".into(), kind });
        Command::Answer { thread: world.thread, request, answer: Answer::AllowAlways }
    };
    let mut world = World::new();
    world.send("Go");
    let asked = ask(&mut world, Some("start_thread"));
    // It would count nowhere without a project.
    assert_eq!(world.refused(asked), FailureKind::Invalid);
    let project = ProjectId::new();
    world.run(Command::AddProject { id: project, name: "p".into(), root: "/p".into() });
    world.state.threads.get_mut(&world.thread).unwrap().project = Some(project);
    let asked = ask(&mut world, None);
    assert_eq!(world.refused(asked), FailureKind::Invalid);
    let asked = ask(&mut world, Some("start_thread"));
    let effects = world.run(asked).effects;
    assert!(
        matches!(&effects[..], [Effect::Remember { tool, .. }, Effect::Answer { answer: Answer::Allow, .. }]
        if tool == "start_thread")
    );
}

#[test]
fn a_goal_is_kept_and_a_message_about_it_stops_who_cannot_hear_it_meanwhile() {
    let mut world = World::new();
    let goal = Goal {
        objective: "all tests pass".into(),
        state: GoalState::Active,
        tokens: None,
        budget: None,
        seconds: None,
        checks: Some(1),
    };
    world.send("/goal all tests pass");
    world.report(ProviderEvent::Goal(Some(goal.clone())));
    assert_eq!(world.record().goal, Some(goal.clone()));
    assert_eq!(world.report(ProviderEvent::Goal(Some(goal))), Decision::default());
    world.report(ProviderEvent::Working);

    // Who takes it as any other message gets it later.
    let queued = world.send("/goal clear");
    assert!(queued.effects.is_empty());
    let turn = world.record().queue[0].turn;
    world.run(Command::Unqueue { thread: world.thread, turn });

    world.goals = Goals::Resting;
    world.send("and the docs");
    let stopped = world.send("/goal clear");
    assert!(matches!(stopped.effects[..], [Effect::Interrupt { .. }]));
    let ended = world.report(ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None });
    assert!(matches!(&ended.effects[..], [Effect::Deliver { text, .. }] if text == "/goal clear"));
    // Also before what the agent has not read yet, which comes after that.
    world.steer = true;
    let turn = world.record().queue[0].turn;
    world.run(Command::Unqueue { thread: world.thread, turn });
    world.report(ProviderEvent::Working);
    let steer = Command::Send {
        thread: world.thread,
        text: "and the tests".into(),
        attachments: Vec::new(),
        delivery: Delivery::Steer,
    };
    let steered = world.run(steer);
    assert!(matches!(steered.effects[..], [Effect::Steer { .. }]), "{steered:?}");
    world.send("/goal clear");
    let ended = world.report(ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None });
    assert!(
        matches!(&ended.effects[..], [Effect::Deliver { text, .. }] if text == "/goal clear"),
        "{ended:?}"
    );
    assert_eq!(world.record().queue[0].text, "and the tests");
    world.steer = false;
    let pause = Command::Send {
        thread: world.thread,
        text: "/goal pause".into(),
        attachments: Vec::new(),
        delivery: Delivery::Queue,
    };
    assert_eq!(world.input(Input::Command(pause)).unwrap_err().reason, Some(Reason::GoalStays));
    // Another message that waits does not go on after a stop.
    world.run(Command::Stop { thread: world.thread });
    assert!(world.report(ProviderEvent::TurnEnded { how: Ended::Stopped, usage: None }).effects.is_empty());
}

#[test]
fn a_short_conversation_has_only_the_end_of_long_outputs() {
    let long = "line\n".repeat(1000);
    let end = format!("{}\n{}", "b".repeat(500), "ü\n".repeat(100));
    let lines = format!("{}\n{end}", "ä".repeat(2000));
    let cases = [
        (ToolClass::Command, ToolState::Failed, lines.as_str(), Some(end.as_str())),
        (ToolClass::Read, ToolState::Done, &format!("a{}", "€".repeat(1000)), Some(&"€".repeat(341))),
        (ToolClass::Read, ToolState::Done, &"a".repeat(2048), None),
        // A line that ends the text says nothing.
        (
            ToolClass::Read,
            ToolState::Done,
            &format!("{}\n", "a".repeat(3000)),
            Some(&format!("{}\n", "a".repeat(1023))),
        ),
        (ToolClass::Read, ToolState::Running, &long, None),
        (ToolClass::Todo, ToolState::Done, &long, None),
        (ToolClass::Task, ToolState::Done, &long, None),
    ];
    for (class, state, output, short) in cases {
        let ItemKind::Tool(tool) = tool(state) else { panic!() };
        let kind = ItemKind::Tool(Tool { class, output: output.into(), ..tool });
        let (id, thread) = (ItemId::new(), ThreadId::new());
        let item = Item { id, thread, turn: TurnId::new(), started: None, ended: None, kind };
        let mut conversation = Conversation { items: vec![item.clone()], ..Conversation::default() };
        crate::shorten(&mut conversation);
        let ItemKind::Tool(tool) = &conversation.items[0].kind else { panic!() };
        assert_eq!(tool.output, short.unwrap_or(output));
        assert_eq!(conversation.left_out.get(&id).copied(), short.map(|_| output.len() as u64));
        // An event brings all of it.
        crate::fold(&mut conversation, &[(1, Event::Item(item.clone()))], thread);
        assert_eq!((&conversation.items[0], conversation.left_out.len()), (&item, 0));
    }
}
