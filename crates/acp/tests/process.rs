//! The adapter with a real process behind it.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use crucible_acp::OpenCode;
use crucible_agent::{Ended, Provider, ProviderEvent, Session, SessionSpec};
use crucible_proto::{Answer, ItemKind, Mode};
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
        mode: Mode::Supervised,
        off: Vec::new(),
        crucible: None,
        servers: Vec::new(),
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
}

fn fake() -> OpenCode {
    OpenCode::detect(Some(env!("CARGO_BIN_EXE_fake-opencode").into()))
}

#[tokio::test]
async fn several_turns_share_one_process() {
    let opencode = fake();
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
    let mut run = open(&fake(), &spec());
    run.session.send("crash".into()).unwrap();
    assert_eq!(run.exit().await.unwrap(), "out of memory");
    let mut run = open(&fake(), &SessionSpec { native: Some("gone".into()), ..spec() });
    run.session.send("hello".into()).unwrap();
    assert_eq!(run.exit().await.unwrap(), "no such thread");
}

#[tokio::test]
async fn the_installation_is_looked_at_once() {
    let opencode = fake();
    let seen = async {
        while opencode.account().version.is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, seen).await.unwrap();
    let account = opencode.account();
    assert_eq!(account.version.unwrap(), "9.8.7");
    assert_eq!(account.problem, None);
    assert_eq!(account.models.iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["some/model"]);
    assert!(OpenCode::detect(None).open(&spec(), channel(1).0).is_err());
}

/// Opens a thread in the installed program without sending anything: `cargo test -p crucible-acp -- --ignored opens`.
#[tokio::test]
#[ignore = "needs an installed and signed in OpenCode"]
async fn the_installed_opencode_opens_a_thread() {
    let folder = tempfile::tempdir().unwrap();
    let opencode = OpenCode::detect(crucible_acp::find());
    for mode in opencode.account().capabilities.modes {
        let mut run = open(&opencode, &SessionSpec { workdir: folder.path().into(), mode, ..spec() });
        run.until(|event| matches!(event, ProviderEvent::Session { .. })).await;
        run.session.kill();
        assert_eq!(run.exit().await, None);
    }
}

/// Uses the installed program and a little of the plan: `cargo test -p crucible-acp -- --ignored`.
#[tokio::test]
#[ignore = "costs usage, start it by hand"]
async fn the_installed_opencode_answers() {
    let folder = tempfile::tempdir().unwrap();
    let opencode = OpenCode::detect(crucible_acp::find());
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
