//! Services that only write, asked with the user's own key. The key stays here: a window only learns that there is one.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use crucible_agent::question::{Answering, Question, object};
use crucible_agent::{Events, Provider, Session, SessionSpec};
use crucible_client::Profile;
use crucible_forge::run::Trouble;
use crucible_forge::web::{Asked, send_for};
use crucible_proto::{Account, Failure, FailureKind, Generator, GeneratorKind, Model, Reason};
use serde_json::{Value, json};

use crate::secrets::Secrets;

const FILE: &str = "generators.json";
const LISTING: Duration = Duration::from_secs(25);
const WRITING: Duration = Duration::from_secs(120);
/// Anthropic gives its models in pages of this many, and this many pages are enough.
const PAGE: usize = 1000;
const PAGES: usize = 10;
/// The most a service writes at once. Anthropic wants to hear it.
const LONGEST: u32 = 8192;
/// The most of what a service says about a mistake.
const REASON: usize = 300;
const VERSION: &str = "2023-06-01";

pub enum Change {
    /// With its models. Takes the place of the one with the same id.
    Keep(Generator),
    Switch(String, bool),
    Forget(String),
}

pub struct Generators {
    path: PathBuf,
    all: Vec<Generator>,
    secrets: Secrets,
}

impl Generators {
    pub fn open(profile: &Profile, secrets: &Secrets) -> Self {
        let path = profile.data().join(FILE);
        let read = crate::private::read(&path).ok();
        let all = read.and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        Self { path, all, secrets: secrets.clone() }
    }

    /// As a window may see them.
    pub fn shown(&self) -> Vec<Generator> {
        let shown = |it: &Generator| Generator {
            has_key: !it.key.is_empty() || it.key_from.is_some(),
            key: String::new(),
            ..it.clone()
        };
        self.all.iter().map(shown).collect()
    }

    pub fn accounts(&self) -> impl Iterator<Item = Account> {
        self.all.iter().map(Generator::account)
    }

    pub fn get(&self, id: &str) -> Result<Generator, Failure> {
        self.all.iter().find(|it| it.id == id).cloned().ok_or(Reason::NoGenerator.into())
    }

    /// One that can be asked now.
    pub fn provider(&self, id: &str) -> Option<Arc<dyn Provider>> {
        let found = self.all.iter().find(|it| it.id == id && !it.off)?;
        Some(Arc::new(Writer(found.clone(), self.secrets.clone())))
    }

    /// What a window wants to keep, as it was meant: with the key from before, and with an id that is not `taken`.
    pub fn complete(&self, wanted: Generator, taken: impl Fn(&str) -> bool) -> Result<Generator, Failure> {
        let mut new = checked(wanted)?;
        match self.all.iter().find(|it| it.id == new.id) {
            // The key goes nowhere but where it was meant for.
            Some(before) if new.key.is_empty() && new.key_from.is_none() && before.url == new.url => {
                new.key.clone_from(&before.key)
            }
            Some(_) => {}
            None => {
                let base = new.brand();
                let free = |it: &String| !taken(it) && self.all.iter().all(|known| known.id != *it);
                let more = (2..).map(|at| format!("{base}-{at}"));
                new.id = std::iter::once(base.to_owned()).chain(more).find(free).unwrap_or_default();
            }
        }
        Ok(new)
    }

    pub fn change(&mut self, change: Change) -> Result<(), Failure> {
        let mut all = self.all.clone();
        match change {
            Change::Keep(new) => match all.iter_mut().find(|it| it.id == new.id) {
                Some(known) => *known = new,
                None => all.push(new),
            },
            Change::Switch(id, on) => {
                all.iter_mut().find(|it| it.id == id).ok_or(Reason::NoGenerator)?.off = !on;
            }
            Change::Forget(id) => all.retain(|it| it.id != id),
        }
        self.keep(all)
    }

    /// Takes away the keys that are read from there.
    pub fn forget_secrets(&mut self, store: &str) -> Result<(), Failure> {
        let mut all = self.all.clone();
        for it in &mut all {
            it.key_from.take_if(|it| it.store == store);
        }
        if all == self.all { Ok(()) } else { self.keep(all) }
    }

    fn keep(&mut self, all: Vec<Generator>) -> Result<(), Failure> {
        let internal = |error: String| Failure::new(FailureKind::Internal, error);
        let written = serde_json::to_vec_pretty(&all).map_err(|error| internal(error.to_string()))?;
        crate::private::write(&self.path, &written).map_err(|error| internal(error.to_string()))?;
        self.all = all;
        Ok(())
    }
}

fn checked(it: Generator) -> Result<Generator, Failure> {
    let url = it.url.trim().trim_end_matches('/').to_owned();
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
    let fine = |it: &str| it.bytes().all(|it| it.is_ascii_graphic());
    if !rest.is_some_and(|it| !it.is_empty() && fine(it) && !it.contains(['@', '?', '#'])) {
        return Err(Reason::BadAddress.into());
    }
    if it.key_from.as_ref().is_some_and(|it| !it.is_fine()) {
        return Err(Reason::NoSecret.into());
    }
    let key = if it.key_from.is_some() { String::new() } else { it.key.trim().to_owned() };
    // It becomes a line of the request.
    if !fine(&key) {
        return Err(Reason::BadToken.into());
    }
    Ok(Generator { url, key, name: it.name.trim().to_owned(), has_key: false, ..it })
}

/// The same with its key, wherever that is.
pub async fn opened(of: &Generator, secrets: &Secrets) -> Result<Generator, Failure> {
    let Some(from) = &of.key_from else { return Ok(of.clone()) };
    let key = secrets.get(from).await?.trim().to_owned();
    if !key.bytes().all(|it| it.is_ascii_graphic()) {
        return Err(Reason::BadToken.into());
    }
    Ok(Generator { key, ..of.clone() })
}

/// What went wrong, in words for whoever set it up.
fn refused(called: &str, status: u16, answer: &str) -> anyhow::Error {
    let why = match status {
        401 | 403 => "rejected the API key".to_owned(),
        404 => "could not find that model or address".to_owned(),
        429 => "is asked too often right now".to_owned(),
        _ => format!("answered with status {status}"),
    };
    let more: Option<Value> = serde_json::from_str(answer).ok();
    let more = more.as_ref().and_then(|it| it["error"]["message"].as_str()).unwrap_or_default().trim();
    let more: String = more.chars().take(REASON).collect();
    if more.is_empty() {
        anyhow::anyhow!("{called} {why}")
    } else {
        anyhow::anyhow!("{called} {why}: {more}")
    }
}

async fn ask(of: &Generator, path: &str, body: Option<Value>, patience: Duration) -> Result<Value> {
    let headers: Vec<String> = match of.kind {
        GeneratorKind::OpenAi if of.key.is_empty() => Vec::new(),
        GeneratorKind::OpenAi => vec![format!("Authorization: Bearer {}", of.key)],
        GeneratorKind::Anthropic => {
            vec![format!("x-api-key: {}", of.key), format!("anthropic-version: {VERSION}")]
        }
    };
    let (url, body) = (format!("{}{path}", of.url), body.map(|it| it.to_string()));
    let method = if body.is_some() { "POST" } else { "GET" };
    let asked = Asked { method, url: &url, headers: &headers, body: body.as_deref() };
    let called = of.called();
    let answer = match send_for(asked, patience).await {
        Ok(answer) => answer,
        Err(Trouble::Missing) => bail!("curl is missing"),
        Err(Trouble::Failed(why)) => {
            log::info!("{called}: {why}");
            bail!("could not reach {called}. Check the address and your connection")
        }
    };
    if !(200..300).contains(&answer.status) {
        return Err(refused(called, answer.status, &answer.text));
    }
    serde_json::from_str(&answer.text).with_context(|| format!("{called} gave an answer that cannot be read"))
}

pub async fn models(of: &Generator) -> Result<Vec<Model>> {
    let mut models: Vec<Model> = Vec::new();
    let mut after = String::new();
    for _ in 0..PAGES {
        let path = match of.kind {
            GeneratorKind::OpenAi => "/models".to_owned(),
            GeneratorKind::Anthropic if after.is_empty() => format!("/models?limit={PAGE}"),
            GeneratorKind::Anthropic => format!("/models?limit={PAGE}&after_id={after}"),
        };
        let answer = ask(of, &path, None, LISTING).await?;
        let found = answer["data"].as_array();
        let found = found.with_context(|| format!("{} did not say its models", of.called()))?;
        for it in found {
            let id = it["id"].as_str().unwrap_or_default().trim();
            let name = [&it["display_name"], &it["name"]].into_iter().find_map(|it| it.as_str());
            let name = name.map(str::trim).filter(|it| !it.is_empty()).unwrap_or(id);
            if !id.is_empty() && models.iter().all(|it| it.id != id) {
                models.push(Model::new(id, name));
            }
        }
        let next = answer["last_id"].as_str().unwrap_or_default();
        let fine = next.bytes().all(|it| it.is_ascii_alphanumeric() || b"-_.".contains(&it));
        if answer["has_more"] != true || next.is_empty() || next == after || !fine {
            break;
        }
        after = next.to_owned();
    }
    models.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(models)
}

/// What the model says to that.
pub async fn write(of: &Generator, model: &str, said: &str) -> Result<String> {
    let called = of.called();
    let messages = json!([{ "role": "user", "content": said }]);
    let (text, cut) = match of.kind {
        GeneratorKind::OpenAi => {
            let body = json!({ "model": model, "messages": messages });
            let answer = ask(of, "/chat/completions", Some(body), WRITING).await?;
            let first = &answer["choices"][0];
            let text = first["message"]["content"].as_str().unwrap_or_default().to_owned();
            (text, first["finish_reason"] == "length")
        }
        GeneratorKind::Anthropic => {
            let body = json!({ "model": model, "max_tokens": LONGEST, "messages": messages });
            let answer = ask(of, "/messages", Some(body), WRITING).await?;
            let parts = answer["content"].as_array().into_iter().flatten();
            let text = parts.filter(|it| it["type"] == "text").filter_map(|it| it["text"].as_str()).collect();
            (text, answer["stop_reason"] == "max_tokens")
        }
    };
    if cut {
        bail!("{called} reached the most it may write");
    }
    let text = text.trim();
    if text.is_empty() {
        bail!("{called} said nothing");
    }
    Ok(text.to_owned())
}

/// Stands where an account stands that is asked for a short text.
struct Writer(Generator, Secrets);

impl Provider for Writer {
    fn account(&self) -> Account {
        self.0.account()
    }

    /// Without the images: what is asked for can be told from the words.
    fn question(&self, question: Question) -> Option<Answering> {
        let (of, secrets) = (self.0.clone(), self.1.clone());
        Some(Box::pin(async move {
            let of = opened(&of, &secrets).await.map_err(|it| anyhow::anyhow!(it.message))?;
            let said = format!(
                "{}\n\nAnswer with nothing but a JSON object that follows this JSON Schema:\n{}",
                question.prompt.text, question.shape
            );
            object(&write(&of, &question.model, &said).await?)
        }))
    }

    fn open(&self, _spec: &SessionSpec, _events: Events) -> Result<Box<dyn Session>> {
        bail!("{} only writes short texts", self.0.called())
    }
}

#[cfg(test)]
#[path = "generators/tests.rs"]
mod tests;
