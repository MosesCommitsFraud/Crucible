//! Which sign-in belongs to a server.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::process::Command;

use crate::read::{list, text};
use crate::remote::{Remote, Way};
use crate::run::run;

#[derive(Clone, PartialEq, Eq)]
pub struct SignIn {
    /// Such as `https://codeberg.org`, without a slash at the end.
    pub base: String,
    pub who: Who,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Who {
    Token(String),
    Gt { program: PathBuf, user: String },
}

/// A sign-in that was just made should count soon, and one that runs out is made new in time.
const HOLDS: Duration = Duration::from_secs(60);

type Asked = HashMap<(String, String), (Instant, Option<SignIn>)>;

pub async fn sign_in(remote: &Remote) -> Option<SignIn> {
    static ASKED: OnceLock<Mutex<Asked>> = OnceLock::new();
    let asked = ASKED.get_or_init(Mutex::default);
    let place = (remote.host.clone(), remote.path.clone());
    let held = asked.lock().unwrap_or_else(PoisonError::into_inner).get(&place).cloned();
    if let Some((_, found)) = held.filter(|it| it.0.elapsed() < HOLDS) {
        return found;
    }
    let found = match of_fj(remote).await {
        Some(found) => Some(found),
        None => of_gt(remote).await,
    };
    asked.lock().unwrap_or_else(PoisonError::into_inner).insert(place, (Instant::now(), found.clone()));
    found
}

/// Some sign-in, whatever server it is for.
pub async fn any() -> Option<SignIn> {
    let first = stored().and_then(|it| it["hosts"].as_object()?.keys().next().cloned());
    if let Some(host) = first {
        let remote = Remote { host, path: String::new(), way: Way::Https };
        if let Some(found) = of_fj(&remote).await {
            return Some(found);
        }
    }
    let program = PathBuf::from("gt");
    let accounts = accounts(&program).await?;
    let (base, user) = first_of(list(&accounts).iter().collect())?;
    Some(SignIn { base, who: Who::Gt { program, user } })
}

/// Where `fj` keeps its sign-ins, now and before it moved.
fn stores() -> Vec<PathBuf> {
    let home = std::env::home_dir().unwrap_or_default();
    let names = ["forgejo-cli", "Cyborus"];
    if cfg!(windows) {
        let data =
            std::env::var_os("APPDATA").map_or_else(|| home.join("AppData").join("Roaming"), PathBuf::from);
        names.map(|it| data.join(it).join("forgejo-cli").join("data").join("keys.json")).into()
    } else if cfg!(target_os = "macos") {
        let data = home.join("Library").join("Application Support");
        names.map(|it| data.join(format!("{it}.forgejo-cli")).join("keys.json")).into()
    } else {
        let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|it| it.is_absolute());
        let data = data.unwrap_or_else(|| home.join(".local").join("share"));
        vec![data.join("forgejo-cli").join("keys.json")]
    }
}

fn stored() -> Option<Value> {
    let text = stores().iter().find_map(|it| std::fs::read_to_string(it).ok())?;
    serde_json::from_str(&text).ok()
}

/// The servers `fj` is signed in to.
pub fn hosts() -> Vec<String> {
    let keys = stored().unwrap_or_default();
    keys["hosts"].as_object().map(|it| it.keys().cloned().collect()).unwrap_or_default()
}

async fn of_fj(remote: &Remote) -> Option<SignIn> {
    let keys = stored()?;
    let (host, base) = in_store(&keys, remote)?;
    let token = |keys: &Value| keys["hosts"][&host]["token"].as_str().map(str::to_owned);
    let mut found = token(&keys)?;
    if keys["hosts"][&host]["type"] == "OAuth" {
        // It holds an hour, and any call of `fj` makes it new.
        let mut command = Command::new("fj");
        command.args(["--host", &base, "whoami"]);
        let _ = run(command, &std::env::home_dir().unwrap_or_else(std::env::temp_dir), "").await;
        found = stored().as_ref().and_then(token)?;
    }
    Some(SignIn { base, who: Who::Token(found) })
}

/// The name `fj` has for the server, and the address of the server.
fn in_store(keys: &Value, remote: &Remote) -> Option<(String, String)> {
    // The shell of a server may have a name of its own.
    let other = keys["aliases"][&remote.host].as_str();
    let known = keys["hosts"].as_object()?;
    let host = known.keys().find(|it| {
        let same = it.eq_ignore_ascii_case(&remote.host);
        let named = it.split(':').next().is_some_and(|it| it.eq_ignore_ascii_case(&remote.host));
        same || remote.way == Way::Shell && (named || other == Some(it))
    })?;
    let scheme = if remote.way == Way::Plain { "http" } else { "https" };
    Some((host.clone(), format!("{scheme}://{host}")))
}

async fn of_gt(remote: &Remote) -> Option<SignIn> {
    let program = PathBuf::from("gt");
    let (base, user) = among(&accounts(&program).await?, remote)?;
    Some(SignIn { base, who: Who::Gt { program, user } })
}

/// Those that `gt` knows.
async fn accounts(program: &Path) -> Option<Value> {
    let mut command = Command::new(program);
    command.args(["auth", "status", "--json", "host,user,active"]);
    let said = run(command, &std::env::temp_dir(), "").await.ok()?;
    serde_json::from_str(&said.out).ok()
}

/// The server and the account of the one that is used, or else of the first.
fn first_of(mut accounts: Vec<&Value>) -> Option<(String, String)> {
    accounts.sort_by_key(|it| it["active"] != true);
    let found = accounts.first()?;
    let base = text(&found["host"]).trim_end_matches('/').to_owned();
    (!base.is_empty()).then(|| (base, text(&found["user"])))
}

/// The server and the account that is used there.
fn among(accounts: &Value, remote: &Remote) -> Option<(String, String)> {
    let fits = |it: &&Value| {
        let Some((_, address)) = it["host"].as_str().and_then(|it| it.split_once("://")) else {
            return false;
        };
        let (host, mount) = address.trim_end_matches('/').split_once('/').unwrap_or((address, ""));
        let host = host.trim_end_matches('/');
        match remote.way {
            Way::Shell => host.split(':').next().is_some_and(|it| it.eq_ignore_ascii_case(&remote.host)),
            _ => {
                let below = mount.is_empty() || remote.path.starts_with(&format!("{mount}/"));
                host.eq_ignore_ascii_case(&remote.host) && below
            }
        }
    };
    first_of(list(accounts).iter().filter(fits).collect())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_server_is_found_in_what_fj_keeps() {
        let keys = json!({
            "hosts": { "codeberg.org": { "type": "Application", "token": "a" },
                       "git.work.org:3000": { "type": "OAuth", "token": "b" } },
            "aliases": { "ssh.work.org": "git.work.org:3000" },
        });
        let find = |address: &str| in_store(&keys, &Remote::read(address).unwrap()).map(|it| it.1);
        assert_eq!(find("git@codeberg.org:a/b.git").as_deref(), Some("https://codeberg.org"));
        assert_eq!(find("https://git.work.org:3000/a/b").as_deref(), Some("https://git.work.org:3000"));
        assert_eq!(find("http://git.work.org:3000/a/b").as_deref(), Some("http://git.work.org:3000"));
        assert_eq!(find("ssh://git@git.work.org:22/a/b").as_deref(), Some("https://git.work.org:3000"));
        assert_eq!(find("git@ssh.work.org:a/b").as_deref(), Some("https://git.work.org:3000"));
        assert_eq!(find("https://git.work.org/a/b"), None);
    }

    #[test]
    fn the_account_in_use_is_taken_from_gt() {
        let account =
            |host: &str, user: &str, active: bool| json!({ "host": host, "user": user, "active": active });
        let accounts = json!([
            account("https://gitea.com", "anna", false),
            account("https://gitea.com", "ben", true),
            account("https://work.org/git/", "cleo", true),
        ]);
        let find = |address: &str| among(&accounts, &Remote::read(address).unwrap());
        assert_eq!(find("git@gitea.com:a/b.git"), Some(("https://gitea.com".into(), "ben".into())));
        assert_eq!(find("https://work.org/git/a/b"), Some(("https://work.org/git".into(), "cleo".into())));
        assert_eq!(find("https://work.org/other/a"), None);
    }
}
