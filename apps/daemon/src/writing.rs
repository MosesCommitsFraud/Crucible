//! Short texts that a model writes in the background, such as titles of threads. Whoever asks for one goes on as
//! before if there is no model that can, or if it fails.

pub mod branch;
pub mod forge;
pub mod guide;
mod limit;
mod pick;
pub mod prompts;
pub mod subjects;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use crucible_agent::question::{Purpose, Question};
use crucible_agent::{Prompt, Provider};
use crucible_client::Profile;
use crucible_proto::{
    Attachment, Chosen, Conversation, Failure, FailureKind, ItemKind, Writing, without_quotes,
};
use serde_json::{Value, json};

pub use pick::pick;

const FILE: &str = "writing.json";
/// How often a first title is tried, and how long it waits before it tries again. That doubles each time.
const TRIES: u32 = 3;
const PAUSE: Duration = Duration::from_secs(2);
/// The most images that go along.
const IMAGES: usize = 4;
/// The most of a conversation, and of one message in it, that a new title is made from.
pub const FOR_TITLE: (usize, usize) = (8_000, 2_000);
/// The same for a pull request.
pub const FOR_PULL: (usize, usize) = (16_000, 4_000);

/// Where the programs run. They find nothing there. It is always the same folder, because some keep notes about each
/// one they ran in.
pub fn folder(profile: &Profile) -> PathBuf {
    profile.data().join("writing")
}

/// What the user chose, kept in a file.
pub struct Choices {
    path: PathBuf,
    now: Writing,
}

impl Choices {
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let now =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        Self { path, now }
    }

    pub fn now(&self) -> &Writing {
        &self.now
    }

    pub fn set(&mut self, writing: Writing) -> Result<(), Failure> {
        let internal = |error: String| Failure::new(FailureKind::Internal, error);
        let written = serde_json::to_vec_pretty(&writing).map_err(|error| internal(error.to_string()))?;
        std::fs::write(&self.path, written).map_err(|error| internal(error.to_string()))?;
        self.now = writing;
        Ok(())
    }
}

/// A model that is ready to write.
#[derive(Clone)]
pub struct Desk {
    pub provider: Arc<dyn Provider>,
    pub writer: Chosen,
    pub folder: PathBuf,
}

impl Desk {
    /// Asks for an object with these texts.
    async fn ask(&self, purpose: Purpose, prompt: Prompt, keys: &[&str]) -> Result<Value> {
        let texts: serde_json::Map<String, Value> =
            keys.iter().map(|it| ((*it).to_owned(), json!({ "type": "string" }))).collect();
        let shape = json!({
            "type": "object", "properties": texts, "required": keys, "additionalProperties": false,
        });
        self.shaped(purpose, prompt, shape).await
    }

    /// Asks for an object of this shape.
    async fn shaped(&self, purpose: Purpose, prompt: Prompt, shape: Value) -> Result<Value> {
        std::fs::create_dir_all(&self.folder).context("the folder for written texts cannot be made")?;
        let Chosen { model, effort, .. } = self.writer.clone();
        let question = Question { purpose, prompt, shape, folder: self.folder.clone(), model, effort };
        let answer = self.provider.question(question).context("this account cannot write texts")?;
        tokio::time::timeout(purpose.patience(), answer).await.context("the model takes too long")?
    }

    /// A title, if the model found one.
    pub async fn title(&self, about: &prompts::Title, attachments: &[Attachment]) -> Result<Option<String>> {
        let prompt = Prompt { text: prompts::title(about), images: images(attachments), ..Prompt::default() };
        let answer = self.ask(Purpose::Title, prompt, &["title"]).await?;
        Ok(limit::title(answer["title"].as_str().context("the answer has no title")?))
    }

    /// The name for a branch, if the model found one.
    pub async fn branch(
        &self,
        writing: &Writing,
        said: &str,
        attachments: &[Attachment],
    ) -> Result<Option<String>> {
        let text = prompts::branch(writing, said, &names(attachments));
        let prompt = Prompt { text, images: images(attachments), ..Prompt::default() };
        let answer = self.ask(Purpose::Branch, prompt, &["branch"]).await?;
        Ok(branch::written(answer["branch"].as_str().context("the answer has no branch")?, writing))
    }

    /// The message for a commit, if the model found one.
    pub async fn commit(&self, prompt: String, conventional: bool) -> Result<Option<String>> {
        let prompt = Prompt { text: prompt, ..Prompt::default() };
        let answer = self.ask(Purpose::Commit, prompt, &["subject", "body"]).await?;
        let subject = answer["subject"].as_str().context("the answer has no subject")?;
        Ok(forge::commit(subject, answer["body"].as_str().unwrap_or_default(), conventional))
    }

    /// The title and the description of a pull request.
    pub async fn pull(&self, prompt: String) -> Result<(Option<String>, String)> {
        let prompt = Prompt { text: prompt, ..Prompt::default() };
        let answer = self.ask(Purpose::Pull, prompt, &["title", "body"]).await?;
        let title = answer["title"].as_str().context("the answer has no title")?;
        Ok((forge::title(title), forge::unsigned(answer["body"].as_str().unwrap_or_default())))
    }

    /// The title of a new thread. Nobody waits for it, so it may take another try.
    pub async fn first_title(
        &self,
        about: &prompts::Title,
        attachments: &[Attachment],
    ) -> Result<Option<String>> {
        let (mut tries, mut pause) = (1, PAUSE);
        loop {
            match self.title(about, attachments).await {
                Err(error) if tries < TRIES && !refused(&format!("{error:#}")) => {
                    tokio::time::sleep(pause).await;
                    (tries, pause) = (tries + 1, pause * 2);
                }
                done => return done,
            }
        }
    }
}

/// Whether the provider turned it down, as it would the next time.
fn refused(error: &str) -> bool {
    let error = error.to_lowercase();
    let codes = error.split(|it: char| !it.is_ascii_alphanumeric()).any(|it| ["401", "403"].contains(&it));
    let words = ["forbidden", "unauthorized", "unauthorised", "quota", "limit", "not signed in"];
    codes || words.iter().any(|it| error.contains(it))
}

pub fn names(attachments: &[Attachment]) -> Vec<String> {
    attachments.iter().map(|it| it.name.clone()).collect()
}

/// An image that is gone only makes the text worse.
fn images(attachments: &[Attachment]) -> Vec<crucible_agent::prompt::Image> {
    let images = attachments.iter().filter(|it| it.image).take(IMAGES);
    images.filter_map(|it| Prompt::new("", std::slice::from_ref(it)).ok()).flat_map(|it| it.images).collect()
}

/// What was said in a thread, as far as it says what the thread is about.
pub fn said(conversation: &Conversation, (most, each): (usize, usize)) -> String {
    let said: Vec<(bool, String)> = conversation
        .items
        .iter()
        .filter_map(|it| match &it.kind {
            ItemKind::User { text, attachments } => {
                let names: Vec<&str> = attachments.iter().map(|it| it.name.as_str()).collect();
                let names = (!names.is_empty()).then(|| format!("[Attachments: {}]", names.join(", ")));
                let text = Some(without_quotes(text.trim())).filter(|it| !it.is_empty());
                Some((true, [text, names].into_iter().flatten().collect::<Vec<_>>().join("\n")))
            }
            ItemKind::Text { text } => Some((false, text.clone())),
            _ => None,
        })
        .filter(|it| !it.1.trim().is_empty())
        .collect();
    if said.is_empty() { String::new() } else { limit::conversation(&said, most, each) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_chosen_stays() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        std::fs::create_dir_all(profile.data()).unwrap();
        let mut choices = Choices::open(&profile);
        assert_eq!(choices.now(), &Writing::default());
        let writing = Writing { titles: "In German.".into(), ..Writing::default() };
        choices.set(writing.clone()).unwrap();
        assert_eq!(Choices::open(&profile).now(), &writing);
    }

    #[test]
    fn a_refusal_is_not_tried_again() {
        for error in ["status 403", "You've hit your limit", "Quota exceeded", "Unauthorized"] {
            assert!(refused(error), "{error}");
        }
        for error in ["status 500", "order 14031", "the model takes too long"] {
            assert!(!refused(error), "{error}");
        }
    }
}
