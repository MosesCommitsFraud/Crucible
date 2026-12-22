//! The adapter with a real process behind it.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use crucible_acp::{ANTIGRAVITY, Added, FX, KIRO, Kind, Speaker};
use crucible_agent::{Ended, Provider, ProviderEvent, Session, SessionSpec};
use crucible_proto::{ACP, Account, Answer, ItemKind, Mode};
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
        goal: None,
    }
}

fn fake(kind: &'static Kind) -> Speaker {
    Speaker::of(kind, Some(env!("CARGO_BIN_EXE_fake-acp").into()))
}

struct Run {
    session: Box<dyn Session>,
    events: Receiver<ProviderEvent>,
}

impl Run {
    fn open(speaker: &Speaker, spec: &SessionSpec) -> Self {
        let (sender, events) = channel(64);
        Self { session: speaker.open(spec, sender).unwrap(), events }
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
}

/// What it says about itself once it was looked at.
async fn seen(speaker: &dyn Provider) -> Account {
    let seen = async {
        while speaker.account().version.is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, seen).await.unwrap();
    speaker.account()
}

#[tokio::test]
async fn several_turns_share_one_process() {
    let mut run = Run::open(&fake(&FX), &spec());
    run.session.send("hello".into()).unwrap();
    assert_eq!(run.turn().await, ("hello".into(), Ended::Finished));
    run.session.send("ask".into()).unwrap();
    let request = run.until(|event| matches!(event, ProviderEvent::RequestOpened { .. })).await.1;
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
async fn a_stop_that_nothing_followed_is_sent_after_a_while() {
    let mut run = Run::open(&fake(&KIRO), &spec());
    run.session.send("hang".into()).unwrap();
    run.until(|event| matches!(event, ProviderEvent::Session { .. })).await;
    run.session.interrupt().unwrap();
    assert_eq!(run.turn().await.1, Ended::Stopped);
}

#[tokio::test]
async fn a_session_that_is_gone_says_so() {
    let mut run = Run::open(&fake(&FX), &SessionSpec { native: Some("gone".into()), ..spec() });
    run.session.send("hello".into()).unwrap();
    assert_eq!(run.exit().await.unwrap(), "no such session");
}

#[tokio::test]
async fn fx_says_what_it_can() {
    let fx = fake(&FX);
    let account = seen(&fx).await;
    assert_eq!((account.version.as_deref(), account.problem), (Some("1.2.3"), None));
    let models: Vec<_> = account.models.iter().map(|it| it.id.as_str()).collect();
    assert_eq!(models, ["gateway:two", "gateway:one"]);
    assert!(account.capabilities.steer && account.capabilities.resume && !account.capabilities.fork);
    assert!(account.capabilities.modes.contains(&Mode::Full));
}

#[tokio::test]
async fn a_kiro_without_a_login_says_so() {
    let kiro = fake(&KIRO);
    let account = seen(&kiro).await;
    assert_eq!(account.problem.as_deref(), Some("Kiro is not signed in"));
    assert!(account.only && account.signs_in);
    assert_eq!(kiro.sign_in().unwrap().arguments, ["login"]);
}

#[tokio::test]
async fn an_antigravity_that_is_too_old_says_so() {
    let antigravity = fake(&ANTIGRAVITY);
    let account = seen(&antigravity).await;
    assert_eq!(account.problem.as_deref(), Some("Antigravity 1.5.1 or newer is needed"));
    assert_eq!(account.models.len(), 1, "one can be chosen before a session told of the others");
}

#[tokio::test]
async fn an_antigravity_without_a_login_ends() {
    let mut run = Run::open(&fake(&ANTIGRAVITY), &spec());
    run.session.send("hello".into()).unwrap();
    assert_eq!(run.exit().await.as_deref(), Some("Antigravity is not signed in"));
}

fn added(how: &str) -> Speaker {
    let program = env!("CARGO_BIN_EXE_fake-acp").to_owned();
    let arguments = vec!["acp".into(), how.into()];
    let (name, version) = ("Boat".into(), Some("3.0".into()));
    Speaker::detect(Added { id: "boat".into(), name, program, arguments, version, ..Added::default() }.kind())
}

/// Until it was greeted.
async fn greeted(speaker: &Speaker) -> Account {
    let seen = async {
        while speaker.account().models.is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, seen).await.unwrap();
    speaker.account()
}

#[tokio::test]
async fn one_that_was_added_names_its_models() {
    let boat = added("models");
    let account = greeted(&boat).await;
    assert_eq!((account.id.as_str(), account.provider.as_str(), account.own), ("boat", ACP, true));
    assert_eq!((account.version.as_deref(), account.problem), (Some("3.0"), None));
    let models: Vec<_> = account.models.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(models, ["Sail", "Row"]);
    assert!(account.signs_in);
    assert_eq!(boat.sign_in().unwrap().arguments, ["acp", "models", "login"]);
}

#[tokio::test]
async fn one_that_wants_a_login_signs_in_when_it_is_used() {
    let boat = added("locked");
    let account = greeted(&boat).await;
    assert_eq!((account.models.len(), account.problem), (1, None));
    let mut run = Run::open(&boat, &spec());
    run.session.send("ahoy".into()).unwrap();
    assert_eq!(run.turn().await, ("ahoy".into(), Ended::Finished));
}
