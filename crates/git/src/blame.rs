//! Which commit last changed each line of a file.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;

use crate::{done, run};

/// Lines in a row that one commit last changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub commit: String,
    pub title: String,
    pub author: String,
    /// Seconds since 1970, as the author dated it.
    pub at: u64,
    /// The number of its first line, from 1.
    pub first: usize,
    pub lines: Vec<String>,
}

/// The file as it is in the last commit, in chunks from the top, and whether it was cut after `most` lines.
pub async fn blame(folder: &Path, file: &str, most: usize) -> Result<(Vec<Chunk>, bool)> {
    let out = run(folder, ["blame", "--porcelain", "HEAD", "--", file]).await?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    done(out)?;
    Ok(chunks(&text, most))
}

fn chunks(porcelain: &str, most: usize) -> (Vec<Chunk>, bool) {
    // Git says what a commit is only the first time it comes.
    let mut known: HashMap<String, (String, String, u64)> = HashMap::new();
    let mut found: Vec<Chunk> = Vec::new();
    let (mut commit, mut number) = (String::new(), 0);
    let mut lines = 0;
    for line in porcelain.lines() {
        if let Some(content) = line.strip_prefix('\t') {
            if lines == most {
                return (found, true);
            }
            lines += 1;
            let (title, author, at) = known.get(&commit).cloned().unwrap_or_default();
            match found.last_mut() {
                Some(last) if last.commit == commit && last.first + last.lines.len() == number => {
                    last.lines.push(content.to_owned());
                }
                _ => found.push(Chunk {
                    commit: commit.clone(),
                    title,
                    author,
                    at,
                    first: number,
                    lines: vec![content.to_owned()],
                }),
            }
            continue;
        }
        let mut words = line.splitn(2, ' ');
        let (key, rest) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
        if key.len() == 40 && key.bytes().all(|it| it.is_ascii_hexdigit()) {
            commit = key.to_owned();
            number = rest.split(' ').nth(1).and_then(|it| it.parse().ok()).unwrap_or(number + 1);
            known.entry(commit.clone()).or_default();
            continue;
        }
        let Some(about) = known.get_mut(&commit) else { continue };
        match key {
            "summary" => about.0 = rest.to_owned(),
            "author" => about.1 = rest.to_owned(),
            "author-time" => about.2 = rest.parse().unwrap_or_default(),
            _ => {}
        }
    }
    (found, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_becomes_chunks_of_lines() {
        let one = "a".repeat(40);
        let two = "b".repeat(40);
        let porcelain = format!(
            "{one} 1 1 2\nauthor Ann\nauthor-time 100\nsummary First\nfilename f\n\tfn main() {{\n\
             {one} 2 2\n\t}}\n\
             {two} 3 3 1\nauthor Bo\nauthor-time 200\nsummary Second\nfilename f\n\t// more\n\
             {one} 4 4 1\n\tend\n"
        );
        let (found, cut) = chunks(&porcelain, 100);
        assert!(!cut);
        let seen: Vec<_> = found.iter().map(|it| (it.title.as_str(), it.first, it.lines.len())).collect();
        assert_eq!(seen, [("First", 1, 2), ("Second", 3, 1), ("First", 4, 1)]);
        assert_eq!((found[1].author.as_str(), found[1].at), ("Bo", 200));
        assert_eq!(found[0].lines, ["fn main() {", "}"]);
        let (found, cut) = chunks(&porcelain, 3);
        assert!(cut);
        assert_eq!(found.iter().map(|it| it.lines.len()).sum::<usize>(), 3);
    }
}
