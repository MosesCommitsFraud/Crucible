//! Servers that say what is left of quotas, which the user added. Their tokens stay here: a window only learns the
//! address.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use crucible_agent::history::time;
use crucible_client::Profile;
use crucible_forge::web::{self, Asked};
use crucible_proto::{
    Failure, FailureKind, QuotaAccount, QuotaReading, QuotaSource, QuotaWindow, Reason, Time,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const FILE: &str = "quotas.json";
/// An answer that is longer is none.
const MOST: usize = 1024 * 1024;
const ACCEPT: &str = "Accept: application/json";

pub type Shared = Arc<Quotas>;

#[derive(Clone, Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    source: QuotaSource,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    token: String,
}

pub struct Quotas {
    path: PathBuf,
    all: Mutex<Vec<Kept>>,
}

impl Quotas {
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let read = crate::private::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok());
        Self { path, all: Mutex::new(read.unwrap_or_default()) }
    }

    pub fn all(&self) -> Vec<QuotaSource> {
        self.kept().iter().map(|it| it.source.clone()).collect()
    }

    fn kept(&self) -> Vec<Kept> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn change(&self, change: impl FnOnce(&mut Vec<Kept>)) -> Result<(), Failure> {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = all.clone();
        change(&mut next);
        // What they said is asked again after a start.
        let bare = next.iter().cloned().map(|mut it| {
            it.source.read = None;
            it
        });
        let bytes = serde_json::to_vec_pretty(&bare.collect::<Vec<_>>());
        let failed = |error: String| Failure::new(FailureKind::Internal, error);
        let bytes = bytes.map_err(|error| failed(error.to_string()))?;
        crate::private::write(&self.path, &bytes).map_err(|error| failed(error.to_string()))?;
        *all = next;
        Ok(())
    }

    /// Takes the place of the one with the same address.
    pub fn add(&self, label: &str, url: &str, token: &str) -> Result<(), Failure> {
        let (label, url, token) = (label.trim(), url.trim(), token.trim());
        if !address(url) {
            return Err(Reason::BadEndpoint.into());
        }
        // A line of its own would become another header.
        if !token.bytes().all(|it| it.is_ascii_graphic()) {
            return Err(Reason::BadToken.into());
        }
        self.change(|all| {
            let known = all.iter().find(|it| it.source.url == url).map(|it| it.source.id.clone());
            let id = known.unwrap_or_else(|| new_id(url, all));
            let source = QuotaSource { id: id.clone(), label: label.into(), url: url.into(), read: None };
            let kept = Kept { source, token: token.into() };
            match all.iter_mut().find(|it| it.source.id == id) {
                Some(it) => *it = kept,
                None => all.push(kept),
            }
        })
    }

    pub fn remove(&self, id: &str) -> Result<(), Failure> {
        self.change(|all| all.retain(|it| it.source.id != id))
    }

    /// Asks all of them at once.
    pub async fn read(&self, now: Time) {
        let mut asking = tokio::task::JoinSet::new();
        for kept in self.kept() {
            asking.spawn(async move {
                let accounts = ask(&kept).await;
                let failed = accounts.is_none();
                (kept, QuotaReading { at: now, accounts: accounts.unwrap_or_default(), failed })
            });
        }
        for (asked, read) in asking.join_all().await {
            let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
            // It may have been changed or removed in the meantime.
            let same = |it: &&mut Kept| {
                it.source.id == asked.source.id
                    && it.source.url == asked.source.url
                    && it.token == asked.token
            };
            if let Some(it) = all.iter_mut().find(same) {
                it.source.read = Some(read);
            }
        }
    }
}

/// Nobody's name and password belong into an address.
fn address(url: &str) -> bool {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    let host = rest.and_then(|it| it.split(['/', '?', '#']).next());
    host.is_some_and(|it| !it.is_empty() && !it.contains('@')) && url.bytes().all(|it| it.is_ascii_graphic())
}

fn new_id(url: &str, all: &[Kept]) -> String {
    let host = web::origin(url).and_then(|it| it.split_once("://")).map_or(url, |it| it.1).to_lowercase();
    let fine = |it: char| it.is_ascii_alphanumeric() || it == '.' || it == '-';
    let host = host.replace(|it: char| !fine(it), "-");
    let taken = |id: &str| all.iter().any(|it| it.source.id == id);
    let more = (2..).map(|it| format!("{host}-{it}"));
    std::iter::once(host.clone()).chain(more).find(|it| !taken(it)).unwrap_or(host)
}

async fn ask(kept: &Kept) -> Option<Vec<QuotaAccount>> {
    let mut headers = vec![ACCEPT.to_owned()];
    if !kept.token.is_empty() {
        headers.push(format!("Authorization: Bearer {}", kept.token));
    }
    let asked = Asked { method: "GET", url: &kept.source.url, headers: &headers, body: None };
    let answer = web::send(asked).await.ok()?;
    let fine = (200..300).contains(&answer.status) && answer.text.len() <= MOST;
    fine.then(|| accounts(&serde_json::from_str(&answer.text).ok()?)).flatten()
}

/// `None` if it is something else than quotas.
fn accounts(said: &Value) -> Option<Vec<QuotaAccount>> {
    let words = |it: &Value| it.as_str().map(str::trim).filter(|it| !it.is_empty()).map(str::to_owned);
    let window = |it: &Value| {
        let used = it["usedPercent"].as_f64().filter(|it| it.is_finite())?;
        let resets = it["resetsAt"].as_str().and_then(|it| time(&it.replace("+00:00", "Z")));
        words(&it["id"])?;
        Some(QuotaWindow { name: words(&it["label"])?, used: (used / 100.0).clamp(0.0, 1.0), resets })
    };
    let account = |it: &Value| {
        words(&it["id"])?;
        let windows = it["windows"].as_array()?.iter().map(window).collect::<Option<_>>()?;
        Some(QuotaAccount { name: words(&it["label"])?, windows })
    };
    (said["version"] == 1).then(|| said["accounts"].as_array()?.iter().map(account).collect()).flatten()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    fn quota() -> Value {
        json!({ "version": 1, "accounts": [{ "id": "a", "label": "Team", "windows": [
            { "id": "d", "kind": "other", "label": "Daily", "usedPercent": 25, "resetsAt": "2026-12-22T01:00:00Z" },
            { "id": "m", "kind": "monthly", "label": "Monthly", "usedPercent": 140 },
        ] }] })
    }

    #[test]
    fn only_quotas_are_read() {
        let read = accounts(&quota()).unwrap();
        let used: Vec<_> = read[0].windows.iter().map(|it| (it.name.as_str(), it.used)).collect();
        assert_eq!((read[0].name.as_str(), used), ("Team", vec![("Daily", 0.25), ("Monthly", 1.0)]));
        assert!(read[0].windows[0].resets.is_some() && read[0].windows[1].resets.is_none());
        assert_eq!(accounts(&json!({ "version": 2, "accounts": [] })), None);
        assert_eq!(accounts(&json!({ "version": 1, "accounts": [{ "id": "a" }] })), None);
        assert_eq!(accounts(&json!([])), None);
    }

    #[test]
    fn an_address_names_a_server_and_nobody() {
        assert!(address("https://quota.example:8318/v1?x=1") && address("http://localhost"));
        for it in ["", "quota.example", "ftp://a", "https://", "https://me:secret@a.b/", "https://a.b/\nx"] {
            assert!(!address(it), "{it}");
        }
    }

    #[tokio::test]
    async fn a_source_is_kept_and_asked_with_its_token() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/quota", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let mut asked = Vec::new();
            for status in ["200 OK", "500 Oh"] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut said = vec![0; 4096];
                let length = stream.read(&mut said).await.unwrap();
                asked.push(String::from_utf8_lossy(&said[..length]).into_owned());
                let body = quota().to_string();
                let head =
                    format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close", body.len());
                stream.write_all(format!("{head}\r\n\r\n{body}").as_bytes()).await.unwrap();
            }
            asked
        });
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path().to_path_buf());
        std::fs::create_dir_all(profile.data()).unwrap();
        let quotas = Quotas::open(&profile);
        quotas.add("", &url, " abc ").unwrap();
        assert_eq!(quotas.add("", "nowhere", "").unwrap_err().reason, Some(Reason::BadEndpoint));
        assert_eq!(quotas.add("", &url, "a\nb").unwrap_err().reason, Some(Reason::BadToken));
        quotas.read(5).await;
        let read = quotas.all()[0].read.clone().unwrap();
        assert_eq!((read.at, read.failed, read.accounts.len()), (5, false, 1));

        // It is there after a start, and asked again.
        let quotas = Quotas::open(&profile);
        assert_eq!(quotas.all()[0].read, None);
        assert!(!serde_json::to_string(&quotas.all()).unwrap().contains("abc"));
        quotas.read(6).await;
        let read = quotas.all()[0].read.clone().unwrap();
        assert!(read.failed && read.accounts.is_empty());
        for it in server.await.unwrap() {
            assert!(it.starts_with("GET /quota ") && it.contains("Authorization: Bearer abc\r\n"), "{it}");
        }

        // The same address is the same source, another one of the same server is not.
        quotas.add("Mine", &url, "").unwrap();
        quotas.add("", &format!("{url}/2"), "").unwrap();
        let known: Vec<_> = quotas.all().into_iter().map(|it| it.id).collect();
        assert_eq!(known.len(), 2);
        assert_eq!(known[1], format!("{}-2", known[0]));
        quotas.remove(&known[0]).unwrap();
        assert_eq!(Quotas::open(&profile).all()[0].id, known[1]);
    }
}
