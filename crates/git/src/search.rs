//! Looks for words in the files of a folder.

use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

use super::{git, run, text};

/// A line with what was looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub path: String,
    /// Counted from 1.
    pub number: usize,
    pub text: String,
}

/// The first `most` lines with these words, however they are capitalized, and whether there are more. At most
/// `each` come from the same file. In a repository, files that Git ignores are left out.
pub async fn search(folder: &Path, words: &str, most: usize, each: usize) -> Result<(Vec<Line>, bool)> {
    // Git would take every line for something else to look for.
    let words = words.lines().next().unwrap_or_default();
    if words.trim().is_empty() {
        return Ok((Vec::new(), false));
    }
    let inside = run(folder, ["rev-parse", "--git-dir"]).await?.status.success();
    let mut command = git(folder);
    command
        .args(["grep", if inside { "--untracked" } else { "--no-index" }])
        .args(["--line-number", "--null", "--ignore-case", "--fixed-strings", "-I", "--no-color"])
        .args(["--no-full-name", "-e", words, "--", ".", ":(exclude,glob)**/.git/**"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut running = command.spawn().context("could not run git")?;
    let mut output = BufReader::new(running.stdout.take().context("git has no output")?);
    let (mut lines, mut more): (Vec<Line>, _) = (Vec::new(), false);
    let mut same = 0;
    loop {
        let (mut path, mut number, mut line) = (Vec::new(), Vec::new(), Vec::new());
        output.read_until(0, &mut path).await?;
        output.read_until(0, &mut number).await?;
        if output.read_until(b'\n', &mut line).await? == 0 {
            break;
        }
        let plain =
            |bytes: &[u8]| String::from_utf8_lossy(bytes).trim_end_matches(['\0', '\n', '\r']).to_owned();
        let path = plain(&path);
        same = if lines.last().is_some_and(|it| it.path == path) { same + 1 } else { 0 };
        if same >= each {
            more = true;
            continue;
        }
        if lines.len() == most {
            // Git ends together with `running`.
            return Ok((lines, true));
        }
        let number = plain(&number).parse().context("git says no line")?;
        lines.push(Line { path, number, text: plain(&line) });
    }
    let mut said = Vec::new();
    if let Some(mut errors) = running.stderr.take() {
        errors.read_to_end(&mut said).await?;
    }
    // 1 means that nothing was found.
    match running.wait().await?.code() {
        Some(0 | 1) => Ok((lines, more)),
        _ => bail!("git: {}", text(&said)),
    }
}
