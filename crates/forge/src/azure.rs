//! Azure DevOps. `az` gives a pass for its server, which is then asked directly, since `az` starts Python anew for each
//! question.

mod builds;
mod items;
mod place;
mod pulls;
mod sign_in;

use std::path::{Path, PathBuf};

use crucible_proto::{Failure, Reason, Release, ReleaseDetail, ReleaseDraft};
use serde_json::Value;

use crate::read::{failed, part};
use crate::remote::Remote;
use crate::run::Trouble;
use crate::web::{self, Asked};

pub struct Azure {
    folder: PathBuf,
    /// The page of the organization, `https://dev.azure.com/work`.
    base: String,
    project: String,
    pub(crate) repository: String,
    /// The header that says who asks, or `None` to have `az` say it.
    header: Option<String>,
}

impl Azure {
    /// `None` if the address leads elsewhere on that server.
    pub fn new(folder: &Path, remote: &Remote) -> Option<Self> {
        let place = place::read(remote)?;
        let base = format!("https://dev.azure.com/{}", part(&place.organization));
        Some(Self {
            header: None,
            ..Self::through(base, String::new(), folder, &place.project, &place.repository)
        })
    }

    /// Asks this server, with this header.
    pub fn through(base: String, header: String, folder: &Path, project: &str, repository: &str) -> Self {
        let (project, repository) = (project.to_owned(), repository.to_owned());
        Self { folder: folder.to_owned(), base, project, repository, header: Some(header) }
    }

    /// Who is signed in.
    pub async fn account() -> Option<String> {
        sign_in::account().await
    }

    /// The address of something in the project.
    pub(crate) fn at(&self, rest: &str) -> String {
        format!("{}/_apis/{rest}", part(&self.project))
    }

    /// The address of something in the repository.
    fn git(&self, rest: &str) -> String {
        let end = if rest.is_empty() { "" } else { "/" };
        self.at(&format!("git/repositories/{}{end}{rest}", part(&self.repository)))
    }

    /// The page of something in the project.
    fn page(&self, rest: &str) -> String {
        format!("{}/{}/{rest}", self.base, part(&self.project))
    }

    async fn say(&self, method: &str, path: &str, body: Option<&Value>) -> Result<String, Failure> {
        self.answer(method, path, body, "application/json").await
    }

    async fn answer(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        kind: &str,
    ) -> Result<String, Failure> {
        let header = match &self.header {
            Some(header) => header.clone(),
            None => sign_in::header().await?,
        };
        let mut url = format!("{}/{path}", self.base);
        if !path.contains("api-version=") {
            let sign = if path.contains('?') { '&' } else { '?' };
            url.push_str(&format!("{sign}api-version=7.1"));
        }
        let mut headers = vec![header, format!("Accept: {kind}")];
        // A list of changes to fields, instead of the fields themselves.
        if body.is_some_and(Value::is_array) {
            headers.push("Content-Type: application/json-patch+json".into());
        }
        let body = body.map(Value::to_string);
        let asked = Asked { method, url: &url, headers: &headers, body: body.as_deref() };
        let answer = web::send(asked).await.map_err(|trouble| match trouble {
            Trouble::Missing => failed("curl is missing"),
            Trouble::Failed(said) => failed(format!("Azure DevOps: {said}")),
        })?;
        match answer.status {
            // Without a sign-in it answers with a page to sign in on.
            203 | 302 | 401 => Err(Reason::NoAzureLogin.into()),
            200..300 => Ok(answer.text),
            status => {
                let said: Value = serde_json::from_str(&answer.text).unwrap_or_default();
                let why = said["message"].as_str().map_or_else(|| format!("HTTP {status}"), str::to_owned);
                Err(failed(format!("Azure DevOps: {why}")))
            }
        }
    }

    async fn ask(&self, path: &str) -> Result<Value, Failure> {
        read(&self.say("GET", path, None).await?)
    }

    /// A list, which comes in an envelope.
    async fn all(&self, path: &str) -> Result<Vec<Value>, Failure> {
        match self.ask(path).await?["value"].take() {
            Value::Array(all) => Ok(all),
            _ => Ok(Vec::new()),
        }
    }

    pub(crate) async fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, Failure> {
        read(&self.say(method, path, Some(body)).await?)
    }

    pub async fn releases(&self) -> Result<Vec<Release>, Failure> {
        Err(Reason::NotOffered.into())
    }

    pub async fn release(&self, _: &str) -> Result<ReleaseDetail, Failure> {
        Err(Reason::NotOffered.into())
    }

    pub async fn save_release(&self, _: Option<&str>, _: &ReleaseDraft) -> Result<(), Failure> {
        Err(Reason::NotOffered.into())
    }

    pub async fn delete_release(&self, _: &str) -> Result<(), Failure> {
        Err(Reason::NotOffered.into())
    }
}

fn read(said: &str) -> Result<Value, Failure> {
    if said.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(said).map_err(|error| failed(format!("Azure DevOps: {error}")))
}
