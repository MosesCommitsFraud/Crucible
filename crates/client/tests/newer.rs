//! A client with a daemon of a later version, played by this test.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use crucible_client::connection::{Reader, Writer, greet};
use crucible_client::transport::Listener;
use crucible_client::{Client, ClientError, Profile, Update};
use crucible_proto::{Call, Channel, ClientMessage, Event, Frame, Hello, ProjectId, ServerMessage};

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
