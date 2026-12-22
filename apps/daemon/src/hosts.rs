//! The servers that source control goes to: which program speaks with each and who is signed in there, and as whom
//! `gh` asks.

use std::collections::{BTreeMap, HashMap};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};

use crucible_proto::{
    Failure, FailureKind, HostAccount, HostChoice, HostKind, HostSeen, HostSign, Reason, Service, ServiceKey,
    SignedIn, account_on,
};
use serde_json::Value;
use tokio::process::Command;

/// `az` takes seconds to start. One that takes longer than this is of no use.
const PATIENCE: Duration = Duration::from_secs(10);
/// Where `gh` goes if nothing else is said.
const GITHUB: &str = "github.com";
/// How long a token that `gh` handed out is used without asking again.
const HOLDS: Duration = Duration::from_secs(300);

type Known = Vec<(&'static str, String)>;
type Choices = BTreeMap<String, HostChoice>;

static CHOICES: RwLock<Choices> = RwLock::new(BTreeMap::new());

/// From now on this is what the user chose.
pub fn choose(choices: &Choices) {
    choices.clone_into(&mut CHOICES.write().unwrap_or_else(PoisonError::into_inner));
}

fn choices() -> Choices {
    CHOICES.read().unwrap_or_else(PoisonError::into_inner).clone()
}

struct Said {
    fine: bool,
    out: String,
    error: String,
}

async fn ask(program: &str, arguments: &[&str], known: &[(&str, String)]) -> Option<Said> {
    // On Windows it is a script, which is only found by its whole name.
    let program = if cfg!(windows) && program == "az" { "az.cmd" } else { program };
    let mut command = Command::new(program);
    command
        .args(arguments)
        // A folder with a repository would have a say in the answer.
        .current_dir(std::env::temp_dir())
        .envs(known.iter().map(|(name, value)| (name, value)))
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(PATIENCE, command.output()).await.ok()?.ok()?;
    let read = |it: &[u8]| String::from_utf8_lossy(it).trim().to_owned();
    Some(Said { fine: output.status.success(), out: read(&output.stdout), error: read(&output.stderr) })
}

/// What a program says about itself. Another program is called `gt` too, and it does not know `version`. `az` looks
/// for updates on `--version`.
async fn version(program: &str) -> Option<String> {
    let how: &[&str] = match program {
        "fj" | "gt" => &["version"],
        "az" => &["version", "--output", "tsv"],
        _ => &["--version"],
    };
    let said = ask(program, how, &[]).await.filter(|it| it.fine)?;
    named(program, &said.out)
}

/// The first line. `az` gives only numbers, its own first.
fn named(program: &str, said: &str) -> Option<String> {
    let line = said.lines().next().map(str::trim).filter(|it| !it.is_empty())?;
    Some(match program {
        "az" => format!("azure-cli {}", line.split_whitespace().next()?),
        _ => line.to_owned(),
    })
}

/// The version of Git, and what there is of each kind of server.
pub async fn all(services: Vec<SignedIn>) -> (Option<String>, Vec<HostSeen>) {
    let tokens: Vec<String> =
        services.iter().filter(|it| it.service == Service::Github).map(|it| it.site.clone()).collect();
    let (git, github, gitlab, forgejo, azure) =
        tokio::join!(version("git"), github(&tokens), gitlab(), forgejo(), azure());
    (git, vec![github, gitlab, forgejo, bitbucket(&services), azure])
}

fn seen(kind: HostKind, program: &str, version: Option<String>, sign: HostSign) -> HostSeen {
    HostSeen { kind, program: program.into(), version, sign, accounts: Vec::new() }
}

async fn github(tokens: &[String]) -> HostSeen {
    let program = "gh";
    let Some(version) = version(program).await else {
        return seen(HostKind::Github, program, None, HostSign::Out);
    };
    let choices = choices();
    let off = |host: &str| choices.get(host).is_some_and(|it| it.off);
    let said = ask(program, &["auth", "status", "--json", "hosts"], &[]).await;
    let found = said.as_ref().and_then(|it| accounts(&it.out));
    let sign = if let Some(host) = tokens.iter().find(|it| !off(it)) {
        whose(host).await
    } else if let Some(all) = &found {
        signed(all, &choices)
    } else {
        // One that is older cannot say who.
        match ask(program, &["auth", "status"], &[]).await {
            Some(said) if said.fine => HostSign::In { account: String::new(), host: GITHUB.into() },
            Some(_) => HostSign::Out,
            None => HostSign::Unknown { said: String::new() },
        }
    };
    HostSeen { accounts: found.unwrap_or_default(), ..seen(HostKind::Github, program, Some(version), sign) }
}

/// Whose the token is that the user gave Crucible for the server.
async fn whose(host: &str) -> HostSign {
    let Ok(known) = known(host, "").await else { return HostSign::Out };
    match ask("gh", &["api", "--hostname", host, "user", "--jq", ".login"], &known).await {
        Some(said) if said.fine => HostSign::In { account: said.out, host: host.into() },
        Some(said) => HostSign::Unknown { said: said.error.lines().next().unwrap_or_default().into() },
        None => HostSign::Unknown { said: String::new() },
    }
}

/// Asks the server whose token it is.
pub async fn owner(key: &ServiceKey) -> Result<String, Failure> {
    if version("gh").await.is_none() {
        return Err(Reason::NoForgeProgram.into());
    }
    let known = with(&key.site, key.token.clone());
    match ask("gh", &["api", "--hostname", &key.site, "user", "--jq", ".login"], &known).await {
        Some(said) if said.fine => Ok(said.out),
        Some(said) if said.error.contains("HTTP 401") => Err(Reason::BadToken.into()),
        Some(said) => Err(Failure::new(FailureKind::Internal, format!("gh: {}", said.error))),
        None => Err(Failure::new(FailureKind::Internal, "gh did not answer")),
    }
}

/// The server everybody has first, then the others.
fn signed(all: &[HostAccount], choices: &Choices) -> HostSign {
    let mut hosts: Vec<&str> = all.iter().map(|it| it.host.as_str()).collect();
    hosts.sort_by_key(|it| (*it != GITHUB, *it));
    match hosts.into_iter().find_map(|it| account_on(it, all, choices)) {
        Some(it) => HostSign::In { account: it.name.clone(), host: it.host.clone() },
        None if all.iter().any(|it| it.works) => HostSign::Off,
        None => HostSign::Out,
    }
}

fn accounts(said: &str) -> Option<Vec<HostAccount>> {
    let said: Value = serde_json::from_str(said).ok()?;
    let text = |it: &Value| it.as_str().unwrap_or_default().trim().to_owned();
    let variable = |it: String| {
        let of_system = ["GH_", "GITHUB_"].iter().any(|start| it.starts_with(start));
        if of_system && it.ends_with("TOKEN") { it } else { String::new() }
    };
    let all = said["hosts"].as_object()?.values().filter_map(Value::as_array).flatten();
    let all = all.map(|it| HostAccount {
        host: text(&it["host"]).to_lowercase(),
        name: text(&it["login"]),
        works: it["state"] == "success",
        active: it["active"] == true,
        said: text(&it["error"]),
        variable: variable(text(&it["tokenSource"])),
    });
    Some(all.filter(|it| !it.host.is_empty() && !it.name.is_empty()).collect())
}

async fn gitlab() -> HostSeen {
    let program = "glab";
    let Some(version) = version(program).await else {
        return seen(HostKind::Gitlab, program, None, HostSign::Out);
    };
    let mut said = ask(program, &["auth", "status", "--all"], &[]).await;
    // One that is older always tells of all of them.
    if said.as_ref().is_some_and(|it| it.error.contains("unknown flag")) {
        said = ask(program, &["auth", "status"], &[]).await;
    }
    let sign = match said {
        None => HostSign::Unknown { said: String::new() },
        Some(said) => {
            let found = logged_in(&format!("{}\n{}", said.out, said.error));
            found.map_or(HostSign::Out, |(host, account)| HostSign::In { account, host })
        }
    };
    seen(HostKind::Gitlab, program, Some(version), sign)
}

/// The first in `✓ Logged in to gitlab.com as anna (keyring)`.
fn logged_in(said: &str) -> Option<(String, String)> {
    said.lines().find_map(|line| {
        let (host, rest) = line.split_once("Logged in to ")?.1.split_once(" as ")?;
        let account = rest.split([' ', '(']).next().filter(|it| !it.is_empty())?;
        Some((host.trim().to_owned(), account.to_owned()))
    })
}

/// `fj` goes first, as it does for a project.
async fn forgejo() -> HostSeen {
    let (fj, gt) = tokio::join!(version("fj"), version("gt"));
    let hosts = crucible_forge::forgejo_hosts();
    if let (Some(version), Some(host)) = (&fj, hosts.first()) {
        let said = ask("fj", &["--host", &format!("https://{host}"), "whoami"], &[]).await;
        let sign = match said {
            Some(said) if said.fine => HostSign::In { account: signed_in_as(&said.out), host: host.clone() },
            Some(said) if said.error.contains("error sending request for url") => {
                HostSign::Unknown { said: host.clone() }
            }
            Some(_) => HostSign::Out,
            None => HostSign::Unknown { said: String::new() },
        };
        return seen(HostKind::Forgejo, "fj", Some(version.clone()), sign);
    }
    let Some(version) = gt else { return seen(HostKind::Forgejo, "fj", fj, HostSign::Out) };
    let said = ask("gt", &["auth", "status", "--json", "host,user,active"], &[]).await;
    let sign = match said.map(|it| serde_json::from_str::<Value>(&it.out)) {
        None => HostSign::Unknown { said: String::new() },
        Some(said) => said.ok().as_ref().and_then(of_gt).unwrap_or(HostSign::Out),
    };
    seen(HostKind::Forgejo, "gt", Some(version), sign)
}

/// `currently signed in to anna@codeberg.org`.
fn signed_in_as(said: &str) -> String {
    let word = said.split_whitespace().find(|it| it.contains('@')).unwrap_or_default();
    word.split('@').next().unwrap_or_default().to_owned()
}

fn of_gt(said: &Value) -> Option<HostSign> {
    let all = said.as_array()?;
    let one = all.iter().find(|it| it["active"] == true).or_else(|| all.first())?;
    let host = one["host"].as_str()?;
    let host = host.split_once("://").map_or(host, |it| it.1).trim_end_matches('/');
    Some(HostSign::In { account: one["user"].as_str()?.to_owned(), host: host.to_owned() })
}

fn bitbucket(services: &[SignedIn]) -> HostSeen {
    let ours = services.iter().find(|it| it.service == Service::Bitbucket);
    let sign = ours.map(|it| HostSign::In { account: it.name.clone(), host: "bitbucket.org".into() });
    seen(HostKind::Bitbucket, "", None, sign.unwrap_or(HostSign::Out))
}

async fn azure() -> HostSeen {
    let program = "az";
    let Some(version) = version(program).await else {
        return seen(HostKind::Azure, program, None, HostSign::Out);
    };
    let said = ask(program, &["account", "show", "--query", "user.name", "--output", "tsv"], &[]).await;
    let sign = match said {
        Some(said) if said.fine && !said.out.is_empty() => {
            HostSign::In { account: said.out, host: "dev.azure.com".into() }
        }
        Some(_) => HostSign::Out,
        None => HostSign::Unknown { said: String::new() },
    };
    seen(HostKind::Azure, program, Some(version), sign)
}

/// What `gh` has to know to ask the server for `owner/name` as the user wants it. Nothing where they want nothing of
/// their own.
pub async fn known(host: &str, path: &str) -> Result<Known, Failure> {
    let choice = choices().remove(host).unwrap_or_default();
    if choice.off {
        return Err(Reason::HostOff.into());
    }
    let token = match crucible_forge::token(host) {
        Some(token) => Some(token),
        None if of_system(host) => None,
        None => {
            let mut token = None;
            for account in choice.accounts_for(path) {
                token = handed_out(host, account).await;
                if token.is_some() {
                    break;
                }
            }
            token
        }
    };
    Ok(token.map(|it| with(host, it)).unwrap_or_default())
}

/// `gh` takes a token from a variable, and it is another one for servers that are not run by GitHub.
fn with(host: &str, token: String) -> Known {
    if on_githubs_own(host) {
        vec![("GH_TOKEN", token)]
    } else {
        vec![("GH_ENTERPRISE_TOKEN", token), ("GH_HOST", host.to_owned())]
    }
}

/// Whether nothing was set for any server, so that it does not matter which one is asked.
pub fn nothing_set() -> bool {
    CHOICES.read().unwrap_or_else(PoisonError::into_inner).is_empty() && !crucible_forge::any_token()
}

fn on_githubs_own(host: &str) -> bool {
    host == GITHUB || host.ends_with(".ghe.com")
}

/// Whether a token of the system goes before what the user chose.
fn of_system(host: &str) -> bool {
    let names: &[&str] = if on_githubs_own(host) {
        &["GH_TOKEN", "GITHUB_TOKEN"]
    } else {
        &["GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"]
    };
    names.iter().any(|it| std::env::var_os(it).is_some_and(|it| !it.is_empty()))
}

/// The token of an account `gh` is signed in with. `None` if it is signed out by now.
async fn handed_out(host: &str, account: &str) -> Option<String> {
    type Held = HashMap<(String, String), (Instant, String)>;
    static HELD: OnceLock<Mutex<Held>> = OnceLock::new();
    let held = || HELD.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner);
    let place = (host.to_owned(), account.to_owned());
    let there = held().get(&place).filter(|it| it.0.elapsed() < HOLDS).map(|it| it.1.clone());
    if there.is_some() {
        return there;
    }
    let said = ask("gh", &["auth", "token", "--hostname", host, "--user", account], &[]).await?;
    let token = Some(said.out).filter(|it| said.fine && !it.is_empty())?;
    held().insert(place, (Instant::now(), token.clone()));
    Some(token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_says_its_version_in_its_first_line() {
        let gh = "gh version 2.60.1 (2026-10-25)\nhttps://example.org";
        assert_eq!(named("gh", gh).as_deref(), Some("gh version 2.60.1 (2026-10-25)"));
        assert_eq!(named("az", "2.67.0\t2.67.0\t1.1.0").as_deref(), Some("azure-cli 2.67.0"));
        assert_eq!(named("git", ""), None);
    }

    #[tokio::test]
    async fn gh_asks_as_the_user_wants_it() {
        assert_eq!(known("other.org", "a/b").await.unwrap(), []);
        choose(&Choices::from([("off.org".to_owned(), HostChoice { off: true, ..HostChoice::default() })]));
        assert_eq!(known("off.org", "a/b").await.unwrap_err().reason, Some(Reason::HostOff));
        choose(&Choices::new());
        assert_eq!(with("work.ghe.com", "t".into()), [("GH_TOKEN", "t".to_owned())]);
        let own = [("GH_ENTERPRISE_TOKEN", "t".to_owned()), ("GH_HOST", "git.work.org".to_owned())];
        assert_eq!(with("git.work.org", "t".into()), own);
    }

    #[test]
    fn everyone_who_is_signed_in_with_gh_is_found() {
        let said = r#"{"hosts":{"github.com":[
            {"state":"success","active":true,"host":"github.com","login":"anna","tokenSource":"keyring"},
            {"state":"error","error":"HTTP 401","active":false,"host":"github.com","login":"ben","tokenSource":"keyring"},
            {"state":"success","active":false,"host":"github.com","login":"robot","tokenSource":"GH_TOKEN"}],
            "work.ghe.com":[{"state":"success","active":true,"host":"work.ghe.com","login":"anna-w"}]}}"#;
        let all = accounts(said).unwrap();
        assert_eq!(all.len(), 4);
        assert_eq!((all[1].works, all[1].said.as_str()), (false, "HTTP 401"));
        assert_eq!((all[0].variable.as_str(), all[2].variable.as_str()), ("", "GH_TOKEN"));
        assert!(accounts("unknown flag: --json").is_none());

        let off = |host: &str| (host.to_owned(), HostChoice { off: true, ..HostChoice::default() });
        let who = |choices: &Choices| signed(&all, choices);
        let on = |account: &str, host: &str| HostSign::In { account: account.into(), host: host.into() };
        assert_eq!(who(&Choices::new()), on("robot", "github.com"));
        assert_eq!(who(&Choices::from([off("github.com")])), on("anna-w", "work.ghe.com"));
        assert_eq!(who(&Choices::from([off("github.com"), off("work.ghe.com")])), HostSign::Off);
        assert_eq!(signed(&[], &Choices::new()), HostSign::Out);
    }

    #[test]
    fn the_other_programs_say_who_is_signed_in() {
        let glab = "gitlab.com\n  ✓ Logged in to gitlab.com as anna (/data/glab-cli/config.yml)\n";
        assert_eq!(logged_in(glab), Some(("gitlab.com".into(), "anna".into())));
        assert_eq!(logged_in("x gitlab.com: API call failed"), None);
        assert_eq!(signed_in_as("currently signed in to anna@codeberg.org"), "anna");
        let gt = serde_json::json!([
            { "host": "https://gitea.com", "user": "ben", "active": false },
            { "host": "https://git.work.org/", "user": "anna", "active": true },
        ]);
        let anna = HostSign::In { account: "anna".into(), host: "git.work.org".into() };
        assert_eq!(of_gt(&gt), Some(anna));
    }
}
