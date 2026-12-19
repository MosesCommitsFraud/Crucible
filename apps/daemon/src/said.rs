//! Finds what was said in all threads.

use std::path::PathBuf;

use crucible_proto::{Failure, Reply, Said, SaidLine, ThreadId};
use crucible_store::Hit;

use crate::files::{Part, around, blocking, internal};

/// Nobody looks through more messages with the same words, and not through more of the same thread.
const MOST: (usize, usize) = (100, 3);
/// The sidebar is narrow, so the words have to be near the beginning.
const SHOWN: Part = Part { most: 160, front: 24, before: 12 };

pub async fn search(database: PathBuf, words: &str, among: Option<Vec<ThreadId>>) -> Result<Reply, Failure> {
    let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
    blocking(move || {
        let (most, each) = MOST;
        let (hits, cut) = crucible_store::search(&database, &words, among.as_deref(), most, each)
            .map_err(|error| internal(&error.into()))?;
        let lines = hits.into_iter().map(|it| line(it, &words)).collect();
        Ok(Reply::Said(Said { lines, cut }))
    })
    .await
}

/// The first line with any of the words.
fn line(hit: Hit, words: &[String]) -> SaidLine {
    let found = hit.text.lines().find_map(|line| {
        let lower = line.to_lowercase();
        let word = words.iter().filter_map(|it| Some((lower.find(it.as_str())?, it))).min()?.1;
        Some(around(line, word, SHOWN))
    });
    SaidLine { thread: hit.thread, item: hit.item, text: found.unwrap_or_default() }
}

#[cfg(test)]
mod tests {
    use crucible_proto::ItemId;

    use super::*;

    #[test]
    fn a_hit_shows_the_line_with_the_first_word() {
        let said = |text: &str, words: &[&str]| {
            let hit = Hit { thread: ThreadId::new(), item: ItemId::new(), text: text.into() };
            line(hit, &words.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>()).text
        };
        assert_eq!(said("Eins\n  Zwei und DREI\nzwei", &["drei", "zwei"]), "Zwei und DREI");
        let late = "Der Puffer wird erst beim nächsten Log geleert.";
        assert_eq!(said(late, &["log"]), "…im nächsten Log geleert.");
        let long = format!("{}Wort", "ä".repeat(200));
        assert_eq!(said(&long, &["wort"]), format!("…{}Wort", "ä".repeat(12)));
    }
}
