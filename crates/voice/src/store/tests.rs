use std::io::{BufRead, BufReader};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use super::*;
use crate::catalog::Engine;

/// A server on this computer that breaks off now and then, and a client for it.
struct Server {
    address: String,
    asked: Arc<Mutex<Vec<(String, u64)>>>,
}

/// How the server answers a request for a path from a byte on.
type Answer = dyn Fn(&str, u64) -> (u16, Vec<u8>) + Send + Sync;

impl Server {
    fn new(answer: Box<Answer>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                let path = lines.next().unwrap_or_default().split(' ').nth(1).unwrap_or_default().to_owned();
                let from = lines
                    .take_while(|it| !it.is_empty())
                    .find_map(|it| it.strip_prefix("Range: bytes=")?.strip_suffix('-')?.parse().ok())
                    .unwrap_or(0);
                seen.lock().unwrap().push((path.clone(), from));
                let (status, body) = answer(&path, from);
                let mut stream = stream;
                let _ = write!(stream, "HTTP/1.1 {status} x\r\n\r\n");
                let _ = stream.write_all(&body);
            }
        });
        Self { address, asked }
    }
}

impl Fetch for Server {
    fn get(&self, url: &str, from: u64) -> Result<Reply, String> {
        let mut stream = TcpStream::connect(&self.address).map_err(|it| it.to_string())?;
        write!(stream, "GET {url} HTTP/1.1\r\nRange: bytes={from}-\r\n\r\n").map_err(|it| it.to_string())?;
        let mut body = BufReader::new(stream);
        let mut line = String::new();
        body.read_line(&mut line).map_err(|it| it.to_string())?;
        let status = line.split(' ').nth(1).and_then(|it| it.parse().ok()).ok_or("no answer")?;
        body.read_line(&mut line).map_err(|it| it.to_string())?;
        Ok(Reply { status, body: Box::new(body) })
    }
}

fn leak(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn hexed(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast()));
    for (name, bytes) in files {
        let mut header = tar::Header::new_ustar();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_cksum();
        tar.append(&header, *bytes).unwrap();
    }
    tar.into_inner().unwrap().finish().unwrap()
}

fn engine() -> Vec<u8> {
    let contract = format!(r#"{{"version":"{VERSION}","header_hash":"{HEADER}"}}"#);
    archive(&[("package/engine.lib", b"engine"), ("package/contract.json", contract.as_bytes())])
}

fn model() -> Vec<u8> {
    (0..600_000u32).map(|it| (it * 7 % 251) as u8).collect()
}

fn catalog(engine: &[u8], model: &[u8]) -> Catalog {
    Catalog {
        engine: Engine {
            part: Part {
                file: "engine.tgz",
                url: "/engine",
                bytes: engine.len() as u64,
                hash: Hash::Sha512(leak(hexed(&Sha512::digest(engine)))),
            },
            folder: "engine-2",
            library: "engine.lib",
            unpacked: 100,
        },
        model: Part {
            file: "model.gguf",
            url: "/model",
            bytes: model.len() as u64,
            hash: Hash::Sha256(leak(hexed(&Sha256::digest(model)))),
        },
    }
}

fn store(folder: &Path, catalog: Catalog) -> Store {
    Store { folder: folder.join("voice"), catalog, patience: Duration::from_millis(1) }
}

fn answers(engine: Vec<u8>, model: Vec<u8>, most: usize) -> Box<Answer> {
    Box::new(move |path, from| {
        let all = if path == "/engine" { &engine } else { &model };
        let from = from as usize;
        (206, all[from..all.len().min(from + most)].to_vec())
    })
}

#[test]
fn a_download_that_breaks_off_goes_on_where_it_was() {
    let home = tempfile::tempdir().unwrap();
    let (engine, model) = (engine(), model());
    let store = store(home.path(), catalog(&engine, &model));
    fs::create_dir_all(home.path().join("voice/engine-1")).unwrap();
    let server = Server::new(answers(engine.clone(), model.clone(), 250_000));
    assert!(!store.ready());

    let told = Mutex::new(Vec::new());
    store.download(&server, &AtomicBool::new(false), &|it| told.lock().unwrap().push(it)).unwrap();

    assert!(store.ready());
    assert_eq!(fs::read(store.model()).unwrap(), model);
    assert_eq!(fs::read(store.library()).unwrap(), b"engine");
    assert!(!home.path().join("voice/engine-1").exists());
    let asked = server.asked.lock().unwrap().clone();
    let models: Vec<u64> = asked.iter().filter(|it| it.0 == "/model").map(|it| it.1).collect();
    assert_eq!(models, [0, 250_000, 500_000]);
    let told = told.into_inner().unwrap();
    let total = store.bytes();
    assert_eq!(told.last(), Some(&Progress::Checking));
    assert_eq!(told[told.len() - 2], Progress::Loaded { done: total, total });

    // Nothing is loaded twice, and all of it goes again.
    store.download(&server, &AtomicBool::new(false), &|_| panic!("it is there")).unwrap();
    assert!(store.size() > 600_000);
    store.remove().unwrap();
    assert!(!store.ready() && store.size() == 0);
}

#[test]
fn a_server_that_begins_anew_does_not_spoil_the_file() {
    let home = tempfile::tempdir().unwrap();
    let (engine, model) = (engine(), model());
    let store = store(home.path(), catalog(&engine, &model));
    fs::create_dir_all(home.path().join("voice")).unwrap();
    fs::write(home.path().join("voice/model.gguf.part"), [9; 1000]).unwrap();
    let server = Server::new(Box::new(move |path, _| {
        (200, if path == "/engine" { engine.clone() } else { model.clone() })
    }));
    store.download(&server, &AtomicBool::new(false), &|_| ()).unwrap();
    assert!(store.ready());
}

#[test]
fn what_is_not_what_it_should_be_never_gets_its_name() {
    let home = tempfile::tempdir().unwrap();
    let (engine, model) = (engine(), model());
    let store = store(home.path(), catalog(&engine, &model));
    let mut wrong = model.clone();
    wrong[5] ^= 1;
    let server = Server::new(answers(engine, wrong, usize::MAX / 2));
    let error = store.download(&server, &AtomicBool::new(false), &|_| ()).unwrap_err();
    assert!(matches!(error, Error::Damaged("model.gguf")), "{error}");
    assert!(!store.ready() && !store.library().exists());
    assert!(!home.path().join("voice/model.gguf.part").exists());
}

#[test]
fn a_network_that_was_there_is_waited_for() {
    let home = tempfile::tempdir().unwrap();
    let (engine, model) = (engine(), model());
    let store = store(home.path(), catalog(&engine, &model));
    let there = answers(engine, model, 100_000);
    let left = Mutex::new(TRIES + 2);
    let server = Server::new(Box::new(move |path, from| {
        let mut left = left.lock().unwrap();
        if path == "/model" && from >= 200_000 && *left > 0 {
            *left -= 1;
            return (408, Vec::new());
        }
        there(path, from)
    }));
    store.download(&server, &AtomicBool::new(false), &|_| ()).unwrap();
    assert!(store.ready());
}

#[test]
fn it_gives_up_and_can_be_cancelled() {
    let home = tempfile::tempdir().unwrap();
    let (engine, model) = (engine(), model());
    let store = store(home.path(), catalog(&engine, &model));
    let server = Server::new(Box::new(|_, _| (503, Vec::new())));
    let error = store.download(&server, &AtomicBool::new(false), &|_| ()).unwrap_err();
    assert!(matches!(&error, Error::Network(it) if it == "HTTP 503"), "{error}");
    assert_eq!(server.asked.lock().unwrap().len(), TRIES as usize);

    let server = Server::new(answers(engine, model, 100_000));
    let cancel = AtomicBool::new(false);
    let stop = |it| {
        if matches!(it, Progress::Loaded { done, .. } if done > 100_000) {
            cancel.store(true, Ordering::Relaxed);
        }
    };
    assert!(matches!(store.download(&server, &cancel, &stop), Err(Error::Cancelled)));
    // What came so far is kept for the next time.
    assert!(store.size() > 100_000 && !store.ready());
}

#[test]
fn two_windows_do_not_load_at_once() {
    let home = tempfile::tempdir().unwrap();
    let store = store(home.path(), catalog(&engine(), &model()));
    fs::create_dir_all(home.path().join("voice")).unwrap();
    let _held = store.lock().unwrap();
    let server = Server::new(Box::new(|_, _| (503, Vec::new())));
    let error = store.download(&server, &AtomicBool::new(false), &|_| ()).unwrap_err();
    assert!(matches!(error, Error::Busy));
}

#[test]
fn an_archive_cannot_write_outside_its_folder() {
    let home = tempfile::tempdir().unwrap();
    let model = model();
    let evil = archive(&[("package/../../../evil", b"x")]);
    let store = store(home.path(), catalog(&evil, &model));
    let server = Server::new(answers(evil, model, usize::MAX / 2));
    let error = store.download(&server, &AtomicBool::new(false), &|_| ()).unwrap_err();
    assert!(matches!(error, Error::Damaged("engine.tgz")), "{error}");
    assert!(!home.path().join("evil").exists());
}
