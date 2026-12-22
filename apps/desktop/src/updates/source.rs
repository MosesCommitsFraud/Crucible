//! Where updates come from. What is offered counts only if it is signed with a key this build knows, and a file only
//! if it is the one that was signed.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rune_update::config::UpdaterConfig;
use rune_update::engine::UpdateEngine;
use rune_update::feed::{FeedOutcome, StaticJsonFeed, VersionPolicy};
use rune_update::model::{BuildChannel, Checksum, Payload, StagePhase, TargetPlatform};
use rune_update::store::FileUpdateStore;
use rune_update::transport::{HttpRequest, HttpResponse, Transport, TransportError, copy_verified};
use rune_update::trust::{SequenceState, SignatureMode, TrustPolicy};

use super::Track;

/// What the manifest has to be about.
const PROGRAM: &str = "crucible";
const ARTIFACT: &str = "desktop";
const KEYS: &str = include_str!("../../update-keys.txt");
/// What is known between two starts.
const STATE: &str = "state.json";

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub version: String,
    payload: Payload,
}

pub struct Source {
    engine: UpdateEngine,
    folder: PathBuf,
    channel: &'static str,
}

/// The keys in `written`. One that cannot be read makes all of them worthless, so that nobody misses it.
fn keys(written: &str) -> Vec<[u8; 32]> {
    let lines = written.lines().map(str::trim).filter(|it| !it.is_empty() && !it.starts_with('#'));
    let key = |line: &str| match Checksum::from_hex_sha256(line) {
        Ok(Checksum::Sha256(key)) => Some(key),
        _ => None,
    };
    lines.map(key).collect::<Option<Vec<_>>>().unwrap_or_default()
}

/// The keys this program came with.
pub fn own_keys() -> Vec<[u8; 32]> {
    keys(KEYS)
}

impl Track {
    fn channel(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Preview => "preview",
        }
    }

    fn manifest(self) -> String {
        let releases = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");
        match self {
            Self::Stable => format!("{releases}/latest/download/latest.json"),
            Self::Preview => format!("{releases}/download/preview/latest.json"),
        }
    }
}

/// The page of a version, for whom Crucible cannot replace itself.
pub fn page(version: &str) -> String {
    format!("{}/releases/tag/v{version}", env!("CARGO_PKG_REPOSITORY"))
}

/// A version ends up in the names of files and pages.
fn is_version(version: &str) -> bool {
    version.starts_with(|it: char| it.is_ascii_digit())
        && version.len() <= 64
        && version.chars().all(|it| it.is_ascii_alphanumeric() || matches!(it, '.' | '-' | '+'))
        && !version.contains("..")
}

impl Source {
    /// `None` without a key, since nothing could be trusted then. Files go to `folder`.
    pub fn new(
        track: Track,
        keys: Vec<[u8; 32]>,
        version: &str,
        folder: PathBuf,
        transport: Arc<dyn Transport>,
    ) -> Option<Self> {
        if keys.is_empty() {
            return None;
        }
        let channel = track.channel();
        let feed = StaticJsonFeed::new(track.manifest())
            .with_version_policy(VersionPolicy::SemverNewer)
            .with_require_rollout_percent(true)
            .with_expected_identity(PROGRAM, ARTIFACT, channel);
        let trust = TrustPolicy {
            ed25519_public_keys: keys,
            signature_mode: SignatureMode::Required,
            enforce_monotonic_sequence: true,
            ..TrustPolicy::default()
        };
        let config = UpdaterConfig::new("Crucible", version)
            .with_channels(BuildChannel::parse(channel), channel)
            .with_user_agent(format!("Crucible/{version}"))
            .with_trust(trust);
        let store = FileUpdateStore::new(folder.join(STATE));
        let engine = UpdateEngine::new(config, Arc::new(feed), transport, Arc::new(store));
        Some(Self { engine, folder, channel })
    }

    /// For pictures. No key belongs to these numbers.
    pub fn still() -> Self {
        struct Nowhere;
        impl Transport for Nowhere {
            fn get(&self, _: &HttpRequest) -> Result<HttpResponse, TransportError> {
                Err(TransportError::Policy("a picture does not load anything".into()))
            }
        }
        let folder = std::env::temp_dir().join("crucible-still");
        Self::new(Track::Stable, vec![[0; 32]], "0.1.0", folder, Arc::new(Nowhere)).expect("there is a key")
    }

    /// What is newer than this program, if anything is.
    pub fn look(&self, platform: TargetPlatform) -> Result<Option<Offer>, String> {
        let said = |error: rune_update::model::UpdateError| error.to_string();
        let found = match self.engine.check_feed(platform, &[platform.target_key()]).map_err(said)? {
            FeedOutcome::Available(found) => found,
            _ => return Ok(None),
        };
        let (version, payload) = (found.offer.version, found.offer.payload);
        let payload = payload.filter(|_| is_version(&version)).ok_or("the offer is not complete")?;
        // From now on nothing older counts, also if someone sends it again.
        if let Some(sequence) = found.offer.sequence {
            let seen = SequenceState {
                last_sequence: sequence,
                last_digest: payload.checksum.to_tagged_string().to_ascii_lowercase(),
            };
            let mut write = |data: &mut rune_update::store::StoreData| {
                data.record_channel_sequence(self.channel, self.channel, seen.clone())
            };
            self.engine.store().modify(&mut write).map_err(said)?;
        }
        Ok(Some(Offer { version, payload }))
    }

    /// Loads the file of an offer, or takes the one that was loaded before. Tells how much of it is there, in percent.
    pub fn fetch(&self, offer: &Offer, mut told: impl FnMut(u8)) -> Result<PathBuf, String> {
        let name = offer.file();
        let file = self.folder.join(&name);
        self.sweep(&name);
        if offer.is(&file).is_ok() {
            return Ok(file);
        }
        let mut last = 0;
        self.engine
            .download_verified_payload(&offer.payload, &self.folder, &name, |phase| {
                if let StagePhase::Downloading { downloaded, .. } = phase {
                    let percent = (downloaded * 100 / offer.payload.size.max(1)).min(100) as u8;
                    if percent != last {
                        last = percent;
                        told(percent);
                    }
                }
            })
            .map_err(|it| it.to_string())
    }

    /// Ends what is being loaded.
    pub fn stop(&self) {
        self.engine.cancel_in_flight();
    }

    /// Files of other versions are of no use any more.
    fn sweep(&self, but: &str) {
        for file in fs::read_dir(&self.folder).into_iter().flatten().flatten() {
            let name = file.file_name();
            if name != but && name.to_string_lossy().starts_with("Crucible-") {
                let _ = fs::remove_file(file.path());
            }
        }
    }
}

impl Offer {
    fn file(&self) -> String {
        let end = if cfg!(windows) { "-setup.exe" } else { ".AppImage" };
        format!("Crucible-{}{end}", self.version)
    }

    /// Whether `file` is what was signed. Asked again right before it runs, since it lay there for a while.
    pub fn is(&self, file: &Path) -> Result<(), String> {
        let opened = fs::File::open(file).map_err(|it| it.to_string())?;
        copy_verified(opened, &mut std::io::sink(), self.payload.size, self.payload.checksum, |_, _| ())
            .map(drop)
            .map_err(|it| it.to_string())
    }

    /// For pictures.
    pub fn still(version: &str) -> Self {
        let payload = Payload {
            format: rune_update::model::PayloadFormat::Installer,
            url: String::new(),
            size: 1,
            checksum: Checksum::Sha256([0; 32]),
            signature: None,
            deltas: Vec::new(),
        };
        Self { version: version.into(), payload }
    }
}

#[cfg(test)]
mod tests;
