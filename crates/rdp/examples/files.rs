//! Signs in to a desktop that listens on this computer, offers files there for a while, and fetches what is copied there.
//! `files <port> <user> <file with the password> <seconds> <folder for what comes> <file or folder>...`

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use crucible_rdp::{Copied, Desktop, Login, Room, Seen};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [port, user, file, seconds, into, files @ ..] = args.as_slice() else {
        anyhow::bail!("port, user, password file, seconds, folder, files")
    };
    let password = std::fs::read_to_string(file)?.trim_end().to_owned();
    let mut from = std::net::TcpStream::connect(("127.0.0.1", port.parse()?))?;
    from.set_nodelay(true)?;
    let out = Mutex::new(from.try_clone()?);
    let (seen, taken) = mpsc::channel();
    let send = move |bytes: Vec<u8>| drop(out.lock().map(|mut it| it.write_all(&bytes)));
    let login = Login { user: user.clone(), password };
    let room = Room { width: 1280, height: 800, scale: 100 };
    let desktop = Arc::new(Desktop::start(&login, room, send, move |it| drop(seen.send(it)))?);
    let fed = Arc::clone(&desktop);
    std::thread::spawn(move || {
        let mut buffer = vec![0; 65536];
        while let Ok(count @ 1..) = from.read(&mut buffer) {
            fed.feed(buffer[..count].to_vec());
        }
    });
    let files = files.iter().map(PathBuf::from).collect();
    desktop.offer(Copied { files, ..Copied::default() });
    let start = Instant::now();
    let end = start + Duration::from_secs(seconds.parse()?);
    let mut fetches = 0;
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        let Ok(it) = taken.recv_timeout(left) else { break };
        match it {
            Seen::Picture { .. } => continue,
            Seen::Files(Some(_)) => {
                fetches += 1;
                desktop.fetch(PathBuf::from(into).join(fetches.to_string()));
            }
            _ => {}
        }
        println!("{:?} {it:?}", start.elapsed());
    }
    Ok(())
}
