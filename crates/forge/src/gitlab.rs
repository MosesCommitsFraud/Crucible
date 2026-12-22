//! GitLab, through `glab`, which knows the sign-ins and passes requests on.

mod issues;
mod pulls;
mod releases;
mod runs;
mod suggest;

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crucible_proto::{Failure, Reason};
use serde_json::{Value, json};
use tokio::process::Command;

use crate::read::{failed, part};
use crate::remote::Remote;
use crate::run::{Said, Trouble, run};

/// More than anybody scrolls through. The rest is on the server.
const MOST: &str = "50";
/// As much as GitLab gives at once.
const ALL: &str = "per_page=100";

pub struct GitLab {
    program: PathBuf,
    folder: PathBuf,
    host: String,
    /// With its groups, such as `team/app/core`.
    pub(crate) project: String,
}

impl GitLab {
    pub fn new(folder: &Path, remote: &Remote) -> Self {
        Self::through("glab".into(), folder, remote)
    }

    /// Asks this program instead of `glab`.
    pub fn through(program: PathBuf, folder: &Path, remote: &Remote) -> Self {
        let (host, project) = (remote.host.clone(), remote.path.clone());
        Self { program, folder: folder.to_owned(), host, project }
    }

    /// The address of something in the project.
    pub(crate) fn at(&self, rest: &str) -> String {
        let project = format!("projects/{}", part(&self.project));
        if rest.is_empty() { project } else { format!("{project}/{rest}") }
    }

    async fn say(&self, method: &str, path: &str, body: Option<&Value>) -> Result<String, Failure> {
        let mut command = glab(&self.program, &self.host);
        command.args(["api", path, "--method", method]);
        if body.is_some() {
            // Not among the arguments, which every program can read.
            command.args(["--input", "-", "--header", "Content-Type: application/json"]);
        }
        let input = body.map(Value::to_string).unwrap_or_default();
        let said = run(command, &self.folder, &input).await.map_err(|trouble| match trouble {
            Trouble::Missing => Reason::NoGitlabProgram.into(),
            Trouble::Failed(said) => failed(said),
        })?;
        if said.fine { Ok(said.out) } else { Err(refusal(&said)) }
    }

    pub(crate) async fn ask(&self, path: &str) -> Result<Value, Failure> {
        read(&self.say("GET", path, None).await?)
    }

    pub(crate) async fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, Failure> {
        read(&self.say(method, path, Some(body)).await?)
    }

    /// Asks GraphQL, which says what went wrong in what it answers.
    async fn query(&self, query: &str, mut variables: Value) -> Result<Value, Failure> {
        variables["path"] = self.project.as_str().into();
        let asked = json!({ "query": query, "variables": variables });
        let mut said = self.send("POST", "graphql", &asked).await?;
        if let Some(error) = said["errors"][0]["message"].as_str() {
            return Err(failed(format!("GitLab: {error}")));
        }
        let mut data = said["data"].take();
        let refused = data.as_object().into_iter().flatten().find_map(|it| it.1["errors"][0].as_str());
        match refused {
            Some(refused) => Err(failed(format!("GitLab: {refused}"))),
            None => Ok(data["project"].take()),
        }
    }
}

/// These tokens are for the host `glab` asks when nobody names one.
const TOKENS: [&str; 3] = ["GITLAB_TOKEN", "GITLAB_ACCESS_TOKEN", "OAUTH_TOKEN"];

fn glab(program: &Path, host: &str) -> Command {
    static USUAL: OnceLock<String> = OnceLock::new();
    let usual = USUAL.get_or_init(|| std::env::var("GITLAB_HOST").unwrap_or_else(|_| "gitlab.com".into()));
    let mut command = Command::new(program);
    // It must never wait for an answer nobody gives.
    command.env("GITLAB_HOST", host).env("NO_PROMPT", "1").env("GLAB_CHECK_UPDATE", "false");
    if !usual.trim_start_matches("https://").eq_ignore_ascii_case(host) {
        // Any other host would get them too.
        command.envs(TOKENS.map(|it| (it, "")));
    }
    command
}

/// Whether `glab` has a sign-in for this host, whatever the host is called.
pub async fn signed_in(host: &str) -> bool {
    let mut command = glab(Path::new("glab"), host);
    command.args(["auth", "status", "--hostname", host]);
    // With a sign-in that has run out the host is known too, and what is asked next says what to do.
    let known = |it: Said| it.fine || (it.error + &it.out).contains(&format!("{host}: API call failed"));
    run(command, &std::env::temp_dir(), "").await.is_ok_and(known)
}

fn read(said: &str) -> Result<Value, Failure> {
    if said.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(said).map_err(|error| failed(format!("glab: {error}")))
}

/// GitLab says why in what it answers, `glab` often only that it failed.
fn refusal(said: &Said) -> Failure {
    let error = said.error.trim();
    if ["glab auth login", "invalid_grant", "(HTTP 401)"].iter().any(|it| error.contains(it)) {
        return Reason::NoGitlabLogin.into();
    }
    let answer: Value = serde_json::from_str(&said.out).unwrap_or_default();
    let why = ["message", "error_description", "error"].into_iter().find_map(|name| match &answer[name] {
        Value::Null => None,
        Value::String(it) => Some(it.clone()),
        Value::Array(all) => Some(
            all.iter()
                .map(|it| it.as_str().map_or_else(|| it.to_string(), str::to_owned))
                .collect::<Vec<_>>()
                .join(" "),
        ),
        it => Some(it.to_string()),
    });
    failed(format!("GitLab: {}", why.unwrap_or_else(|| error.to_owned())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_says_what_to_do_or_why() {
        let why =
            |out: &str, error: &str| refusal(&Said { fine: false, out: out.into(), error: error.into() });
        let login = why("", "could not be authenticated: run `glab auth login`");
        assert_eq!(login.reason, Some(Reason::NoGitlabLogin));
        assert_eq!(
            why("{\"message\":\"401 Unauthorized\"}", "glab: 401 (HTTP 401)").reason,
            Some(Reason::NoGitlabLogin)
        );
        let message = |out: &str| why(out, "glab: failed (HTTP 400)").message;
        assert_eq!(
            message("{\"message\":[\"Another open merge request exists\"]}"),
            "GitLab: Another open merge request exists"
        );
        assert_eq!(message("{\"message\":\"405 Method Not Allowed\"}"), "GitLab: 405 Method Not Allowed");
        assert_eq!(message("<html>"), "GitLab: glab: failed (HTTP 400)");
    }
}
