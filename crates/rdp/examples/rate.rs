//! Signs in to a desktop that listens on this computer, and says how many pictures of it come while nobody touches it. Let
//! something move there. `rate <port> <user> <file with the password> <width> <height> [seconds]`

use std::io::{Read, Write};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use crucible_rdp::{Desktop, Login, Room, Seen};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [port, user, file, width, height, more @ ..] = args.as_slice() else {
        anyhow::bail!("port, user, password file, width, height, seconds")
    };
    let seconds = more.first().map_or(Ok(10), |it| it.parse())?;
    let password = std::fs::read_to_string(file)?.trim_end().to_owned();
    let mut from = std::net::TcpStream::connect(("127.0.0.1", port.parse()?))?;
    from.set_nodelay(true)?;
    let out = Mutex::new(from.try_clone()?);
    let (seen, taken) = mpsc::channel();
    let send = move |bytes: Vec<u8>| drop(out.lock().map(|mut it| it.write_all(&bytes)));
    let show = move |it| drop(seen.send((Instant::now(), it)));
    let room = Room { width: width.parse()?, height: height.parse()?, scale: 100 };
    let desktop = Arc::new(Desktop::start(&Login { user: user.clone(), password }, room, send, show)?);
    let bytes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (fed, came) = (Arc::clone(&desktop), Arc::clone(&bytes));
    std::thread::spawn(move || {
        let mut buffer = vec![0; 65536];
        while let Ok(count @ 1..) = from.read(&mut buffer) {
            came.fetch_add(count, std::sync::atomic::Ordering::Relaxed);
            fed.feed(buffer[..count].to_vec());
        }
    });
    // Signing in and the first pictures do not count.
    let begin = Instant::now() + Duration::from_secs(6);
    let (mut times, mut size, mut before) = (Vec::new(), (0, 0), 0);
    let end = begin + Duration::from_secs(seconds);
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match taken.recv_timeout(left) {
            Ok((at, Seen::Picture { width, height, .. })) if at >= begin => {
                if times.is_empty() {
                    before = bytes.load(std::sync::atomic::Ordering::Relaxed);
                }
                size = (width, height);
                times.push(at);
            }
            Ok((_, Seen::Ended(why))) => anyhow::bail!("ended: {why:?}"),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let mut gaps: Vec<_> = times.windows(2).map(|it| it[1] - it[0]).collect();
    gaps.sort();
    let of = |part: usize| gaps.get(gaps.len() * part / 100).copied().unwrap_or_default();
    let came =
        (bytes.load(std::sync::atomic::Ordering::Relaxed) - before) as f64 * 8.0 / 1e6 / seconds as f64;
    let rate = times.len() as f64 / seconds as f64;
    println!(
        "{}x{}: {rate:.1} pictures a second, between them {:?} in the middle and {:?} for one in twenty, {came:.1} Mbit/s",
        size.0,
        size.1,
        of(50),
        of(95)
    );
    Ok(())
}
