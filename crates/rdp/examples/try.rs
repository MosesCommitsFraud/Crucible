//! Signs in to a desktop that listens on this computer and says how quickly it answers.
//! `try <port> <user> <file with the password> <picture.png>`

use std::io::{Read, Write};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use crucible_rdp::{Copied, Desktop, Login, Room, Seen};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [port, user, file, to] = args.as_slice() else { anyhow::bail!("port, user, password file, picture") };
    let password = std::fs::read_to_string(file)?.trim_end().to_owned();
    let mut from = std::net::TcpStream::connect(("127.0.0.1", port.parse()?))?;
    from.set_nodelay(true)?;
    let out = Mutex::new(from.try_clone()?);
    let start = Instant::now();
    let (seen, taken) = mpsc::channel();
    let send = move |bytes: Vec<u8>| drop(out.lock().map(|mut it| it.write_all(&bytes)));
    let show = move |it| drop(seen.send((Instant::now(), it)));
    let login = Login { user: user.clone(), password };
    let desktop =
        Arc::new(Desktop::start(&login, Room { width: 1600, height: 900, scale: 100 }, send, show)?);
    let fed = Arc::clone(&desktop);
    std::thread::spawn(move || {
        let mut buffer = vec![0; 65536];
        while let Ok(count @ 1..) = from.read(&mut buffer) {
            fed.feed(buffer[..count].to_vec());
        }
    });
    let mut last = None;
    let mut next = |patience: u64| match taken.recv_timeout(Duration::from_millis(patience)) {
        Ok((at, Seen::Picture { width, height, rgba })) => {
            last = Some((width, height, rgba));
            Some(at)
        }
        Ok((at, Seen::Copied(copied))) => {
            println!("copied there: {copied:?}");
            Some(at)
        }
        Ok((_, Seen::Ended(why))) => {
            println!("ended: {why:?}");
            None
        }
        Ok((at, it)) => {
            println!("{it:?}");
            Some(at)
        }
        Err(_) => None,
    };
    let first = next(20_000);
    println!("first picture after {:?}", first.map(|it| it - start));
    desktop.offer(Copied { text: "from here\n".into(), ..Copied::default() });
    let settle = Instant::now();
    while settle.elapsed() < Duration::from_secs(8) {
        next(500);
    }
    // The menu key opens and closes something, so each press is answered by a picture.
    let mut took = Vec::new();
    for _ in 0..10 {
        while next(400).is_some() {}
        let pressed = Instant::now();
        desktop.key(0xE05B, true);
        desktop.key(0xE05B, false);
        took.extend(next(2000).map(|at| at - pressed));
    }
    took.sort();
    println!("answered {} of 10, median {:?}, all {took:?}", took.len(), took.get(took.len() / 2));
    let moving = Instant::now();
    let mut frames = 0;
    for step in 0..180u16 {
        desktop.pointer(300 + step * 5, 300 + step * 2);
        let end = Instant::now() + Duration::from_millis(16);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            frames += u32::from(next(left.as_millis().max(1) as u64).is_some());
        }
    }
    println!("{frames} pictures in {:?} of moving", moving.elapsed());
    desktop.fit(Room { width: 1280, height: 720, scale: 100 });
    let resized = Instant::now();
    while resized.elapsed() < Duration::from_secs(5) {
        next(500);
    }
    let (width, height, rgba) = last.ok_or_else(|| anyhow::anyhow!("no picture"))?;
    println!("in the end {width}x{height}");
    image::save_buffer(to, &rgba, width, height, image::ColorType::Rgba8)?;
    Ok(())
}
