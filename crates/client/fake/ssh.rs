//! Stands in for `ssh -W` in the tests: connects what it reads and writes with a port, or complains as `ssh` does.
//!
//! `fake-ssh near -W localhost:PORT` is this computer itself. `fake-ssh PORT:REAL -W localhost:PORT` is another one, where
//! only `PORT` is served, by what listens on `REAL` here. Any other word before `-W` is what it complains.

use std::process::ExitCode;

use tokio::io::{AsyncWriteExt, copy, stdin, stdout};
use tokio::net::TcpStream;

#[tokio::main]
async fn main() -> ExitCode {
    let said: Vec<String> = std::env::args().skip(1).collect();
    let [way, _, to] = &said[..] else { return complain("usage: fake-ssh way -W localhost:port") };
    let wanted = to.trim_start_matches("localhost:");
    let real = match way.split_once(':') {
        _ if way == "near" => wanted,
        Some((port, real)) if real.bytes().all(|it| it.is_ascii_digit()) => {
            if port != wanted {
                return refused();
            }
            real
        }
        _ => return complain(way),
    };
    let Ok(port) = real.parse::<u16>() else { return complain("Bad stdio forwarding specification") };
    let Ok(stream) = TcpStream::connect(("127.0.0.1", port)).await else { return refused() };
    let (mut from, mut into) = stream.into_split();
    let up = tokio::spawn(async move {
        let _ = copy(&mut stdin(), &mut into).await;
        let _ = into.shutdown().await;
    });
    let mut out = stdout();
    let _ = copy(&mut from, &mut out).await;
    let _ = out.flush().await;
    up.abort();
    // What is read from the terminal is read in a thread that would keep this program.
    std::process::exit(0)
}

fn refused() -> ExitCode {
    complain("channel 0: open failed: connect failed: Connection refused\nstdio forwarding failed")
}

fn complain(why: &str) -> ExitCode {
    eprintln!("{why}");
    ExitCode::from(255)
}
