//! Forgejo and Gitea, which answer the same way. The sign-in is that of `fj` or of `gt`: `fj` cannot pass requests on,
//! so its token is used as it does itself, `gt` can.

mod issues;
mod pulls;
mod releases;
mod runs;
mod sign_in;
mod suggest;

use std::path::{Path, PathBuf};

use crucible_proto::{Failure, Reason};
use serde_json::Value;
use tokio::process::Command;

use crate::read::{failed, part};
use crate::remote::Remote;
use crate::run::{Trouble, run};
use crate::web::{self, Answer, Asked};
pub use sign_in::{SignIn, Who, any, hosts, sign_in};

/// More than anybody scrolls through, and as much as most servers give at once.
const MOST: &str = "limit=50";

#[derive(Clone)]
pub struct Forgejo {
    folder: PathBuf,
    /// Without it only the server is known.
    sign_in: Option<SignIn>,
    host: String,
    /// `owner/name`.
    pub(crate) project: String,
}

impl Forgejo {
    pub fn new(folder: &Path, remote: &Remote, sign_in: Option<SignIn>) -> Self {
        let mut project = remote.path.as_str();
        // The server may be below another page, as in `https://work.org/git/owner/name`.
        if let Some(mount) = sign_in.as_ref().and_then(|it| it.base.splitn(4, '/').nth(3)) {
            project = project.strip_prefix(mount).map_or(project, |it| it.trim_start_matches('/'));
        }
        Self { folder: folder.to_owned(), sign_in, host: remote.host.clone(), project: project.to_owned() }
    }

    /// The address of something in the project.
    pub(crate) fn at(&self, rest: &str) -> String {
        let project = self.project.split('/').map(part).collect::<Vec<_>>().join("/");
        if rest.is_empty() { format!("repos/{project}") } else { format!("repos/{project}/{rest}") }
    }

    /// Pull requests are issues too.
    fn issue_at(&self, number: u64, rest: &str) -> String {
        self.at(&format!("issues/{number}{rest}"))
    }

    async fn answer(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Answer, Failure> {
        let sign_in = self.sign_in.as_ref().ok_or(Reason::NoForgejoLogin)?;
        let url = format!("{}/api/v1/{path}", sign_in.base);
        let body = body.map(Value::to_string);
        let answer = match &sign_in.who {
            Who::Token(token) => {
                let headers = [format!("Authorization: token {token}")];
                web::send(Asked { method, url: &url, headers: &headers, body: body.as_deref() }).await
            }
            Who::Gt { program, user } => {
                let mut command = Command::new(program);
                command.args(["api", "--include", "--host", &sign_in.base]);
                if !user.is_empty() {
                    command.args(["--user", user]);
                }
                command.args(["--method", method]);
                if body.is_some() {
                    command.args(["--input", "-"]);
                }
                command.arg(&url);
                let said = run(command, &self.folder, &body.unwrap_or_default()).await;
                said.and_then(|said| match status(&said.error) {
                    Some(status) => Ok(Answer { status, text: said.out, leads: None, challenge: None }),
                    None => Err(Trouble::Failed(said.error.trim().to_owned())),
                })
            }
        };
        answer.map_err(|trouble| match trouble {
            Trouble::Missing => Reason::NoForgejoLogin.into(),
            Trouble::Failed(said) => failed(format!("{}: {said}", self.host)),
        })
    }

    async fn say(&self, method: &str, path: &str, body: Option<&Value>) -> Result<String, Failure> {
        self.judge(self.answer(method, path, body).await?)
    }

    fn judge(&self, answer: Answer) -> Result<String, Failure> {
        match answer.status {
            200..300 => Ok(answer.text),
            401 => Err(Reason::NoForgejoLogin.into()),
            status => {
                let said: Value = serde_json::from_str(&answer.text).unwrap_or_default();
                let why = said["message"].as_str().filter(|it| !it.is_empty());
                let why = why.map_or_else(|| format!("HTTP {status}"), str::to_owned);
                Err(failed(format!("{}: {why}", self.host)))
            }
        }
    }

    pub(crate) async fn ask(&self, path: &str) -> Result<Value, Failure> {
        self.read(&self.say("GET", path, None).await?)
    }

    pub(crate) async fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, Failure> {
        self.read(&self.say(method, path, Some(body)).await?)
    }

    fn read(&self, said: &str) -> Result<Value, Failure> {
        if said.trim().is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_str(said).map_err(|error| failed(format!("{}: {error}", self.host)))
    }

    /// An address the server gives, which may leave out the server itself.
    fn address(&self, said: &Value) -> Option<String> {
        let said = said.as_str()?;
        if said.starts_with("https://") || said.starts_with("http://") {
            return Some(said.to_owned());
        }
        let server = web::origin(&self.sign_in.as_ref()?.base)?;
        said.starts_with('/').then(|| format!("{server}{said}"))
    }
}

/// `gt` says it like a server does, `HTTP/1.1 200 OK`.
fn status(said: &str) -> Option<u16> {
    let line = said.lines().find(|it| it.starts_with("HTTP/"))?;
    line.split(' ').nth(1)?.parse().ok()
}
