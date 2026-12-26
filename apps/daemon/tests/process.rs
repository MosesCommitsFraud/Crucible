//! The real `crucibled` program, ended the hard way and the polite way.

#![allow(clippy::unwrap_used)]

use std::process::{Child, Command as Process, Stdio};
use std::time::Duration;

use crucible_client::{Client, Profile, Route, Update};
use crucible_proto::*;

fn start(profile: &Profile) -> Child {
    Process::new(env!("CARGO_BIN_EXE_crucibled"))
        .env("CRUCIBLE_DATA", profile.data())
        .env("CRUCIBLE_SCRIPTED", "1")
        // Cargo sets it for the tests. Nobody does for the users.
        .env_remove("RUST_MIN_STACK")
        .stdin(Stdio::null())
        .spawn()
        .unwrap()
}

/// Ends the program also when the test fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn waiting_turn(
    client: &Client,
    updates: &mut tokio::sync::mpsc::UnboundedReceiver<Update>,
) -> ThreadId {
    let thread = ThreadId::new();
    let create = Command::CreateThread {
        id: thread,
        project: None,
        account: "scripted".into(),
        workdir: "/work".into(),
        branch: None,
        base: None,
        origin: None,
        beside: None,
        remote: None,
        model: None,
        effort: None,
        mode: Mode::Supervised,
    };
    client.run(create).await.unwrap();
    client
        .run(Command::Send {
            thread,
            text: "ask make".into(),
            attachments: Vec::new(),
            delivery: Delivery::Queue,
        })
        .await
        .unwrap();
    loop {
        if let Update::Event { event: Event::RequestOpened(_), .. } = updates.recv().await.unwrap() {
            return thread;
        }
    }
}

async fn turns(client: &Client, thread: ThreadId) -> Vec<TurnState> {
    loop {
        // Fails until the client has noticed the new daemon.
        if let Ok(Reply::Conversation(found)) =
            client.call(Call::Conversation { thread, short: false, parts: false, before: None }).await
        {
            return found.turns.iter().map(|turn| turn.state).collect();
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_killed_daemon_loses_nothing_it_confirmed() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().join("data"));
    let scenario = async {
        let mut first = Running(start(&profile));
        let (client, mut updates) = Client::start(&profile, "test");
        let thread = waiting_turn(&client, &mut updates).await;
        first.0.kill().unwrap();
        first.0.wait().unwrap();

        let mut second = Running(start(&profile));
        assert_eq!(turns(&client, thread).await, [TurnState::Interrupted]);
        client.call(Call::Shutdown).await.unwrap();
        tokio::task::spawn_blocking(move || assert!(second.0.wait().unwrap().success())).await.unwrap();
    };
    tokio::time::timeout(Duration::from_secs(60), scenario).await.expect("it took too long");
}

/// As over SSH, but without it: a program that leads to the daemon and starts it.
#[tokio::test]
async fn a_daemon_is_reached_through_a_program() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().join("data"));
    let program = env!("CARGO_BIN_EXE_crucibled");
    let data = profile.data().display();
    let through: Vec<std::ffi::OsString> = if cfg!(windows) {
        let line = format!("set CRUCIBLE_DATA={data}&& set CRUCIBLE_SCRIPTED=1&& {program} relay");
        ["cmd", "/d", "/c"].into_iter().chain(line.split(' ')).map(Into::into).collect()
    } else {
        ["env", &format!("CRUCIBLE_DATA={data}"), "CRUCIBLE_SCRIPTED=1", program, "relay"]
            .map(Into::into)
            .into()
    };
    let scenario = async {
        let (client, mut updates) = Client::start(Route::Through(through), "test");
        let thread = waiting_turn(&client, &mut updates).await;
        // It is the same daemon that this computer reaches by itself.
        let (here, _updates) = Client::start(&profile, "test");
        assert_eq!(turns(&here, thread).await.len(), 1);
        here.call(Call::Shutdown).await.unwrap();
    };
    tokio::time::timeout(Duration::from_secs(60), scenario).await.expect("it took too long");
}

#[tokio::test]
async fn a_program_that_leads_nowhere_is_no_connection() {
    let nowhere = vec![env!("CARGO_BIN_EXE_crucibled").into(), "--version".into()];
    let (_client, mut updates) = Client::start(Route::Through(nowhere), "test");
    let update = tokio::time::timeout(Duration::from_secs(20), updates.recv()).await.unwrap().unwrap();
    assert!(matches!(update, Update::Disconnected { .. }), "{update:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_terminated_daemon_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().join("data"));
    let scenario = async {
        let mut daemon = Running(start(&profile));
        let (client, mut updates) = Client::start(&profile, "test");
        waiting_turn(&client, &mut updates).await;
        assert!(Process::new("kill").arg(daemon.0.id().to_string()).status().unwrap().success());
        tokio::task::spawn_blocking(move || assert!(daemon.0.wait().unwrap().success())).await.unwrap();
        assert!(!profile.endpoint().exists());
    };
    tokio::time::timeout(Duration::from_secs(60), scenario).await.expect("it took too long");
}

/// Asks GitHub about two branches, which only reads, and waits for the round that settles a thread:
/// `CRUCIBLE_PULLS="<clone>;<merged branch>;<open branch>" cargo test -p crucibled --test process -- --ignored pulls`.
/// Every thread gets a worktree next to the data of the test, which is removed from the clone by `git worktree prune`.
#[tokio::test]
#[ignore = "needs a signed in gh and a clone with a merged and an open pull request"]
async fn pulls_are_shown_and_a_merged_one_settles_its_thread() {
    let said = std::env::var("CRUCIBLE_PULLS").expect("CRUCIBLE_PULLS names the clone and its branches");
    let [root, merged, open] = said.split(';').collect::<Vec<_>>().try_into().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().join("data"));
    let scenario = async {
        let _daemon = Running(start(&profile));
        let (client, mut updates) = Client::start(&profile, "test");
        let project = ProjectId::new();
        client.run(Command::AddProject { id: project, name: "p".into(), root: root.into() }).await.unwrap();
        client.run(Command::TrustProject { project, trusted: true }).await.unwrap();
        let mut threads = Vec::new();
        // The open one first: threads are asked about in the order they were made.
        for (number, branch) in [open, merged].into_iter().enumerate() {
            let thread = ThreadId::new();
            let create = Command::CreateThread {
                id: thread,
                project: Some(project),
                account: "scripted".into(),
                workdir: root.into(),
                branch: Some(format!("crucible/trial-{}-{number}", std::process::id())),
                base: None,
                origin: None,
                beside: None,
                remote: None,
                model: None,
                effort: None,
                mode: Mode::Supervised,
            };
            client.run(create).await.unwrap();
            let send = Command::Send {
                thread,
                text: "say done".into(),
                attachments: Vec::new(),
                delivery: Delivery::Queue,
            };
            client.run(send).await.unwrap();
            let mut folder = None;
            loop {
                match updates.recv().await.unwrap() {
                    Update::Event { event: Event::Thread(it), .. } if it.id == thread => {
                        folder = Some(it.workdir);
                    }
                    Update::Event { event: Event::Turn(it), .. }
                        if it.thread == thread && it.state == TurnState::Finished =>
                    {
                        break;
                    }
                    _ => {}
                }
            }
            let switch = Process::new("git")
                .args(["switch", "--quiet", "--ignore-other-worktrees", branch])
                .current_dir(folder.unwrap())
                .status();
            assert!(switch.unwrap().success());
            threads.push(thread);
        }
        for (thread, state) in threads.iter().zip([PullState::Open, PullState::Merged]) {
            let Reply::Pull { pull, .. } = client.call(Call::Pull { thread: *thread }).await.unwrap() else {
                panic!("another answer");
            };
            let pull = pull.expect("the branch has a pull request");
            println!("{pull:?}");
            assert_eq!(pull.state, state);
        }
        loop {
            if let Update::Event { event: Event::Thread(it), .. } = updates.recv().await.unwrap()
                && it.state == ThreadState::Settled
            {
                assert_eq!(it.id, threads[1], "only the merged one is settled");
                break;
            }
        }
        client.call(Call::Shutdown).await.unwrap();
    };
    tokio::time::timeout(Duration::from_secs(180), scenario).await.expect("it took too long");
}
