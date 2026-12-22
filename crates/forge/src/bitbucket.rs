//! Bitbucket in the cloud. No program of its own asks it, so the user gives Crucible a token.

mod pipelines;
mod pulls;

use crucible_proto::{
    Failure, Issue, IssueAct, IssueDetail, IssueQuery, Reason, Release, ReleaseDetail, ReleaseDraft, Service,
    ServiceKey,
};
use serde_json::Value;

use crate::keys;
use crate::read::{failed, list, part};
use crate::remote::Remote;
use crate::run::Trouble;
use crate::web::{self, Answer, Asked};

const SERVER: &str = "https://api.bitbucket.org/2.0";
/// It gives an empty page for more than this.
const PAGE: usize = 50;
/// So many pages of one list are asked for.
const PAGES: usize = 6;

pub struct Bitbucket {
    base: String,
    workspace: String,
    repository: String,
    /// The header that says who asks, or `None` to take the one of the user's token.
    header: Option<String>,
}

impl Bitbucket {
    /// `None` if the address leads elsewhere on that server.
    pub fn new(remote: &Remote) -> Option<Self> {
        let (workspace, repository) = remote.path.split_once('/').filter(|it| !it.1.contains('/'))?;
        Some(Self { header: None, ..Self::through(SERVER.into(), String::new(), workspace, repository) })
    }

    /// Asks this server, with this header.
    pub fn through(base: String, header: String, workspace: &str, repository: &str) -> Self {
        Self { base, workspace: workspace.into(), repository: repository.into(), header: Some(header) }
    }

    /// The address of something in the repository.
    pub(crate) fn at(&self, rest: &str) -> String {
        format!("repositories/{}/{}/{rest}", part(&self.workspace), part(&self.repository))
    }

    /// The page of something in the repository.
    fn page(&self, rest: &str) -> String {
        format!("https://bitbucket.org/{}/{}/{rest}", self.workspace, self.repository)
    }

    async fn say(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Answer, Failure> {
        let header = match &self.header {
            Some(header) => header.clone(),
            None => keys::header(&keys::key(Service::Bitbucket, "").ok_or(Reason::NoBitbucketKey)?),
        };
        send(&format!("{}/{path}", self.base), &header, method, body).await
    }

    pub(crate) async fn ask(&self, path: &str) -> Result<Value, Failure> {
        read(&self.say("GET", path, None).await?.text)
    }

    /// A list, with the pages that follow it.
    async fn all(&self, path: &str) -> Result<Vec<Value>, Failure> {
        let sign = if path.contains('?') { '&' } else { '?' };
        let mut path = format!("{path}{sign}pagelen={PAGE}");
        let mut all = Vec::new();
        for _ in 0..PAGES {
            let mut said = self.ask(&path).await?;
            all.extend(list(&said["values"].take()).iter().cloned());
            // Only on the same server, since the token goes along.
            let next = said["next"].as_str().and_then(|it| it.strip_prefix(&self.base)?.strip_prefix('/'));
            match next {
                Some(next) => path = next.to_owned(),
                None => break,
            }
        }
        Ok(all)
    }

    pub(crate) async fn send(&self, method: &str, path: &str, body: &Value) -> Result<Value, Failure> {
        read(&self.say(method, path, Some(body)).await?.text)
    }

    /// Atlassian closes the issues of Bitbucket. Those of a project are in Jira.
    pub async fn issues(&self, _: &IssueQuery, _: usize) -> Result<(Vec<Issue>, bool), Failure> {
        Err(Reason::NotOffered.into())
    }

    pub async fn issue(&self, _: u64) -> Result<IssueDetail, Failure> {
        Err(Reason::NotOffered.into())
    }

    pub async fn create_issue(&self, _: &str, _: &str, _: &[String], _: &[String]) -> Result<u64, Failure> {
        Err(Reason::NotOffered.into())
    }

    pub async fn change_issue(&self, _: u64, _: &IssueAct) -> Result<(), Failure> {
        Err(Reason::NotOffered.into())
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

/// Whose key it is. Empty where the server does not say.
pub async fn owner(key: &ServiceKey) -> Result<String, Failure> {
    whose(key, ask(&format!("{SERVER}/user"), &keys::header(key), "GET", None).await?)
}

/// A key may lack the right to ask this. One of a repository belongs to nobody, and is refused here with the same
/// words as a wrong one, so only the first pull request tells.
fn whose(key: &ServiceKey, answer: Answer) -> Result<String, Failure> {
    match answer.status {
        403 => Ok(String::new()),
        401 if key.user.is_empty() => Ok(String::new()),
        _ => Ok(name(&read(&taken(answer)?.text)?)),
    }
}

async fn send(url: &str, header: &str, method: &str, body: Option<&Value>) -> Result<Answer, Failure> {
    taken(ask(url, header, method, body).await?)
}

async fn ask(url: &str, header: &str, method: &str, body: Option<&Value>) -> Result<Answer, Failure> {
    let headers = [header.to_owned(), "Accept: application/json, text/plain, */*".to_owned()];
    let body = body.map(Value::to_string);
    let asked = Asked { method, url, headers: &headers, body: body.as_deref() };
    web::send(asked).await.map_err(|trouble| match trouble {
        Trouble::Missing => failed("curl is missing"),
        Trouble::Failed(said) => failed(format!("Bitbucket: {said}")),
    })
}

/// Why it was refused, if it was.
fn taken(answer: Answer) -> Result<Answer, Failure> {
    match answer.status {
        200..=399 => Ok(answer),
        401 => Err(Reason::NoBitbucketKey.into()),
        status => {
            let said: Value = serde_json::from_str(&answer.text).unwrap_or_default();
            let why =
                said["error"]["message"].as_str().map_or_else(|| format!("HTTP {status}"), str::to_owned);
            Err(failed(format!("Bitbucket: {why}")))
        }
    }
}

fn read(said: &str) -> Result<Value, Failure> {
    if said.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(said).map_err(|error| failed(format!("Bitbucket: {error}")))
}

/// Apps have only the long name.
fn name(person: &Value) -> String {
    let names = [&person["nickname"], &person["display_name"]];
    names.into_iter().find_map(Value::as_str).unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_token_of_a_person_can_be_told_to_be_wrong() {
        let key = |user: &str| ServiceKey {
            service: Service::Bitbucket,
            id: String::new(),
            site: String::new(),
            user: user.into(),
            token: "t".into(),
            token_from: None,
        };
        let whose = |user: &str, status, text: &str| {
            whose(&key(user), Answer { status, text: text.into(), leads: None, challenge: None })
                .map_err(|it| it.reason)
        };
        assert_eq!(whose("a@b.org", 200, r#"{ "nickname": "anna" }"#), Ok("anna".into()));
        assert_eq!(whose("a@b.org", 401, "{}"), Err(Some(Reason::NoBitbucketKey)));
        assert_eq!(whose("a@b.org", 403, "{}"), Ok(String::new()));
        assert_eq!(whose("", 401, "{}"), Ok(String::new()));
        assert_eq!(whose("", 502, ""), Err(None));
    }
}
