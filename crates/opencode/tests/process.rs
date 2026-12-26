//! The adapter with a real process behind it.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use crucible_agent::question::{Purpose, Question};
use crucible_agent::{Ended, Provider, ProviderEvent, Session, SessionSpec, Setup};
use crucible_opencode::OpenCode;
use crucible_proto::{Account, Answer, ItemKind, Mode, Model};
use tokio::sync::mpsc::{Receiver, channel};

const PATIENCE: Duration = Duration::from_secs(20);

struct Run {
    session: Box<dyn Session>,
    events: Receiver<ProviderEvent>,
}

fn spec() -> SessionSpec {
    SessionSpec {
        thread: "t".into(),
        workdir: std::env::temp_dir(),
        from: None,
        native: None,
        model: None,
        effort: None,
        extras: Default::default(),
        mode: Mode::Supervised,
        off: Vec::new(),
        crucible: None,
        servers: Vec::new(),
        asks_to_compact: false,
        goal: None,
        unsigned: false,
        note: String::new(),
    }
}

fn open(opencode: &OpenCode, spec: &SessionSpec) -> Run {
    let (sender, events) = channel(64);
    Run { session: opencode.open(spec, sender).unwrap(), events }
}

impl Run {
    /// The events up to and including the one `last` recognises, and the text written meanwhile.
    async fn until(&mut self, last: impl Fn(&ProviderEvent) -> bool) -> (String, ProviderEvent) {
        let mut text = String::new();
        let search = async {
            loop {
                let event = self.events.recv().await.expect("the session ended without saying so");
                if let ProviderEvent::Append { text: more, .. }
                | ProviderEvent::Item { kind: ItemKind::Text { text: more }, .. } = &event
                {
                    text.push_str(more);
                }
                if last(&event) {
                    return event;
                }
            }
        };
        let event = tokio::time::timeout(PATIENCE, search).await.expect("it took too long");
        (text, event)
    }

    async fn turn(&mut self) -> (String, Ended) {
        match self.until(|event| matches!(event, ProviderEvent::TurnEnded { .. })).await {
            (text, ProviderEvent::TurnEnded { how, .. }) => (text, how),
            other => panic!("{other:?}"),
        }
    }

    async fn exit(&mut self) -> Option<String> {
        match self.until(|event| matches!(event, ProviderEvent::Exited { .. })).await.1 {
            ProviderEvent::Exited { error } => error,
            other => panic!("{other:?}"),
        }
    }

    /// The same, if a new session can take its place.
    async fn lost(&mut self) -> Option<String> {
        match self.until(|event| matches!(event, ProviderEvent::Lost { .. })).await.1 {
            ProviderEvent::Lost { error } => error,
            other => panic!("{other:?}"),
        }
    }
}

fn second() -> OpenCode {
    OpenCode::detect(Some(env!("CARGO_BIN_EXE_fake-opencode").into()))
}

fn first() -> OpenCode {
    OpenCode::detect(Some(env!("CARGO_BIN_EXE_fake-opencode-1").into()))
}

async fn seen(opencode: &OpenCode) -> Account {
    let seen = async {
        while opencode.account().models.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, seen).await.unwrap();
    opencode.account()
}

#[tokio::test]
async fn several_turns_share_one_server() {
    let opencode = second();
    let mut run = open(&opencode, &spec());
    run.session.send("hello".into()).unwrap();
    let (_, session) = run.until(|event| matches!(event, ProviderEvent::Session { .. })).await;
    assert_eq!(session, ProviderEvent::Session { native: "ses_1".into() });
    assert_eq!(run.turn().await, ("hello".into(), Ended::Finished));
    let opened = |event: &ProviderEvent| matches!(event, ProviderEvent::RequestOpened { .. });
    run.session.send("ask".into()).unwrap();
    let request = run.until(opened).await.1;
    let ProviderEvent::RequestOpened { native, .. } = request else { panic!("{request:?}") };
    run.session.answer(&native, &Answer::Deny { reason: "not now".into() }).unwrap();
    assert_eq!(run.turn().await, ("not now".into(), Ended::Finished));
    run.session.send("question".into()).unwrap();
    let request = run.until(opened).await.1;
    let ProviderEvent::RequestOpened { native, .. } = request else { panic!("{request:?}") };
    run.session.answer(&native, &Answer::Choices { choices: vec![vec!["This one".into()]] }).unwrap();
    assert_eq!(run.turn().await, ("v".into(), Ended::Finished));
    run.session.send("hang".into()).unwrap();
    run.session.interrupt().unwrap();
    assert_eq!(run.turn().await.1, Ended::Stopped);
    run.session.kill();
    assert_eq!(run.exit().await, None);
}

#[tokio::test]
async fn the_variables_of_an_account_are_not_for_commands() {
    let opencode = second();
    let variables = vec![("FAKE_KEY".to_owned(), "secret".to_owned())];
    opencode.set_up(Setup { variables, ..Setup::default() });
    let mut run = open(&opencode, &spec());
    run.session.send("FAKE_KEY".into()).unwrap();
    assert_eq!(run.turn().await, ("secret null \"t\" null".into(), Ended::Finished));
    run.session.kill();
}

#[tokio::test]
async fn a_server_that_cannot_go_on_says_why() {
    let mut run = open(&second(), &spec());
    run.session.send("crash".into()).unwrap();
    assert_eq!(run.exit().await.unwrap(), "out of memory");
    let mut run = open(&second(), &SessionSpec { native: Some("gone".into()), ..spec() });
    run.session.send("hello".into()).unwrap();
    assert_eq!(run.lost().await.unwrap(), "no such session");
}

#[tokio::test]
async fn the_second_version_says_more_about_itself() {
    let account = seen(&second()).await;
    assert_eq!(account.version.unwrap(), "2.9.8");
    assert_eq!(account.problem, None);
    assert!(account.capabilities.steer && account.capabilities.fork);
    let model = Model { efforts: vec!["high".into()], ..Model::new("some/model", "Some Model") };
    assert_eq!(account.models, [model]);
}

#[tokio::test]
async fn several_turns_share_one_process() {
    let opencode = first();
    let mut run = open(&opencode, &spec());
    run.session.send("hello".into()).unwrap();
    let (_, session) = run.until(|event| matches!(event, ProviderEvent::Session { .. })).await;
    assert_eq!(session, ProviderEvent::Session { native: "s".into() });
    assert_eq!(run.turn().await, ("hello".into(), Ended::Finished));
    run.session.send("ask".into()).unwrap();
    let (_, request) = run.until(|event| matches!(event, ProviderEvent::RequestOpened { .. })).await;
    let ProviderEvent::RequestOpened { native, .. } = request else { panic!("{request:?}") };
    run.session.answer(&native, &Answer::Deny { reason: String::new() }).unwrap();
    assert_eq!(run.turn().await, ("no".into(), Ended::Finished));
    run.session.send("hang".into()).unwrap();
    run.session.interrupt().unwrap();
    assert_eq!(run.turn().await.1, Ended::Stopped);
    run.session.kill();
    assert_eq!(run.exit().await, None);
}

#[tokio::test]
async fn a_session_that_cannot_go_on_says_why() {
    let mut run = open(&first(), &spec());
    run.session.send("crash".into()).unwrap();
    assert_eq!(run.exit().await.unwrap(), "out of memory");
    let mut run = open(&first(), &SessionSpec { native: Some("gone".into()), ..spec() });
    run.session.send("hello".into()).unwrap();
    assert_eq!(run.lost().await.unwrap(), "no such thread");
}

#[tokio::test]
async fn the_first_version_does_less() {
    let account = seen(&first()).await;
    assert!(!account.capabilities.steer && !account.capabilities.fork);
    assert_eq!(account.version.unwrap(), "1.8.7");
    assert_eq!(account.problem, None);
    assert_eq!(account.models.iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["some/model"]);
    assert!(OpenCode::detect(None).open(&spec(), channel(1).0).is_err());
}

/// Opens a thread in the installed program without sending anything: `cargo test -p crucible-opencode -- --ignored opens`.
#[tokio::test]
#[ignore = "needs an installed and signed in OpenCode"]
async fn the_installed_opencode_opens_a_thread() {
    let folder = tempfile::tempdir().unwrap();
    let opencode = OpenCode::detect(crucible_opencode::find());
    for mode in opencode.account().capabilities.modes {
        let mut run = open(&opencode, &SessionSpec { workdir: folder.path().into(), mode, ..spec() });
        let session = run.until(|event| matches!(event, ProviderEvent::Session { .. })).await.1;
        let ProviderEvent::Session { native } = session else { panic!("{session:?}") };
        run.session.kill();
        assert_eq!(run.exit().await, None);
        // It goes on where it was, also with another choice of rights.
        let again = SessionSpec { workdir: folder.path().into(), native: Some(native.clone()), ..spec() };
        let mut run = open(&opencode, &again);
        let session = run.until(|event| matches!(event, ProviderEvent::Session { .. })).await.1;
        assert_eq!(session, ProviderEvent::Session { native });
        run.session.kill();
        assert_eq!(run.exit().await, None);
    }
}

#[tokio::test]
async fn a_question_leaves_no_session() {
    let folder = tempfile::tempdir().unwrap();
    let question = |prompt: &str| Question {
        purpose: Purpose::Title,
        prompt: prompt.into(),
        shape: serde_json::json!({ "type": "object" }),
        folder: folder.path().into(),
        model: "some/model".into(),
        effort: None,
    };
    let opencode = second();
    assert!(seen(&opencode).await.capabilities.writes);
    let ask = async |prompt: &str| opencode.question(question(prompt)).unwrap().await;
    let answer = ask("Here it is: {\"title\": \"A title\"}").await.unwrap();
    assert_eq!(answer["title"], "A title");
    // A tool it wants is refused, and what it says then is no answer.
    assert_eq!(ask("ask").await.unwrap_err().to_string(), "the answer is not JSON");
    let opencode = first();
    assert!(!seen(&opencode).await.capabilities.writes);
    assert!(opencode.question(question("it")).is_none(), "version 1 would keep it");
}

/// Uses the installed program and a little of the plan: `cargo test -p crucible-opencode -- --ignored`.
#[tokio::test]
#[ignore = "costs usage, start it by hand"]
async fn the_installed_opencode_answers() {
    let folder = tempfile::tempdir().unwrap();
    let opencode = OpenCode::detect(crucible_opencode::find());
    let spec = SessionSpec { workdir: folder.path().into(), ..spec() };
    let mut run = open(&opencode, &spec);
    run.session.send("Create a file named a.txt with the word yes in it, then say done.".into()).unwrap();
    let last = |event: &ProviderEvent| {
        matches!(event, ProviderEvent::RequestOpened { .. } | ProviderEvent::TurnEnded { .. })
    };
    loop {
        match run.until(last).await.1 {
            ProviderEvent::RequestOpened { native, .. } => {
                run.session.answer(&native, &Answer::Allow).unwrap()
            }
            ProviderEvent::TurnEnded { how, usage } => {
                assert_eq!(how, Ended::Finished);
                assert!(usage.unwrap().output > 0);
                break;
            }
            _ => {}
        }
    }
    assert!(std::fs::read_to_string(folder.path().join("a.txt")).unwrap().contains("yes"));
    run.session.kill();
    while let Some(event) = run.events.recv().await {
        assert!(!matches!(event, ProviderEvent::Item { kind: ItemKind::Unknown, .. }));
    }
}
