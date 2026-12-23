//! The adapter with a real process behind it.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use crucible_agent::{Ended, Provider, ProviderEvent, Session, SessionSpec};
use crucible_muse::Muse;
use crucible_proto::{Answer, ItemKind, Mode};
use tokio::sync::mpsc::{Receiver, channel};

const PATIENCE: Duration = Duration::from_secs(20);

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

fn fake() -> Muse {
    Muse::detect(Some(env!("CARGO_BIN_EXE_fake-muse").into()))
}

struct Run {
    session: Box<dyn Session>,
    events: Receiver<ProviderEvent>,
}

impl Run {
    fn open(muse: &Muse, spec: &SessionSpec) -> Self {
        let (sender, events) = channel(64);
        Self { session: muse.open(spec, sender).unwrap(), events }
    }

    /// The events up to and including the one `last` recognises, and the text written meanwhile.
    async fn until(&mut self, last: impl Fn(&ProviderEvent) -> bool) -> (String, ProviderEvent) {
        let mut text = String::new();
        let search = async {
            loop {
                let event = self.events.recv().await.expect("the session ended without saying so");
                if let ProviderEvent::Item { kind: ItemKind::Text { text: more }, .. } = &event {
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

#[tokio::test]
async fn several_turns_share_one_process() {
    let muse = fake();
    let mut run = Run::open(&muse, &SessionSpec { model: Some("muse-spark-1.3".into()), ..spec() });
    run.session.send("hello".into()).unwrap();
    assert_eq!(run.turn().await, ("hello".into(), Ended::Finished));
    run.session.send("ask".into()).unwrap();
    let request = run.until(|event| matches!(event, ProviderEvent::RequestOpened { .. })).await.1;
    let ProviderEvent::RequestOpened { native, .. } = request else { panic!("{request:?}") };
    run.session.answer(&native, &Answer::Deny { reason: String::new() }).unwrap();
    assert_eq!(run.turn().await, ("no".into(), Ended::Finished));
    run.session.send("hang".into()).unwrap();
    run.until(|event| matches!(event, ProviderEvent::Working)).await;
    run.session.interrupt().unwrap();
    assert_eq!(run.turn().await.1, Ended::Stopped);
    run.session.kill();
    assert_eq!(run.exit().await, None);
}

#[tokio::test]
async fn it_says_why_it_ended() {
    let muse = fake();
    let mut run = Run::open(&muse, &SessionSpec { native: Some("gone".into()), ..spec() });
    run.session.send("hello".into()).unwrap();
    assert!(run.lost().await.unwrap().contains("Session not found"));
    let mut run = Run::open(&muse, &spec());
    run.session.send("die".into()).unwrap();
    assert!(run.exit().await.unwrap().contains("out of memory"));
}

#[tokio::test]
async fn a_look_finds_the_models() {
    let muse = fake();
    let seen = async {
        while muse.account().models.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, seen).await.unwrap();
    let account = muse.account();
    assert_eq!((account.version.as_deref(), account.problem), (Some("1.4.3"), None));
    assert_eq!(account.models.iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["muse-spark-1.3"]);
}
