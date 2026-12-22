use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;

use rune_update::model::{InstallKind, TargetArch, TargetOs};
use rune_update::packaging::manifest::{
    Ed25519Keypair, ManifestBuildInput, TargetArtifactInput, build_and_sign_manifest, generate_keypair,
    sha256_reader,
};

use super::*;

const FILE: &str = "https://example.org/files/new";
const PLATFORM: TargetPlatform =
    TargetPlatform { os: TargetOs::Windows, arch: TargetArch::X86_64, install: InstallKind::WindowsBundle };

/// What lies at each address.
#[derive(Default)]
struct Shelf(Mutex<HashMap<String, Vec<u8>>>);

impl Shelf {
    fn put(&self, address: &str, bytes: impl Into<Vec<u8>>) {
        self.0.lock().unwrap().insert(address.into(), bytes.into());
    }
}

impl Transport for Shelf {
    fn get(&self, asked: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let found = self.0.lock().unwrap().get(&asked.url).cloned();
        let status = if found.is_some() { 200 } else { 404 };
        let body = Box::new(Cursor::new(found.unwrap_or_default()));
        Ok(HttpResponse { status, headers: Vec::new(), body })
    }
}

/// Signed with `key`, unless there is none.
fn manifest(key: Option<&Ed25519Keypair>, version: &str, sequence: u64, file: &[u8]) -> String {
    let (size, checksum) = sha256_reader(&mut &*file).unwrap();
    let target = TargetArtifactInput {
        target_key: PLATFORM.target_key().into(),
        url: FILE.into(),
        size,
        checksum,
        patches: vec![],
    };
    let input = ManifestBuildInput {
        app: PROGRAM.into(),
        artifact: ARTIFACT.into(),
        channel: "stable".into(),
        sequence,
        version: version.into(),
        rollout_percent: 100,
        required: false,
        notes: None,
        targets: vec![target],
    };
    build_and_sign_manifest(&input, key.map(|it| it.secret_key())).unwrap()
}

struct Try {
    folder: tempfile::TempDir,
    shelf: Arc<Shelf>,
    key: Ed25519Keypair,
    source: Source,
}

fn source(key: &Ed25519Keypair, folder: &Path, shelf: &Arc<Shelf>) -> Source {
    Source::new(Track::Stable, vec![key.public_key], "1.0.0", folder.to_owned(), shelf.clone()).unwrap()
}

impl Try {
    fn new() -> Self {
        let (folder, shelf) = (tempfile::tempdir().unwrap(), Arc::new(Shelf::default()));
        let key = generate_keypair().unwrap();
        let source = source(&key, folder.path(), &shelf);
        Self { folder, shelf, key, source }
    }

    fn look(&self, manifest: String) -> Result<Option<String>, String> {
        self.shelf.put(&Track::Stable.manifest(), manifest);
        self.source.look(PLATFORM).map(|it| it.map(|it| it.version))
    }

    fn signed(&self, version: &str, sequence: u64) -> String {
        manifest(Some(&self.key), version, sequence, b"new")
    }
}

#[test]
fn a_newer_version_is_offered_and_loaded_once() {
    let it = Try::new();
    assert_eq!(it.look(it.signed("1.0.0", 1)), Ok(None));
    assert_eq!(it.look(it.signed("1.1.0", 2)), Ok(Some("1.1.0".into())));
    let offer = it.source.look(PLATFORM).unwrap().unwrap();
    assert!(it.source.fetch(&offer, |_| ()).is_err(), "there is no file yet");
    it.shelf.put(FILE, "new");
    let mut told = Vec::new();
    let file = it.source.fetch(&offer, |percent| told.push(percent)).unwrap();
    assert_eq!((fs::read(&file).unwrap().as_slice(), told.last()), (b"new".as_slice(), Some(&100)));
    // It is there now, also after a new start.
    it.shelf.put(FILE, "gone");
    assert_eq!(source(&it.key, it.folder.path(), &it.shelf).fetch(&offer, |_| ()), Ok(file));
}

#[test]
fn only_what_a_known_key_signed_counts() {
    let it = Try::new();
    assert!(it.look(manifest(None, "1.1.0", 2, b"new")).is_err(), "it is not signed");
    let other = generate_keypair().unwrap();
    assert!(it.look(manifest(Some(&other), "1.1.0", 2, b"new")).is_err(), "someone else signed it");
    let signed = it.signed("1.1.0", 2);
    assert!(it.look(signed.replace("1.1.0", "1.2.0")).is_err(), "the version was changed");
    let (_, real) = sha256_reader(&mut b"new".as_slice()).unwrap();
    let (_, false_one) = sha256_reader(&mut b"bad".as_slice()).unwrap();
    assert!(it.look(signed.replace(&real.to_hex(), &false_one.to_hex())).is_err(), "the file was changed");
    assert!(it.look(signed.replace("\"stable\"", "\"preview\"")).is_err(), "it belongs to another track");
    assert!(it.look(signed).is_ok());
}

#[test]
fn a_file_that_is_not_the_signed_one_is_thrown_away() {
    let it = Try::new();
    it.look(it.signed("1.1.0", 2)).unwrap();
    let offer = it.source.look(PLATFORM).unwrap().unwrap();
    for wrong in ["bad", "ne", "new and more"] {
        it.shelf.put(FILE, wrong);
        assert!(it.source.fetch(&offer, |_| ()).is_err(), "{wrong}");
        assert!(!it.folder.path().join(offer.file()).exists());
    }
    it.shelf.put(FILE, "new");
    let file = it.source.fetch(&offer, |_| ()).unwrap();
    assert_eq!(offer.is(&file), Ok(()));
    fs::write(&file, "bad").unwrap();
    assert!(offer.is(&file).is_err());
    assert!(it.source.fetch(&offer, |_| ()).is_ok(), "it is loaded again");
}

#[test]
fn nothing_older_is_offered_again() {
    let it = Try::new();
    assert_eq!(it.look(it.signed("0.9.0", 9)), Ok(None));
    assert_eq!(it.look(it.signed("1.2.0", 5)), Ok(Some("1.2.0".into())));
    assert!(it.look(it.signed("1.1.0", 4)).is_err());
    let again = source(&it.key, it.folder.path(), &it.shelf);
    assert!(again.look(PLATFORM).is_err(), "it is still known after a new start");
}

#[test]
fn a_version_cannot_lead_out_of_the_folder() {
    for right in ["1.0.0", "0.2.0-preview.3", "1.0.0+a1"] {
        assert!(is_version(right), "{right}");
    }
    for wrong in ["", "v1", "../1", "1/2", "1..2", "1.0 0", "1\\2"] {
        assert!(!is_version(wrong), "{wrong}");
    }
}

#[test]
fn keys_are_read_from_lines_or_not_at_all() {
    let (one, two) = ("ab".repeat(32), "01".repeat(32));
    assert_eq!(keys(&format!("# a key\n{one}\n\n {two} \n")), [[0xab; 32], [1; 32]]);
    assert!(keys(&format!("{one}\nab")).is_empty());
    assert!(keys("# none").is_empty());
    let readable = KEYS.lines().filter(|it| !it.is_empty() && !it.starts_with('#')).count();
    assert_eq!(own_keys().len(), readable);
}
