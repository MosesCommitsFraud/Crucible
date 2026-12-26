//! A change that is laid out in a folder of its own, to be read and thrown away. Neither the user's branches nor what
//! they have checked out changes.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};

use crate::{clone, done, run, text};

/// A server that takes longer than this for a branch is not going to answer.
const PATIENCE: Duration = Duration::from_secs(5 * 60);

/// What is to be read: the commit `head`, and what it goes into.
pub struct Wanted<'a> {
    pub remote: &'a str,
    pub onto: &'a str,
    pub head: &'a str,
    /// Where the server may have it, such as `refs/pull/7/head`, if it does not give a commit by its name.
    pub sources: &'a [String],
}

/// It is there until [`Study::clear`].
pub struct Study {
    repository: PathBuf,
    /// Where it is checked out.
    pub folder: PathBuf,
    /// The commit it began at.
    pub base: String,
    /// Keeps the other branch as it is now, whatever is fetched meanwhile.
    held: String,
}

impl Study {
    /// `folder` is made, and its name has to be new in this repository.
    pub async fn new(repository: &Path, folder: &Path, wanted: Wanted<'_>) -> Result<Self> {
        let name = folder.file_name().context("the folder has no name")?.to_string_lossy();
        let mut study = Self {
            repository: repository.to_owned(),
            folder: folder.to_owned(),
            base: String::new(),
            held: format!("refs/crucible/study/{name}"),
        };
        match study.lay_out(wanted).await {
            Ok(base) => {
                study.base = base;
                Ok(study)
            }
            Err(error) => {
                study.clear().await;
                Err(error)
            }
        }
    }

    async fn lay_out(&self, wanted: Wanted<'_>) -> Result<String> {
        let Wanted { remote, onto, head, sources } = wanted;
        let repository = &self.repository;
        let whole = format!("refs/heads/{onto}");
        done(run(repository, ["check-ref-format", &whole]).await?)
            .with_context(|| format!("{onto} is no name of a branch"))?;
        fetch(repository, remote, &format!("+{whole}:{}", self.held)).await?;
        let head = find(repository, remote, head, sources).await?;
        // Hooks install packages or fetch files, and nobody works in this folder.
        let worktree =
            ["-c", "core.hooksPath=/dev/null", "worktree", "add", "--detach", "--quiet"].map(str::to_owned);
        let place = [self.folder.to_string_lossy().into_owned(), head];
        done(run(repository, worktree.into_iter().chain(place)).await?)?;
        let base = run(&self.folder, ["merge-base", &self.held, "HEAD"]).await?;
        let found = text(&base.stdout);
        done(base).context("both branches have nothing in common")?;
        Ok(found)
    }

    /// Every file that differs, and the lines that do.
    pub async fn differing(&self) -> Result<Differing> {
        let range = format!("{}...HEAD", self.base);
        let read = async |arguments: &[&str]| {
            // The user may like other prefixes and sees nothing of this.
            const PLAIN: [&str; 5] =
                ["-c", "core.quotePath=false", "diff", "--src-prefix=a/", "--dst-prefix=b/"];
            let output = run(&self.folder, [&PLAIN[..], arguments, &[&range, "--"]].concat()).await?;
            let said = String::from_utf8_lossy(&output.stdout).into_owned();
            done(output)?;
            anyhow::Ok(said)
        };
        let files = read(&["--name-only", "-z"]).await?;
        let patch = read(&["--unified=0", "--no-color", "--no-ext-diff", "--no-textconv"]).await?;
        Ok(Differing {
            files: files.split('\0').filter(|it| !it.is_empty()).map(str::to_owned).collect(),
            parts: parts(&patch),
        })
    }

    pub async fn clear(self) {
        let folder = self.folder.to_string_lossy().into_owned();
        let removed = run(&self.repository, ["worktree", "remove", "--force", &folder]).await;
        if !removed.is_ok_and(|it| it.status.success()) && self.folder.exists() {
            // Windows keeps what a program still uses.
            let _ = clone::remove(&self.folder).await;
            let _ = run(&self.repository, ["worktree", "prune"]).await;
        }
        let _ = run(&self.repository, ["update-ref", "-d", &self.held]).await;
    }
}

async fn fetch(repository: &Path, remote: &str, what: &str) -> Result<()> {
    // What the user knows of the server stays as it is, too.
    let quietly = ["--quiet", "--no-tags", "--no-write-fetch-head", "--refmap="];
    let ask = [&["fetch"][..], &quietly, &["--", remote, what]].concat();
    let asked = tokio::time::timeout(PATIENCE, run(repository, ask)).await;
    done(asked.context("the server takes too long")??)
}

/// The whole name of the commit, which is fetched if it is not here.
pub async fn find(repository: &Path, remote: &str, head: &str, sources: &[String]) -> Result<String> {
    let head = head.to_lowercase();
    ensure!(
        (7..=64).contains(&head.len()) && head.bytes().all(|it| it.is_ascii_hexdigit()),
        "{head} is no commit"
    );
    let here = async || {
        let commit = format!("{head}^{{commit}}");
        let found = run(repository, ["rev-parse", "--verify", "--quiet", "--end-of-options", &commit]).await;
        // A branch may be called like the beginning of a commit.
        found.ok().map(|it| text(&it.stdout)).filter(|it| it.starts_with(&head))
    };
    if let Some(found) = here().await {
        return Ok(found);
    }
    let mut problems = Vec::new();
    let whole = matches!(head.len(), 40 | 64).then(|| head.clone());
    for source in whole.iter().chain(sources) {
        match fetch(repository, remote, source).await {
            Ok(()) => match here().await {
                Some(found) => return Ok(found),
                None => problems.push(format!("{source} is another commit")),
            },
            Err(error) => problems.push(format!("{source}: {error:#}")),
        }
    }
    bail!("the commit {head} was not found. {}", problems.join(". "))
}

/// What differs, without the text of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Differing {
    pub files: Vec<String>,
    pub parts: Vec<Part>,
}

/// Lines in a row that differ. Where lines only came or only went, the other range is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub path: String,
    pub old: Range<u32>,
    pub new: Range<u32>,
}

/// The lines that a patch without anything around them changes.
fn parts(patch: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let (mut old, mut path, mut within) = (None, None, false);
    for line in patch.lines() {
        if line.starts_with("diff --git ") {
            (old, path, within) = (None, None, false);
        } else if let Some(name) = line.strip_prefix("--- ").filter(|_| !within) {
            old = named(name, "a/");
        } else if let Some(name) = line.strip_prefix("+++ ").filter(|_| !within) {
            path = named(name, "b/").or(old.take());
        } else if let (Some(path), Some((old, new))) = (&path, line.strip_prefix("@@ -").and_then(header)) {
            // From here on a line may look like the ones above.
            within = true;
            parts.push(Part { path: path.clone(), old, new });
        }
    }
    parts
}

/// `12,3 +14 @@ …`, where a single line has no count.
fn header(rest: &str) -> Option<(Range<u32>, Range<u32>)> {
    let (ranges, _) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |it: &str| {
        let (start, count) = it.split_once(',').unwrap_or((it, "1"));
        let (start, count): (u32, u32) = (start.parse().ok()?, count.parse().ok()?);
        Some(start..start.checked_add(count)?)
    };
    Some((range(old)?, range(new)?))
}

fn named(name: &str, prefix: &str) -> Option<String> {
    header_path(name)?.strip_prefix(prefix).map(str::to_owned)
}

/// The path in a header, still behind its `a/` or `b/`. Git puts one with a tab, a quote or a backslash in quotes, and
/// a tab after one with a space.
pub fn header_path(name: &str) -> Option<String> {
    let name = name.split('\t').next().unwrap_or_default();
    match name.strip_prefix('"').and_then(|it| it.strip_suffix('"')) {
        Some(quoted) => unquoted(quoted),
        None => Some(name.to_owned()),
    }
}

fn unquoted(quoted: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = quoted.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        bytes.push(match rest.next()? {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            first @ b'0'..=b'7' => {
                let digits = [first, rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 8).ok()?
            }
            other => other,
        });
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{repository_in, say};

    /// A server with a branch `work`, and a clone that has never heard of it.
    async fn places(dir: &Path) -> (PathBuf, PathBuf, String) {
        let (server, mine) = (dir.join("server"), dir.join("mine"));
        std::fs::create_dir(&server).unwrap();
        repository_in(&server).await;
        let (from, to) = (server.to_string_lossy().into_owned(), mine.to_string_lossy().into_owned());
        say(dir, &["clone", "--quiet", &from, &to]).await;
        say(&server, &["switch", "--quiet", "--create", "work"]).await;
        std::fs::write(server.join("file"), "two\nthree\n").unwrap();
        std::fs::write(server.join("new one"), "x\n").unwrap();
        say(&server, &["add", "."]).await;
        say(&server, &["commit", "--quiet", "--message", "second"]).await;
        let head = say(&server, &["rev-parse", "HEAD"]).await;
        say(&server, &["switch", "--quiet", "main"]).await;
        std::fs::write(server.join("later"), "x").unwrap();
        say(&server, &["add", "."]).await;
        say(&server, &["commit", "--quiet", "--message", "meanwhile"]).await;
        (server, mine, head)
    }

    #[tokio::test]
    async fn a_change_is_laid_out_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let (_, mine, head) = places(dir.path()).await;
        let state = async || {
            let refs = say(&mine, &["for-each-ref", "--format=%(refname) %(objectname)"]).await;
            (refs, say(&mine, &["worktree", "list"]).await)
        };
        let before = state().await;
        let folder = dir.path().join("study");
        let sources = ["refs/heads/work".to_owned()];
        let wanted = Wanted { remote: "origin", onto: "main", head: &head[..12], sources: &sources };
        let study = Study::new(&mine, &folder, wanted).await.unwrap();
        assert_eq!(std::fs::read_to_string(folder.join("new one")).unwrap().trim(), "x");
        let found = study.differing().await.unwrap();
        assert_eq!(found.files, ["file", "new one"], "not what came to the other branch since");
        let part = |path: &str, old, new| Part { path: path.into(), old, new };
        assert_eq!(found.parts, [part("file", 1..2, 1..3), part("new one", 0..0, 1..2)]);
        study.clear().await;
        assert!(!folder.exists());
        assert_eq!(state().await, before);
    }

    #[tokio::test]
    async fn what_is_not_there_is_said_and_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let (_, mine, head) = places(dir.path()).await;
        let folder = dir.path().join("study");
        let gone = "0123456789012345678901234567890123456789";
        for (onto, head) in [("main", gone), ("gone", &head), ("a:b", &head), ("main", "--help")] {
            let wanted = Wanted { remote: "origin", onto, head, sources: &[] };
            assert!(Study::new(&mine, &folder, wanted).await.is_err(), "{onto} {head}");
            assert!(!folder.exists());
        }
        assert!(!say(&mine, &["for-each-ref"]).await.contains("refs/crucible"));
    }

    #[test]
    fn paths_are_read_as_git_writes_them() {
        let patch = "diff --git a/x b/x\n--- \"a/a\\tb \\303\\274\"\n+++ /dev/null\n@@ -3 +2,0 @@\n--- a/other\n\
                     diff --git a/one two b/one two\n--- a/one two\t\n+++ b/one two\t\n@@ -1,2 +1,0 @@ fn\n-a\n-b\n";
        let part = |path: &str, old, new| Part { path: path.into(), old, new };
        assert_eq!(parts(patch), [part("a\tb ü", 3..4, 2..2), part("one two", 1..3, 1..1)]);
    }
}
