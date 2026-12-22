//! Servers that say what is left of quotas, which the user added. Their tokens stay here: a window only learns the
//! address.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use crucible_agent::history::time;
use crucible_client::Profile;
use crucible_forge::web::{self, Asked};
use crucible_proto::{
    Failure, FailureKind, QuotaAccount, QuotaReading, QuotaSource, QuotaWindow, Reason, SecretReference, Time,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::secrets::Secrets;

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
    secrets: Secrets,
}

impl Quotas {
    pub fn open(profile: &Profile, secrets: &Secrets) -> Self {
        let path = profile.data().join(FILE);
        let read = crate::private::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok());
        Self { path, all: Mutex::new(read.unwrap_or_default()), secrets: secrets.clone() }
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
    pub async fn add(
        &self,
        label: &str,
        url: &str,
        token: &str,
        from: Option<SecretReference>,
    ) -> Result<(), Failure> {
        let (label, url) = (label.trim(), url.trim());
        if !address(url) {
            return Err(Reason::BadEndpoint.into());
        }
        let read = match &from {
            Some(from) => self.secrets.check(from).await?,
            None => token.to_owned(),
        };
        let token = read.trim();
        // A line of its own would become another header.
        if !token.bytes().all(|it| it.is_ascii_graphic()) {
            return Err(Reason::BadToken.into());
        }
        // What is read from somewhere is not written down here.
        let token = if from.is_some() { "" } else { token };
        self.change(|all| {
            let known = all.iter().find(|it| it.source.url == url).map(|it| it.source.id.clone());
            let id = known.unwrap_or_else(|| new_id(url, all));
            let (label, url) = (label.into(), url.into());
            let source = QuotaSource { id: id.clone(), label, url, token_from: from, read: None };
            let kept = Kept { source, token: token.into() };
            match all.iter_mut().find(|it| it.source.id == id) {
                Some(it) => *it = kept,
                None => all.push(kept),
            }
        })
    }

    /// Those whose token was read from there are asked without one, as if it was never set.
    pub fn forget_secrets(&self, store: &str) -> Result<(), Failure> {
        let reads = |it: &Kept| it.source.token_from.as_ref().is_some_and(|it| it.store == store);
        if !self.kept().iter().any(reads) {
            return Ok(());
        }
        self.change(|all| all.iter_mut().filter(|it| reads(it)).for_each(|it| it.source.token_from = None))
    }

    pub fn remove(&self, id: &str) -> Result<(), Failure> {
        self.change(|all| all.retain(|it| it.source.id != id))
    }

    /// Asks all of them at once.
    pub async fn read(&self, now: Time) {
        let mut asking = tokio::task::JoinSet::new();
        for kept in self.kept() {
            let secrets = self.secrets.clone();
            asking.spawn(async move {
                let accounts = match &kept.source.token_from {
                    None => ask(&kept.source.url, &kept.token).await,
                    Some(from) => match secrets.get(from).await {
                        Ok(token) => ask(&kept.source.url, token.trim()).await,
                        Err(_) => None,
                    },
                };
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
                    && it.source.token_from == asked.source.token_from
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

async fn ask(url: &str, token: &str) -> Option<Vec<QuotaAccount>> {
    let mut headers = vec![ACCEPT.to_owned()];
    if !token.is_empty() {
        headers.push(format!("Authorization: Bearer {token}"));
    }
    let asked = Asked { method: "GET", url, headers: &headers, body: None };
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
            for status in ["200 OK", "500 Oh", "200 OK"] {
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
        let (secrets, _) = crate::secrets::tests::stand_in(dir.path());
        let quotas = Quotas::open(&profile, &secrets);
        quotas.add("", &url, " abc ", None).await.unwrap();
        assert_eq!(quotas.add("", "nowhere", "", None).await.unwrap_err().reason, Some(Reason::BadEndpoint));
        assert_eq!(quotas.add("", &url, "a\nb", None).await.unwrap_err().reason, Some(Reason::BadToken));
        quotas.read(5).await;
        let read = quotas.all()[0].read.clone().unwrap();
        assert_eq!((read.at, read.failed, read.accounts.len()), (5, false, 1));

        // It is there after a start, and asked again.
        let quotas = Quotas::open(&profile, &secrets);
        assert_eq!(quotas.all()[0].read, None);
        assert!(!serde_json::to_string(&quotas.all()).unwrap().contains("abc"));
        quotas.read(6).await;
        let read = quotas.all()[0].read.clone().unwrap();
        assert!(read.failed && read.accounts.is_empty());

        // The token can be read from a password manager, and is written down nowhere then.
        let from = |path: &str| Some(crate::secrets::tests::at(path));
        assert_eq!(quotas.add("", &url, "", from("gone")).await.unwrap_err().reason, Some(Reason::NoSecret));
        quotas.add("", &url, "", from("key")).await.unwrap();
        quotas.read(7).await;
        assert!(!quotas.all()[0].read.as_ref().unwrap().failed);
        assert!(!std::fs::read_to_string(profile.data().join(FILE)).unwrap().contains("s3cret"));
        quotas.forget_secrets("work").unwrap();
        assert_eq!(quotas.all()[0].token_from, None);
        for (it, token) in server.await.unwrap().into_iter().zip(["abc", "abc", "s3cret"]) {
            let sent = format!("Authorization: Bearer {token}\r\n");
            assert!(it.starts_with("GET /quota ") && it.contains(&sent), "{it}");
        }

        // The same address is the same source, another one of the same server is not.
        quotas.add("Mine", &url, "", None).await.unwrap();
        quotas.add("", &format!("{url}/2"), "", None).await.unwrap();
        let known: Vec<_> = quotas.all().into_iter().map(|it| it.id).collect();
        assert_eq!(known.len(), 2);
        assert_eq!(known[1], format!("{}-2", known[0]));
        quotas.remove(&known[0]).unwrap();
        assert_eq!(Quotas::open(&profile, &secrets).all()[0].id, known[1]);
    }
}
