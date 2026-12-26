//! The adapter with a real process behind it.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use crucible_agent::prompt::Image;
use crucible_agent::question::{Purpose, Question};
use crucible_agent::{Ended, Login, Provider, ProviderEvent, Session, SessionSpec};
use crucible_claude::Claude;
use crucible_proto::{Answer, Blob, Extra, ItemKind, Mode};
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

fn open(claude: &Claude, spec: &SessionSpec) -> Run {
    let (sender, events) = channel(64);
    Run { session: claude.open(spec, sender).unwrap(), events }
}

impl Run {
    /// The events up to and including the one `last` recognises, and the text written meanwhile.
    async fn until(&mut self, last: impl Fn(&ProviderEvent) -> bool) -> (String, ProviderEvent) {
        let mut text = String::new();
        let search = async {
            loop {
                let event = self.events.recv().await.expect("the session ended without saying so");
                if let ProviderEvent::Append { text: more, .. } = &event {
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

fn fake() -> Claude {
    Claude::detect(Some(env!("CARGO_BIN_EXE_fake-claude").into()))
}

fn question(prompt: &str, folder: &std::path::Path) -> Question {
    let title = serde_json::json!({ "type": "string" });
    Question {
        purpose: Purpose::Title,
        prompt: prompt.into(),
        shape: serde_json::json!({
            "type": "object", "properties": { "title": title }, "required": ["title"], "additionalProperties": false,
        }),
        folder: folder.into(),
        model: "haiku".into(),
        effort: None,
    }
}

#[tokio::test]
async fn a_question_needs_no_session() {
    let claude = fake();
    assert!(claude.account().capabilities.writes);
    let ask = async |question: Question| claude.question(question).unwrap().await;
    let question = |prompt: &str| question(prompt, &std::env::temp_dir());
    assert_eq!(ask(question("A title")).await.unwrap()["title"], "A title");
    assert_eq!(
        ask(question("old")).await.unwrap()["title"],
        "old",
        "a version that keeps every conversation"
    );
    let mut blind = question("blind");
    blind.prompt.images = vec![Image { path: "/i".into(), media: "image/png", data: Blob(vec![1]) }];
    assert_eq!(ask(blind).await.unwrap()["title"], "blind", "a model that takes no images");
    assert_eq!(ask(question("limit")).await.unwrap_err().to_string(), "You've hit your limit");
    let hangs = tokio::time::timeout(Duration::from_millis(500), ask(question("hang"))).await;
    assert!(hangs.is_err(), "whoever asks may give up");
}

/// Uses the installed program and a little of the plan: `cargo test -p crucible-claude -- --ignored`.
#[tokio::test]
#[ignore = "costs usage, start it by hand"]
async fn the_installed_claude_writes_a_title() {
    let folder = tempfile::tempdir().unwrap();
    let claude = Claude::detect(crucible_claude::find());
    let prompt = "Return a JSON object with key: title. Name a chat about a slow login page.";
    let answer = claude.question(question(prompt, folder.path())).unwrap().await.unwrap();
    assert!(!answer["title"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn several_turns_share_one_process() {
    let claude = fake();
    let mut run = open(&claude, &SessionSpec { native: Some("before".into()), ..spec() });
    run.session.send("hello".into()).unwrap();
    let (_, session) = run.until(|event| matches!(event, ProviderEvent::Session { .. })).await;
    assert_eq!(session, ProviderEvent::Session { native: "before".into() });
    assert_eq!(run.turn().await, ("hello".into(), Ended::Finished));
    run.session.send("ask".into()).unwrap();
    let (_, request) = run.until(|event| matches!(event, ProviderEvent::RequestOpened { .. })).await;
    let ProviderEvent::RequestOpened { native, .. } = request else { panic!("{request:?}") };
    run.session.answer(&native, &Answer::Deny { reason: String::new() }).unwrap();
    assert_eq!(run.turn().await, ("deny".into(), Ended::Finished));
    run.session.send("hang".into()).unwrap();
    run.session.interrupt().unwrap();
    assert_eq!(run.turn().await.1, Ended::Stopped);
    assert_eq!(claude.account().models[0].id, "best");
    run.session.kill();
    assert_eq!(run.exit().await, None);
}

#[tokio::test]
async fn a_message_does_not_wait_for_a_long_command() {
    let mut run = open(&fake(), &spec());
    run.session.send("long".into()).unwrap();
    run.until(|event| matches!(event, ProviderEvent::Item { kind: ItemKind::Tool(_), .. })).await;
    run.session.steer("hurry".into()).unwrap();
    assert_eq!(run.turn().await, ("read".into(), Ended::Finished));
}

#[test]
fn models_and_limits_are_known_before_the_first_session() {
    let folder = tempfile::tempdir().unwrap();
    let login = Login { id: "own".into(), name: "Own".into(), folder: folder.path().into() };
    let claude = fake().another(login).unwrap();
    // Its conversations stay longer than the 30 days they usually do.
    let settings = std::fs::read_to_string(folder.path().join("settings.json")).unwrap();
    assert!(settings.contains("\"cleanupPeriodDays\": 365"), "{settings}");
    claude.check();
    let account = claude.account();
    assert_eq!((account.models[0].id.as_str(), account.models[0].offers[0].extra), ("best", Extra::Speed));
    assert_eq!((account.limits[0].used, account.limits_at.is_some()), (Some(0.25), true));

    // Without a login it is not asked.
    let claude = fake();
    claude.check();
    assert!(claude.account().problem.is_some() && claude.account().limits.is_empty());
}

#[tokio::test]
async fn a_crash_is_explained_by_the_error_output() {
    let mut run = open(&fake(), &spec());
    run.session.send("crash".into()).unwrap();
    assert_eq!(run.exit().await.unwrap(), "out of memory");
}

#[cfg(unix)]
#[tokio::test]
async fn ending_a_session_ends_what_it_started() {
    let mut run = open(&fake(), &spec());
    run.session.send("child".into()).unwrap();
    let (pid, _) = run.until(|event| matches!(event, ProviderEvent::Append { .. })).await;
    let alive = || std::process::Command::new("kill").args(["-0", &pid]).output().unwrap().status.success();
    assert!(alive());
    // Letting go is enough: the daemon may have forgotten it.
    drop(run.session);
    let gone = async {
        while alive() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, gone).await.expect("the child still runs");
}

#[tokio::test]
async fn what_is_wrong_with_the_installation_is_said() {
    let claude = fake();
    let seen = async {
        while claude.account().version.is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, seen).await.unwrap();
    assert_eq!(claude.account().version.unwrap(), "9.8.7");
    assert!(claude.account().problem.unwrap().contains("signed in"));

    let missing = Claude::detect(None);
    assert!(missing.account().problem.is_some());
    assert!(missing.open(&spec(), channel(1).0).is_err());
    let nowhere = SessionSpec { workdir: std::env::temp_dir().join("crucible-not-there"), ..spec() };
    let error = claude.open(&nowhere, channel(1).0).err().unwrap();
    assert!(error.to_string().contains("does not exist"), "{error}");
}

/// Asks the installed program without sending anything: `cargo test -p crucible-claude -- --ignored tells --nocapture`.
#[test]
#[ignore = "needs an installed and signed in Claude Code"]
fn the_installed_claude_code_tells_its_models_and_limits() {
    let claude = Claude::detect(crucible_claude::find());
    claude.check();
    let account = claude.account();
    for model in &account.models {
        println!("{} {:?} {} {:?}", model.id, model.efforts, model.steady, model.offers);
    }
    let windows: Vec<_> = account.limits.iter().map(|it| (&it.window, it.resets.is_some())).collect();
    println!("{windows:?}");
    assert!(account.models.len() > 1 && account.problem.is_none());
}

/// Uses the installed program and a little of the plan: `cargo test -p crucible-claude -- --ignored`.
#[tokio::test]
#[ignore = "costs usage, start it by hand"]
async fn the_installed_claude_code_answers() {
    let folder = tempfile::tempdir().unwrap();
    let claude = Claude::detect(crucible_claude::find());
    let spec = SessionSpec { workdir: folder.path().into(), model: Some("haiku".into()), ..spec() };
    let mut run = open(&claude, &spec);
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
