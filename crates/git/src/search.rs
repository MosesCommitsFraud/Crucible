//! Looks for words in the files of a folder.

use std::ops::Range;
use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, bail};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};

use super::running::MOST_SAID;
use super::{git, run, text};

/// A line with what was looked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub path: String,
    /// Counted from 1.
    pub number: usize,
    pub text: String,
    /// Where in the text the words are, in bytes.
    pub marks: Vec<Range<usize>>,
}

/// What counts as the same words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Strictly {
    /// Only where they are capitalized like this.
    pub case: bool,
    /// Not within a longer word.
    pub whole: bool,
    /// They are a regular expression.
    pub pattern: bool,
}

/// How Git is told to paint what it found. Nobody has that in a file.
const PAINT: &str = "color.grep.match=bold dim italic ul blink reverse strike";
const PAINTED: &str = "\u{1b}[1;2;3;4;5;7;9m";
const PLAIN: &str = "\u{1b}[m";

/// The text without the paint, and where the paint was.
fn unpainted(line: &str) -> (String, Vec<Range<usize>>) {
    let mut parts = line.split(PAINTED);
    let mut text = parts.next().unwrap_or_default().to_owned();
    let mut marks = Vec::new();
    for part in parts {
        let (found, rest) = part.split_once(PLAIN).unwrap_or((part, ""));
        marks.push(text.len()..text.len() + found.len());
        text.push_str(found);
        text.push_str(rest);
    }
    (text, marks)
}

/// The first `most` lines with these words and whether there are more, or `None` if they are no regular expression.
/// At most `each` come from the same file. In a repository, files that Git ignores are left out.
pub async fn search(
    folder: &Path,
    words: &str,
    how: Strictly,
    most: usize,
    each: usize,
) -> Result<Option<(Vec<Line>, bool)>> {
    let found = look(folder, words, how, "--perl-regexp", most, each).await;
    // Not every Git was built with those.
    match found {
        Err(error) if how.pattern && error.to_string().contains("USE_LIBPCRE") => {
            look(folder, words, how, "--extended-regexp", most, each).await
        }
        found => found,
    }
}

async fn look(
    folder: &Path,
    words: &str,
    how: Strictly,
    kind: &str,
    most: usize,
    each: usize,
) -> Result<Option<(Vec<Line>, bool)>> {
    // Git would take every line for something else to look for.
    let words = words.lines().next().unwrap_or_default();
    if words.trim().is_empty() {
        return Ok(Some((Vec::new(), false)));
    }
    let inside = run(folder, ["rev-parse", "--git-dir"]).await?.status.success();
    let mut command = git(folder);
    let bare = ["filename", "lineNumber", "separator", "context", "selected", "function", "column"];
    command
        .args(["-c", PAINT])
        .args(bare.iter().flat_map(|it| ["-c".to_owned(), format!("color.grep.{it}=")]));
    command
        .args(["grep", if inside { "--untracked" } else { "--no-index" }])
        .args(["--line-number", "--no-column", "--null", "-I", "--color=always"])
        .arg(if how.pattern { kind } else { "--fixed-strings" })
        .args((!how.case).then_some("--ignore-case"))
        .args(how.whole.then_some("--word-regexp"))
        .args(["--no-full-name", "-e", words, "--", ".", ":(exclude,glob)**/.git/**"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut running = command.spawn().context("could not run git")?;
    let mut output = BufReader::new(running.stdout.take().context("git has no output")?);
    let mut errors = running.stderr.take().context("git has no output")?;
    // Git waits once nobody reads what it complains about, and it does so for each place that it cannot read.
    let complaints = tokio::spawn(async move {
        let mut said = Vec::new();
        let _ = (&mut errors).take(MOST_SAID).read_to_end(&mut said).await;
        let _ = tokio::io::copy(&mut errors, &mut tokio::io::sink()).await;
        said
    });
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
            return Ok(Some((lines, true)));
        }
        let number = plain(&number).parse().context("git says no line")?;
        let (text, marks) = unpainted(&plain(&line));
        lines.push(Line { path, number, text, marks });
    }
    let said = complaints.await?;
    // 1 means that nothing was found.
    match running.wait().await?.code() {
        Some(0 | 1) => Ok(Some((lines, more))),
        _ if how.pattern && text(&said).contains("-e option") => Ok(None),
        _ => bail!("git: {}", text(&said)),
    }
}
