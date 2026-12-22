//! One question to a provider's own program, apart from every session: it can change nothing and leaves no conversation
//! behind. Short texts are written this way, such as the title of a thread.

use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::Prompt;
use crate::process::{Running, spawn, tail};

/// What the answer is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Title,
    Branch,
    Commit,
    Pull,
    /// A guide through the changes that are checked out where the program runs.
    Guide,
}

impl Purpose {
    /// Whether the program may look around with tools, which are sure to change nothing.
    pub fn studies(self) -> bool {
        self == Self::Guide
    }

    /// How long an answer may take. Whoever asks gives up then.
    pub fn patience(self) -> Duration {
        Duration::from_secs(if self.studies() { 15 * 60 } else { 180 })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    pub purpose: Purpose,
    pub prompt: Prompt,
    /// The JSON Schema of the answer.
    pub shape: Value,
    /// Where the program runs. It has to be there, and holds nothing the program could read, unless it is to
    /// [study](Purpose::studies) that. The folder around it is ours then, too.
    pub folder: PathBuf,
    pub model: String,
    pub effort: Option<String>,
}

/// The most a program may print.
const LONGEST: u64 = 16 * 1024 * 1024;

/// The answer once it is there. Dropping it ends the program.
pub type Answering = Pin<Box<dyn Future<Output = Result<Value>> + Send>>;

/// What a program printed until it ended.
#[derive(Debug, Default)]
pub struct Said {
    pub output: String,
    /// The end of its error output.
    pub errors: String,
    pub worked: bool,
}

/// Runs a program with `input` until it ends. `name` is the provider's, for messages.
pub async fn run(command: Command, name: &str, input: &str) -> Result<Said> {
    let mut running = Running::new(spawn(command, name)?);
    let child = &mut running.child;
    let (mut stdin, stdout, stderr) = (
        child.stdin.take().context("it takes no input")?,
        child.stdout.take().context("it has no output")?,
        child.stderr.take().context("it has no output")?,
    );
    let write = async move {
        // One that ends early does not read it all, and says why in its own words.
        let _ = stdin.write_all(input.as_bytes()).await;
        let _ = stdin.shutdown().await;
    };
    let (mut output, mut stdout) = (Vec::new(), stdout.take(LONGEST));
    let ((), read, errors) = tokio::join!(write, stdout.read_to_end(&mut output), tail(stderr));
    read?;
    let status = child.wait().await?;
    Ok(Said { output: String::from_utf8_lossy(&output).into_owned(), errors, worked: status.success() })
}

/// The first JSON object in a text that may say more around it.
pub fn object(text: &str) -> Result<Value> {
    let start = text.find('{').context("the answer is not JSON")?;
    match serde_json::Deserializer::from_str(&text[start..]).into_iter().next() {
        Some(Ok(value)) => Ok(value),
        _ => bail!("the answer is not JSON"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_may_have_words_around_it() {
        let text =
            "Sure:\n```json\n{\"title\": \"A } in \\\"quotes\\\"\", \"more\": {\"a\": 1}}\n```\nDone {x}";
        assert_eq!(object(text).unwrap()["title"], "A } in \"quotes\"");
        assert!(object("no object").is_err());
        assert!(object("{\"cut\": ").is_err());
    }
}
