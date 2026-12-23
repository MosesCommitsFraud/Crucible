//! Finding Codex and asking it for its version, login, models and limits. Nothing here opens a project.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use crucible_agent::Environment;
use crucible_agent::process::{self, ask};
use crucible_proto::{Limit, LimitReset, Model, ResetCredits};
use serde_json::{Value, json};

use crate::protocol::{self, ACCOUNT, LIMITS, MODELS, RESET};
use crate::translate::{read_credits, read_limits};

/// The list of models may come from the network.
const PATIENCE: Duration = Duration::from_secs(30);
/// Somebody waits for this one.
const SHORT: Duration = Duration::from_secs(20);

pub fn find() -> Option<PathBuf> {
    process::find("codex")
}

/// The folders it was asked about trust for. The rest of the file is nobody's business here.
pub fn projects(settings: &str) -> Vec<PathBuf> {
    let settings: toml::Table = settings.parse().unwrap_or_default();
    let projects = settings.get("projects").and_then(|it| it.as_table());
    projects.into_iter().flat_map(|it| it.keys()).map(PathBuf::from).collect()
}

#[derive(Default)]
pub struct Found {
    pub version: Option<String>,
    pub problem: Option<String>,
    /// See [`Account::who`](crucible_proto::Account::who).
    pub who: Option<u64>,
    /// See [`Account::plan`](crucible_proto::Account::plan).
    pub plan: Option<String>,
    /// Whose login it is, for the user to see.
    pub email: Option<String>,
    pub models: Vec<Model>,
    pub efforts: Vec<String>,
    /// How much of the subscription is used. Empty for older versions and accounts with an API key.
    pub limits: Vec<Limit>,
    /// `None` where it did not say.
    pub resets: Option<ResetCredits>,
}

pub fn inspect(program: &Path, environment: &Environment) -> Found {
    let Some(version) = ask(program, &["--version"], environment) else {
        return Found { problem: Some("Codex does not start".into()), ..Found::default() };
    };
    let asked = [
        protocol::request(ACCOUNT, "account/read", &json!({})),
        // Older versions do not know the credits and say nothing of them.
        protocol::read_limits_and_credits(),
    ];
    let answers =
        question(program, environment, &asked, &[MODELS, ACCOUNT, LIMITS], PATIENCE).unwrap_or_default();
    let none = Value::Null;
    let result = |id| answers.get(&id).map_or(&none, |it| &it["result"]);
    let (models, login) = (result(MODELS), result(ACCOUNT));
    let signed_out = login["requiresOpenaiAuth"] == true && login["account"].is_null();
    let mut limits = Vec::new();
    read_limits(result(LIMITS), &mut limits);
    Found {
        version: version.split_whitespace().last().map(str::to_owned),
        problem: signed_out.then(|| "Codex is not signed in".into()),
        who: process::who(login["account"]["email"].as_str(), login["account"]["planType"].as_str()),
        plan: plan(&login["account"]).map(str::to_owned),
        email: login["account"]["email"].as_str().map(str::to_owned),
        models: protocol::models(models),
        efforts: protocol::efforts(models),
        limits,
        resets: read_credits(result(LIMITS)),
    }
}

/// Uses up a credit that starts the limits over. `None` if it does not say what came of that: it may be used up
/// even after an error.
pub fn reset(program: &Path, environment: &Environment, key: &str) -> Option<LimitReset> {
    let asked = [protocol::use_credit(key)];
    let answers = question(program, environment, &asked, &[RESET], SHORT).ok()?;
    protocol::used_credit(&answers.get(&RESET)?["result"])
}

/// What a login or its subscription is called where it is sold.
fn plan(account: &Value) -> Option<&'static str> {
    match account["type"].as_str()? {
        "apiKey" => return Some("OpenAI API Key"),
        "amazonBedrock" => return Some("Amazon Bedrock"),
        "chatgpt" => {}
        _ => return None,
    }
    Some(match account["planType"].as_str()? {
        "free" => "ChatGPT Free Subscription",
        "go" => "ChatGPT Go Subscription",
        "plus" => "ChatGPT Plus Subscription",
        "pro" => "ChatGPT Pro 200 Subscription",
        "prolite" => "ChatGPT Pro 100 Subscription",
        "promax" => "ChatGPT Pro 500 Subscription",
        "self_serve_business_prolite" => "ChatGPT Business Premium Subscription",
        "team" | "business" | "self_serve_business_usage_based" => "ChatGPT Business Subscription",
        "ent26" | "enterprise" | "enterprise_cbp_automation" | "enterprise_cbp_usage_based" => {
            "ChatGPT Enterprise Subscription"
        }
        "edu" | "edu_plus" | "edu_pro" => "ChatGPT Edu Subscription",
        _ => "ChatGPT Subscription",
    })
}

/// Asks a short-lived server, which says its models anyway, until it answered all of `wanted`. It answers every
/// request, if only with an error.
fn question(
    program: &Path,
    environment: &Environment,
    more: &[String],
    wanted: &[u64],
    patience: Duration,
) -> std::io::Result<HashMap<u64, Value>> {
    let mut command = Command::new(program);
    command.arg("app-server").current_dir(std::env::temp_dir()).envs(environment.clone());
    process::quiet(&mut command);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
    let (sender, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let lines = BufReader::new(stdout?).lines().map_while(Result::ok);
        lines.map(|line| sender.send(line)).take_while(Result::is_ok).for_each(drop);
        Some(())
    });
    let mut answers = HashMap::new();
    if let Some(mut stdin) = stdin {
        let mut asked = protocol::greeting();
        asked.extend_from_slice(more);
        // If it does not listen, it does not answer either.
        let _ = stdin.write_all(asked.concat().as_bytes()).and_then(|()| stdin.flush());
        while !wanted.iter().all(|it| answers.contains_key(it)) {
            let Ok(line) = lines.recv_timeout(patience) else { break };
            let Ok(line) = serde_json::from_str::<Value>(&line) else { continue };
            if let (Some(id), true) = (line["id"].as_u64(), line["method"].is_null()) {
                answers.insert(id, line);
            }
        }
    }
    child.kill()?;
    child.wait()?;
    Ok(answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_folders_are_taken_from_the_settings() {
        let settings =
            "model = 'x'\n[projects.\"/code/a\"]\ntrust_level = \"trusted\"\n[projects.\"/code/b\"]\n";
        assert_eq!(projects(settings), ["/code/a", "/code/b"].map(PathBuf::from));
        assert!(projects("not = TOML").is_empty());
        assert!(projects("").is_empty());
    }
}
