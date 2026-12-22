//! Forwards a port with a program in the place of `ssh`, so that no other computer is needed.
#![allow(clippy::unwrap_used)]

use std::ffi::OsString;
use std::time::Duration;

use crucible_client::forward::{Forward, Refusal};
use crucible_client::ssh::Trouble;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

fn dial(way: &str) -> impl Fn(u16) -> Vec<OsString> + Send + 'static {
    let way = way.to_owned();
    move |port| {
        vec![
            env!("CARGO_BIN_EXE_fake-ssh").into(),
            (&way).into(),
            "-W".into(),
            format!("localhost:{port}").into(),
        ]
    }
}

/// A server that says what it hears in capitals, until the other end has said everything.
async fn shouts() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut bytes = [0; 1024];
                while let Ok(read @ 1..) = stream.read(&mut bytes).await {
                    stream.write_all(&bytes[..read].to_ascii_uppercase()).await.unwrap();
                }
            });
        }
    });
    port
}

/// One that surely nothing has.
async fn free() -> u16 {
    TcpListener::bind(("127.0.0.1", 0)).await.unwrap().local_addr().unwrap().port()
}

async fn says(stream: &mut TcpStream, said: &str) -> String {
    stream.write_all(said.as_bytes()).await.unwrap();
    let mut heard = vec![0; said.len()];
    stream.read_exact(&mut heard).await.unwrap();
    String::from_utf8(heard).unwrap()
}

#[tokio::test]
async fn a_port_of_another_computer_is_reached_until_it_is_closed() {
    let (real, remote) = (shouts().await, free().await);
    let forward = Forward::open(dial(&format!("{remote}:{real}")), remote).await.unwrap();
    let here = forward.port();
    let mut one = TcpStream::connect(("127.0.0.1", here)).await.unwrap();
    let mut two = TcpStream::connect(("127.0.0.1", here)).await.unwrap();
    assert_eq!(says(&mut one, "first").await, "FIRST");
    assert_eq!(says(&mut two, "second").await, "SECOND");
    assert_eq!(says(&mut one, "again").await, "AGAIN");
    // The end of what one says gets through, and then comes the rest.
    two.write_all(b"bye").await.unwrap();
    two.shutdown().await.unwrap();
    let mut rest = String::new();
    two.read_to_string(&mut rest).await.unwrap();
    assert_eq!(rest, "BYE");

    drop(forward);
    let ended = tokio::time::timeout(Duration::from_secs(20), one.read(&mut [0; 8])).await.unwrap();
    assert!(matches!(ended, Ok(0) | Err(_)), "open connections end as well");
    let gone = async {
        while TcpStream::connect(("127.0.0.1", here)).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(20), gone).await.unwrap();
}

#[tokio::test]
async fn a_way_back_to_this_computer_is_noticed() {
    assert_eq!(Forward::open(dial("near"), free().await).await.unwrap_err(), Refusal::Here);
}

#[tokio::test]
async fn it_says_why_there_is_no_way() {
    let denied = "a@b: Permission denied (publickey).";
    assert_eq!(Forward::open(dial(denied), 80).await.unwrap_err(), Trouble::Denied.into());
    let forbidden =
        "channel 0: open failed: administratively prohibited: open failed\nstdio forwarding failed";
    assert_eq!(Forward::open(dial(forbidden), 80).await.unwrap_err(), Refusal::Forbidden);
    let missing = |_| vec![OsString::from("crucible-no-such-program")];
    assert_eq!(Forward::open(missing, 80).await.unwrap_err(), Trouble::NoSsh.into());
}
