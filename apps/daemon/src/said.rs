//! Finds what was said in all threads, and what they used.

use std::collections::HashMap;
use std::path::PathBuf;

use crucible_agent::history::{History, Tokens};
use crucible_proto::{Failure, Reply, Said, SaidLine, Spent, SpentTurn, ThreadId, Time};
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

/// What every turn since then used. The window adds it up, because it knows the threads and their projects.
///
/// `histories` know the prices, by the account they belong to. A turn whose agent named none costs what the API
/// would charge.
pub async fn spent(
    database: PathBuf,
    histories: HashMap<String, History>,
    since: Time,
) -> Result<Reply, Failure> {
    blocking(move || {
        let turns = crucible_store::spent(&database, since).map_err(|error| internal(&error.into()))?;
        let agents = crucible_store::agents(&database).map_err(|error| internal(&error.into()))?;
        let turns = turns.into_iter().filter_map(|turn| {
            let usage = turn.usage?;
            let agent = agents.get(&turn.thread);
            let model = match &turn.using {
                Some(using) => using.model.as_deref(),
                None => agent.and_then(|it| it.1.as_deref()),
            };
            let tokens = Tokens {
                input: usage.input,
                output: usage.output,
                cache_read: usage.cache_read,
                cache_write: usage.cache_write,
                cache_long: 0,
            };
            let history = agent.and_then(|it| histories.get(&it.0));
            let kinds = history.zip(model).and_then(|(it, model)| it.kinds(model, &tokens, usage.cost));
            Some(SpentTurn {
                thread: turn.thread,
                at: turn.started,
                input: usage.input,
                output: usage.output,
                cache_read: usage.cache_read,
                cache_write: usage.cache_write,
                cost: usage.cost.or(kinds.map(|it| it.input + it.output + it.cache_read + it.cache_write)),
                kinds,
                using: turn.using,
                limits: usage.limits,
            })
        });
        Ok(Reply::Spent(Spent { turns: turns.collect() }))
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
    SaidLine { thread: hit.thread, item: hit.item, text: found.unwrap_or_default(), own: hit.own }
}

#[cfg(test)]
mod tests {
    use crucible_proto::ItemId;

    use super::*;

    #[test]
    fn a_hit_shows_the_line_with_the_first_word() {
        let said = |text: &str, words: &[&str]| {
            let hit = Hit { thread: ThreadId::new(), item: ItemId::new(), text: text.into(), own: false };
            line(hit, &words.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>()).text
        };
        assert_eq!(said("Eins\n  Zwei und DREI\nzwei", &["drei", "zwei"]), "Zwei und DREI");
        let late = "Der Puffer wird erst beim nächsten Log geleert.";
        assert_eq!(said(late, &["log"]), "…im nächsten Log geleert.");
        let long = format!("{}Wort", "ä".repeat(200));
        assert_eq!(said(&long, &["wort"]), format!("…{}Wort", "ä".repeat(12)));
    }
}
