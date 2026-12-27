//! A client with a daemon of a later version, played by this test.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use crucible_client::connection::{Reader, Writer, greet};
use crucible_client::transport::Listener;
use crucible_client::{Client, ClientError, Profile, Update};
use crucible_proto::message::Outcome;
use crucible_proto::{
    Call, Channel, ClientMessage, Event, Frame, Hello, ItemId, ProjectId, Reply, ServerMessage, ThreadId,
};

async fn soon<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(Duration::from_secs(20), future).await.expect("it took too long")
}

fn says(json: &str) -> Frame {
    Frame { channel: Channel::CONTROL, payload: json.as_bytes().to_vec() }
}

#[tokio::test]
async fn what_this_version_does_not_know_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().join("data"));
    std::fs::create_dir_all(profile.data()).unwrap();
    let mut listener = Listener::bind(&profile.endpoint()).unwrap();
    let (client, mut updates) = Client::start(&profile, "test");

    let (mut reader, mut writer, ..) = soon(async {
        greet(listener.accept().await.unwrap(), &Hello::new("later", "9"), false).await.unwrap()
    })
    .await;
    let asked: ClientMessage = soon(reader.next()).await.unwrap().unwrap().parse().unwrap();
    assert!(matches!(asked.call, Call::Subscribe { after: None }));
    let overview = r#"{"projects":[],"threads":[],"turns":[],"requests":[],"later":1}"#;
    let gone = ProjectId::new();
    for message in [
        format!(
            r#"{{"message":"response","id":{},"ok":{{"reply":"snapshot","seq":4,"overview":{overview}}}}}"#,
            asked.id
        ),
        r#"{"message":"event","seq":5,"event":{"event":"later","more":true}}"#.into(),
        r#"{"message":"later"}"#.into(),
        removed(6, gone),
    ] {
        writer.send(&says(&message)).await.unwrap();
    }
    let mut seen = Vec::new();
    while seen.len() < 3 {
        seen.push(soon(updates.recv()).await.unwrap());
    }
    assert!(matches!(&seen[..2], [Update::Met { .. }, Update::Snapshot { seq: 4, .. }]), "{seen:?}");
    assert_eq!(seen[2], Update::Event { seq: 6, event: Event::ProjectRemoved(gone) });

    // Only the request with such an answer fails, and the next one is fine.
    let answer = async |reader: &mut Reader<_>, writer: &mut _, reply: &str| {
        let asked: ClientMessage = soon(reader.next()).await.unwrap().unwrap().parse().unwrap();
        let text = format!(r#"{{"message":"response","id":{},"ok":{{"reply":"{reply}"}}}}"#, asked.id);
        Writer::send(writer, &says(&text)).await.unwrap();
    };
    let (failed, ()) = tokio::join!(client.call(Call::Status), answer(&mut reader, &mut writer, "later"));
    assert!(matches!(failed, Err(ClientError::Refused(_))), "{failed:?}");
    let (done, ()) =
        tokio::join!(client.call(Call::Shutdown), answer(&mut reader, &mut writer, "shutting_down"));
    assert!(done.is_ok(), "{done:?}");
}

fn removed(seq: u64, gone: ProjectId) -> String {
    let event = Event::ProjectRemoved(gone);
    let message = ServerMessage::Event { seq, event: Box::new(event) };
    String::from_utf8(Frame::control(&message).unwrap().payload).unwrap()
}

#[tokio::test]
async fn a_message_may_be_longer_than_a_frame() {
    let long = "long ".repeat(4_000_000);
    for joins in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path().join("data"));
        std::fs::create_dir_all(profile.data()).unwrap();
        let mut listener = Listener::bind(&profile.endpoint()).unwrap();
        let (client, _updates) = Client::start(&profile, "test");
        let mut hello = Hello::new("another", "9");
        if !joins {
            // As one from before this was possible.
            hello.capabilities.remove("long");
        }
        let (mut reader, mut writer, ..) =
            soon(async { greet(listener.accept().await.unwrap(), &hello, false).await.unwrap() }).await;
        let subscribed: ClientMessage = soon(reader.next()).await.unwrap().unwrap().parse().unwrap();
        assert!(matches!(subscribed.call, Call::Subscribe { .. }));

        let (thread, item) = (ThreadId::new(), ItemId::new());
        let answer = async {
            let asked: ClientMessage = reader.next().await.unwrap().unwrap().parse().unwrap();
            let reply = Reply::Output { output: long.clone() };
            let answer = ServerMessage::Response { id: asked.id, result: Outcome::Ok(reply) };
            writer.send(&Frame::control(&answer).unwrap()).await.is_ok()
        };
        let (reply, sent) = soon(async {
            tokio::select! {
                both = async { tokio::join!(client.call(Call::Output { thread, item }), answer) } => (Some(both.0), both.1),
                () = tokio::time::sleep(Duration::from_secs(if joins { 15 } else { 1 })) => (None, false),
            }
        })
        .await;
        assert_eq!(sent, joins);
        assert_eq!(reply.is_some_and(|it| it == Ok(Reply::Output { output: long.clone() })), joins);
    }
}
