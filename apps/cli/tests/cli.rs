//! The real `crucible` program against a daemon.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::Output;
use std::time::Duration;

use crucible_client::Profile;
use crucibled::{Home, Providers, serve};

async fn crucible(data: PathBuf, arguments: &'static [&'static str]) -> (i32, String) {
    let run = tokio::process::Command::new(env!("CARGO_BIN_EXE_crucible"))
        .args(arguments)
        .env("CRUCIBLE_DATA", data)
        .output();
    let Output { status, stdout, .. } =
        tokio::time::timeout(Duration::from_secs(20), run).await.unwrap().unwrap();
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
}

#[tokio::test]
async fn the_daemon_is_shown_read_and_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let profile = Profile::new(&data);
    assert_eq!(crucible(data.clone(), &["status"]).await, (3, String::new()));

    let home = Home::claim(profile.clone()).unwrap();
    std::fs::write(profile.log(), "one\ntwo\nthree\n").unwrap();
    let daemon = tokio::spawn(serve(home, Providers::new()));
    let status = loop {
        let (code, text) = crucible(data.clone(), &["status", "--json"]).await;
        if code == 0 {
            break text;
        }
    };
    assert!(status.contains("\"active_turns\": 0"), "{status}");
    assert_eq!(crucible(data.clone(), &["logs", "--lines", "2"]).await, (0, "two\nthree\n".into()));
    assert_eq!(crucible(data.clone(), &["stop"]).await.0, 0);
    daemon.await.unwrap().unwrap();
    assert_eq!(crucible(data, &["status"]).await.0, 3);
}
