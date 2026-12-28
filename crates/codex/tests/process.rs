//! The adapter with a real process behind it.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::time::Duration;

use crucible_agent::question::{Purpose, Question};
use crucible_agent::{Ended, Login, Provider, ProviderEvent, Session, SessionSpec, Setup};
use crucible_codex::Codex;
use crucible_proto::{Answer, ItemKind, LimitReset, Mode, ResetCredits};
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

fn open(codex: &Codex, spec: &SessionSpec) -> Run {
    let (sender, events) = channel(64);
    Run { session: codex.open(spec, sender).unwrap(), events }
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

    /// The same, if a new session can take its place.
    async fn lost(&mut self) -> Option<String> {
        match self.until(|event| matches!(event, ProviderEvent::Lost { .. })).await.1 {
            ProviderEvent::Lost { error } => error,
            other => panic!("{other:?}"),
        }
    }
}

fn fake() -> Codex {
    Codex::detect(Some(env!("CARGO_BIN_EXE_fake-codex").into()))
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
        model: "gpt-6-luna".into(),
        effort: None,
    }
}

#[tokio::test]
async fn a_question_needs_no_session() {
    let folder = tempfile::tempdir().unwrap();
    let codex = fake();
    assert!(codex.account().capabilities.writes);
    let ask = async |prompt: &str| codex.question(question(prompt, folder.path())).unwrap().await;
    assert_eq!(ask(r#"{"title":"A title"}"#).await.unwrap()["title"], "A title");
    assert_eq!(ask("limit").await.unwrap_err().to_string(), "You've hit your usage limit");
    assert_eq!(ask("words").await.unwrap_err().to_string(), "the answer is not JSON");
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0, "its files are gone");
}

#[test]
fn a_user_at_another_computer_signs_in_with_a_code() {
    let codex = fake();
    assert_eq!(codex.sign_in().unwrap().arguments, ["login"]);
    assert_eq!(codex.sign_in_from_afar().unwrap().arguments, ["login", "--device-auth"]);
}

#[tokio::test]
async fn an_account_is_started_as_the_user_set_it_up() {
    let codex = Codex::detect(None);
    let setup = |program: &str| Setup {
        program: Some(program.into()),
        home: Some("own".into()),
        shadow: None,
        arguments: vec!["-c".into(), "a=b c".into()],
        variables: vec![("SET_BY_USER".into(), "yes".into()), ("CODEX_HOME".into(), "other".into())],
    };
    let folder = tempfile::tempdir().unwrap();
    let work = codex.another(Login { id: "w".into(), name: "Work".into(), folder: folder.path().into() });
    let work = work.unwrap();
    for (account, home) in [(&codex as &dyn Provider, Path::new("own")), (&*work, folder.path())] {
        account.set_up(setup(env!("CARGO_BIN_EXE_fake-codex")));
        account.check();
        assert_eq!(account.account().plan.as_deref(), Some("ChatGPT Plus Subscription"));
        let (sender, events) = channel(64);
        let mut run = Run { session: account.open(&spec(), sender).unwrap(), events };
        run.session.send("how".into()).unwrap();
        let said = format!("app-server -c a=b c | {} | yes", home.display());
        assert_eq!(run.turn().await, (said, Ended::Finished));
    }

    // With a login apart, all else comes from the folder that is shared.
    let (shared, apart) = (folder.path().join("shared"), folder.path().join("apart"));
    let program = env!("CARGO_BIN_EXE_fake-codex");
    codex.set_up(Setup {
        home: Some(shared.clone()),
        shadow: Some(apart.clone()),
        arguments: Vec::new(),
        ..setup(program)
    });
    codex.check();
    assert_eq!(codex.account().problem, None);
    assert!(apart.join("sessions").is_dir() && shared.join("sessions").is_dir());
    let (sender, events) = channel(64);
    let mut run = Run { session: codex.open(&spec(), sender).unwrap(), events };
    run.session.send("how".into()).unwrap();
    let (said, _) = run.turn().await;
    assert!(said.starts_with("app-server -c marketplaces.openai-bundled.source="), "{said}");
    assert!(said.ends_with(&format!(" | {} | yes", apart.display())), "{said}");

    // Nothing of the user is replaced, and the account says why it cannot be used.
    codex.set_up(Setup { home: Some(apart.clone()), shadow: Some(apart), ..setup(program) });
    codex.check();
    assert!(codex.account().problem.is_some_and(|it| it.contains("another folder")));

    codex.set_up(setup("/not/there"));
    codex.check();
    assert_eq!(codex.account().problem.as_deref(), Some("Codex does not start"));
}

/// Uses the installed program and a little of the plan: `cargo test -p crucible-codex -- --ignored`.
#[tokio::test]
#[ignore = "costs usage, start it by hand"]
async fn the_installed_codex_writes_a_title() {
    let folder = tempfile::tempdir().unwrap();
    let codex = Codex::detect(crucible_codex::find());
    let prompt = "Return a JSON object with key: title. Name a chat about a slow login page.";
    let answer = codex.question(question(prompt, folder.path())).unwrap().await.unwrap();
    assert!(!answer["title"].as_str().unwrap().is_empty());
}

#[tokio::test]
async fn several_turns_share_one_process() {
    let codex = fake();
    let mut run = open(&codex, &spec());
    run.session.send("hello".into()).unwrap();
    let (_, session) = run.until(|event| matches!(event, ProviderEvent::Session { .. })).await;
    assert_eq!(session, ProviderEvent::Session { native: "t".into() });
    // What the subscription used, asked for at the start, comes with the first turn.
    let (text, ended) = run.until(|event| matches!(event, ProviderEvent::TurnEnded { .. })).await;
    let ProviderEvent::TurnEnded { how, usage: Some(usage) } = ended else { panic!("{ended:?}") };
    assert_eq!((text.as_str(), how), ("hello", Ended::Finished));
    let five = usage.limits.iter().find(|it| it.window == "five_hour").expect("the five hours are known");
    assert_eq!((five.used, five.resets), (Some(0.25), Some(1_800_000_000_000)));
    run.session.send("ask".into()).unwrap();
    let (_, request) = run.until(|event| matches!(event, ProviderEvent::RequestOpened { .. })).await;
    let ProviderEvent::RequestOpened { native, .. } = request else { panic!("{request:?}") };
    run.session.answer(&native, &Answer::Deny { reason: String::new() }).unwrap();
    assert_eq!(run.turn().await, ("decline".into(), Ended::Finished));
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
    assert_eq!(run.lost().await.unwrap(), "no such thread");
}

#[tokio::test]
async fn the_installation_is_looked_at_once() {
    let codex = fake();
    let seen = async {
        while codex.account().version.is_none() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, seen).await.unwrap();
    let account = codex.account();
    assert_eq!(account.version.unwrap(), "9.8.7");
    assert!(account.problem.unwrap().contains("signed in"));
    assert_eq!(account.models.iter().map(|it| it.name.as_str()).collect::<Vec<_>>(), ["Best"]);
    assert_eq!(account.capabilities.efforts, ["huge"]);
    // The limits come along, so that they are known before any thread ran.
    let limit = account.limits.first().expect("it asked for the limits");
    assert_eq!((limit.window.as_str(), limit.used), ("five_hour", Some(0.25)));
    assert!(account.limits_at.is_some());
    let first = 1_800_000_600_000;
    assert_eq!(
        account.resets,
        Some(ResetCredits { left: 2, expires: Some(first) }),
        "one is used up already"
    );
    assert!(Codex::detect(None).open(&spec(), channel(1).0).is_err());
}

#[test]
fn a_credit_is_used_up_once_however_often_it_is_tried() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("reset");
    let codex = fake();
    codex.set_up(Setup {
        variables: vec![("RESET".into(), file.to_str().unwrap().into())],
        ..Setup::default()
    });
    let reset = |outcome: &str| {
        std::fs::write(&file, outcome).unwrap();
        codex.reset_limits().unwrap().ok()
    };
    // Nobody knows what came of it when Codex ends without an answer.
    assert_eq!((reset("end"), reset("end")), (None, None));
    assert_eq!(reset("reset"), Some(LimitReset::Done));
    assert_eq!(reset("error"), None);
    assert_eq!(reset("noCredit"), Some(LimitReset::NoCredit));
    assert_eq!(reset("nothingToReset"), Some(LimitReset::Nothing));
    assert_eq!(reset("alreadyRedeemed"), Some(LimitReset::Again));
    let keys = std::fs::read_to_string(file.with_extension("keys")).unwrap();
    let keys: Vec<_> = keys.lines().collect();
    assert_eq!((keys.len(), keys[0] == keys[1], keys[1] == keys[2]), (7, true, true));
    assert_eq!(keys[3], keys[4], "it may be used up even after an error");
    let others: std::collections::HashSet<_> = keys.iter().collect();
    assert_eq!(others.len(), 4, "each has one of its own once it is known what came of the last");
}

/// Opens a thread in the installed program without sending anything: `cargo test -p crucible-codex -- --ignored opens`.
#[tokio::test]
#[ignore = "needs an installed and signed in Codex"]
async fn the_installed_codex_opens_a_thread() {
    let folder = tempfile::tempdir().unwrap();
    let codex = Codex::detect(crucible_codex::find());
    for mode in codex.account().capabilities.modes {
        let mut run = open(&codex, &SessionSpec { workdir: folder.path().into(), mode, ..spec() });
        run.until(|event| matches!(event, ProviderEvent::Session { .. })).await;
        run.session.kill();
        assert_eq!(run.exit().await, None);
    }
}

/// Uses the installed program and a little of the plan: `cargo test -p crucible-codex -- --ignored`.
#[tokio::test]
#[ignore = "costs usage, start it by hand"]
async fn the_installed_codex_answers() {
    let folder = tempfile::tempdir().unwrap();
    let codex = Codex::detect(crucible_codex::find());
    let spec = SessionSpec { workdir: folder.path().into(), ..spec() };
    let mut run = open(&codex, &spec);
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
