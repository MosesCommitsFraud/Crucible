//! The real `crucibled` program, ended the hard way and the polite way.

#![allow(clippy::unwrap_used)]

use std::process::{Child, Command as Process, Stdio};
use std::time::Duration;

use crucible_client::{Client, Profile, Update};
use crucible_proto::*;

fn start(profile: &Profile) -> Child {
    Process::new(env!("CARGO_BIN_EXE_crucibled"))
        .env("CRUCIBLE_DATA", profile.data())
        .env("CRUCIBLE_SCRIPTED", "1")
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
        if let Ok(Reply::Conversation(found)) = client.call(Call::Conversation { thread }).await {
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
