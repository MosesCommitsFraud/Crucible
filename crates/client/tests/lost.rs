//! What becomes of requests when the connection to the daemon, played by this test, is lost.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use crucible_client::connection::greet;
use crucible_client::transport::Listener;
use crucible_client::{Client, ClientError, Profile, Update};
use crucible_proto::{Call, ClientMessage, Command, Hello, ProjectId, ThreadId};

async fn soon<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(Duration::from_secs(20), future).await.expect("it took too long")
}

#[tokio::test]
async fn what_was_not_answered_is_told_but_no_command() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().join("data"));
    std::fs::create_dir_all(profile.data()).unwrap();
    let mut listener = Listener::bind(&profile.endpoint()).unwrap();
    let (client, mut updates) = Client::start(&profile, "test");
    let connection = soon(async {
        greet(listener.accept().await.unwrap(), &Hello::new("daemon", "1"), false).await.unwrap()
    })
    .await;
    let push = Call::Push { thread: ThreadId::new() };
    let asked = tokio::spawn({
        let (client, push) = (client.clone(), push.clone());
        async move { client.call(push).await }
    });
    let (mut reader, writer, ..) = connection;
    let hears = async |reader: &mut _| {
        let frame = soon(crucible_client::connection::Reader::next(reader)).await.unwrap().unwrap();
        frame.parse::<ClientMessage>().unwrap().call
    };
    assert!(matches!(hears(&mut reader).await, Call::Subscribe { .. }));
    assert_eq!(hears(&mut reader).await, push);
    let command = tokio::spawn({
        let client = client.clone();
        async move { client.run(Command::RemoveProject { project: ProjectId::new() }).await }
    });
    assert!(matches!(hears(&mut reader).await, Call::Run { .. }));

    // Nobody listens any more, so what is asked now goes nowhere.
    drop((listener, reader, writer));
    assert_eq!(soon(asked).await.unwrap(), Err(ClientError::Disconnected));
    assert_eq!(soon(client.call(Call::Status)).await, Err(ClientError::Disconnected));
    let mut told = Vec::new();
    while told.len() < 2 {
        if let Update::Unanswered { call, sent } = soon(updates.recv()).await.unwrap() {
            told.push((*call, sent));
        }
    }
    assert_eq!(told, [(push, true), (Call::Status, false)]);
    assert!(!command.is_finished(), "it is sent again");
}
