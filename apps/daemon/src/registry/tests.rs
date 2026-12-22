#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;
use sha2::{Digest, Sha256};

use super::*;

fn both(name: &str) -> Option<PathBuf> {
    Some(name.into())
}

fn none(_: &str) -> Option<PathBuf> {
    None
}

/// Answers each path with its bytes, and counts how often it was asked.
fn server(pages: Vec<(&'static str, Vec<u8>)>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(AtomicUsize::new(0));
    let count = asked.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut said = Vec::new();
            let mut chunk = [0; 1024];
            while !said.windows(4).any(|it| it == b"\r\n\r\n") {
                let read = stream.read(&mut chunk).unwrap();
                said.extend_from_slice(&chunk[..read]);
            }
            count.fetch_add(1, Ordering::SeqCst);
            let said = String::from_utf8_lossy(&said);
            let path = said.split(' ').nth(1).unwrap_or_default();
            let page = pages.iter().find(|it| it.0 == path);
            let (status, body) = page.map_or((404, &b""[..]), |it| (200, it.1.as_slice()));
            let head =
                format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body));
        }
    });
    (base, asked)
}

fn agent(id: &str, name: &str, how: &Value) -> Value {
    json!({ "id": id, "name": name, "version": "1.2.0", "description": "Writes code", "authors": ["Harbor"],
        "repository": "https://example.com/r", "website": "javascript:x", "distribution": how })
}

fn packages(id: &str, name: &str) -> Value {
    agent(id, name, &json!({ "npx": { "package": format!("@harbor/{id}@1.2.0"), "args": ["--acp"] } }))
}

fn registry(folder: &Path, address: String) -> Registry {
    Registry { address, tools: both, ..Registry::new(&Profile::new(folder)) }
}

#[test]
fn only_what_is_right_is_taken() {
    let target = targets()[0];
    let build = |archive: &str, cmd: &str| {
        json!({ "binary": { target: { "archive": archive, "cmd": cmd, "env": { "A": "b" } } },
            "npx": { "package": "x@1.0.0" } })
    };
    let all = json!({ "agents": [
        agent("own", "Own", &build("https://example.com/a.zip", "./bin/own.exe")),
        agent("own", "Twice", &build("https://example.com/a.zip", "own")),
        agent("above", "Above", &build("https://example.com/a.zip", "../own")),
        agent("plain", "Plain", &build("http://example.com/a.zip", "own")),
        agent("Large Id", "Id", &build("https://example.com/a.zip", "own")),
        agent("range", "Range", &json!({ "npx": { "package": "x@latest" } })),
        agent("option", "Option", &json!({ "npx": { "package": "--x@1.0.0" } })),
        agent("other", "Other", &json!({ "binary": { "plan9-mips": { "archive": "https://a.b/c", "cmd": "c" } } })),
        agent("snake", "Snake", &json!({ "uvx": { "package": "snake==2.0", "args": ["acp"] } })),
        json!({ "id": "half" }), json!(3),
    ] });
    let found = entries(&all.to_string(), both).unwrap();
    let forms: Vec<_> = found.iter().map(|it| (it.listed.id.as_str(), it.listed.form)).collect();
    // A build that cannot be used gives way to the package.
    assert_eq!(
        forms,
        [("own", AcpForm::Binary), ("above", AcpForm::Npx), ("plain", AcpForm::Npx), ("snake", AcpForm::Uvx)]
    );
    assert_eq!(found[0].variables, [("A".to_owned(), "b".to_owned())]);
    assert_eq!((&found[0].listed.website, found[0].listed.repository.is_some()), (&None, true));
    assert!(
        matches!(&found[0].how, How::Binary { program, .. } if *program == Path::new("bin").join("own.exe"))
    );
    assert_eq!(entries(&all.to_string(), none).unwrap().len(), 1, "nothing here fetches packages");
    assert!(entries("<html>", both).is_none());
}

#[tokio::test]
async fn it_is_searched_and_still_known_when_it_cannot_be_reached() {
    let folder = tempfile::tempdir().unwrap();
    let all = json!({ "agents": [packages("deep-harbor", "Deep"), packages("harbor", "Zebra"), packages("boat", "Boat")] });
    let (base, asked) = server(vec![("/r.json", all.to_string().into_bytes())]);
    let there = registry(folder.path(), format!("{base}/r.json"));
    std::fs::create_dir_all(there.file.parent().unwrap()).unwrap();
    let ids = |all: Vec<AcpListed>| all.into_iter().map(|it| it.id).collect::<Vec<_>>();
    assert_eq!(ids(there.search("").await.unwrap()), ["boat", "deep-harbor", "harbor"]);
    // By its id, by a word of it, and last by who wrote it.
    assert_eq!(ids(there.search(" Harbor").await.unwrap()), ["harbor", "deep-harbor", "boat"]);
    assert!(there.search("sail").await.unwrap().is_empty());
    assert_eq!(asked.load(Ordering::SeqCst), 1);

    let gone = registry(folder.path(), "http://127.0.0.1:1/r.json".into());
    assert_eq!(gone.search("").await.unwrap().len(), 3);
    let start = gone.start("boat", false).await.unwrap();
    assert_eq!((start.program.as_str(), start.arguments), ("", vec!["--acp".to_owned()]));
    assert_eq!(gone.start("ship", false).await.unwrap_err().reason, Some(Reason::NoAcp));
    let empty = tempfile::tempdir().unwrap();
    let nothing = registry(empty.path(), "http://127.0.0.1:1/r.json".into());
    assert_eq!(nothing.search("").await.unwrap_err().reason, Some(Reason::NoAcpRegistry));
}

fn built(archive: String, program: &str, sha256: Option<String>) -> Entry {
    let how = How::Binary { target: "here", archive, program: program.into(), sha256 };
    let listed = AcpListed { id: "own".into(), version: "1.2.0".into(), ..AcpListed::default() };
    Entry { listed, authors: String::new(), how, arguments: Vec::new(), variables: Vec::new() }
}

#[tokio::test]
async fn a_build_is_checked_before_it_is_kept() {
    let folder = tempfile::tempdir().unwrap();
    let packed = folder.path().join("packed");
    std::fs::create_dir_all(packed.join("bin")).unwrap();
    std::fs::write(packed.join("bin").join("own"), "a program").unwrap();
    let archive = folder.path().join("a.tgz");
    let mut tar = std::process::Command::new("tar");
    let tar = tar.arg("-czf").arg(&archive).arg("-C").arg(&packed).arg("bin");
    assert!(tar.status().unwrap().success());
    let archive = std::fs::read(archive).unwrap();
    let sum: String = Sha256::digest(&archive).iter().map(|it| format!("{it:02x}")).collect();
    let (base, asked) = server(vec![("/a.tgz", archive), ("/raw", b"raw".to_vec())]);
    let agents = folder.path().join("agents");
    let install = |entry: Entry| {
        let agents = agents.clone();
        async move { install::install(&entry, &agents, none).await }
    };

    let refused = install(built(format!("{base}/a.tgz"), "bin/own", Some("0".repeat(64)))).await.unwrap_err();
    assert!(refused.to_string().contains("not the one expected"));
    assert!(install(built(format!("{base}/a.tgz"), "bin/none", None)).await.is_err());
    assert!(install(built(format!("{base}/none"), "bin/own", None)).await.is_err());
    // Nothing is left of any of them.
    assert_eq!(std::fs::read_dir(agents.join("own").join("1.2.0")).unwrap().count(), 0);

    let entry = built(format!("{base}/a.tgz"), "bin/own", Some(sum));
    let program = install(entry.clone()).await.unwrap();
    assert_eq!(std::fs::read_to_string(&program).unwrap(), "a program");
    let before = asked.load(Ordering::SeqCst);
    assert_eq!(install(entry).await.unwrap(), program);
    assert_eq!(asked.load(Ordering::SeqCst), before, "it is here already");

    let mut raw = built(format!("{base}/raw"), "own", None);
    raw.listed.version = "2.0.0".into();
    assert_eq!(std::fs::read_to_string(install(raw).await.unwrap()).unwrap(), "raw");
}

/// As npm leaves it, so npm itself is not needed.
#[tokio::test]
async fn a_package_is_started_by_the_program_it_names() {
    let folder = tempfile::tempdir().unwrap();
    let place = folder.path().join("harbor").join("1.2.0").join("npm");
    let (shared, bin) = if cfg!(windows) {
        (place.clone(), place.join("sail.cmd"))
    } else {
        (place.join("lib"), place.join("bin/sail"))
    };
    let package = shared.join("node_modules").join("@harbor").join("harbor");
    std::fs::create_dir_all(&package).unwrap();
    std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
    std::fs::write(&bin, "").unwrap();
    std::fs::write(package.join("package.json"), json!({ "bin": { "sail": "x.js" } }).to_string()).unwrap();
    let all = json!({ "agents": [packages("harbor", "Harbor")] }).to_string();
    let entry = entries(&all, both).unwrap().remove(0);
    assert_eq!(install::install(&entry, folder.path(), none).await.unwrap(), bin);
}
