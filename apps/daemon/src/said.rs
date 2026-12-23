//! Finds what was said in all threads, and what they used.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crucible_agent::history::{History, Speed, Tokens};
use crucible_proto::{Account, Failure, Prices, Reply, Said, SaidLine, Spent, SpentTurn, ThreadId, Time};
use crucible_store::{Hit, plain};

use crate::files::{Part, around, blocking, internal};
use crate::prices::{self, Named};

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
/// `histories` know what the API charges, by the account they belong to, which a turn costs whose agent named
/// nothing. `prices` are those of the user. Also says which models have none.
pub async fn spent(
    database: PathBuf,
    histories: HashMap<String, (Account, History)>,
    prices: Prices,
    since: Time,
) -> Result<(Reply, HashSet<String>), Failure> {
    blocking(move || {
        let mut unpriced = HashSet::new();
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
                thinking: usage.thinking,
                cache_read: usage.cache_read,
                cache_write: usage.cache_write,
                cache_long: 0,
            };
            let source = agent.and_then(|it| histories.get(&it.0));
            let model = model.map(|it| Named::of(source.map(|it| &it.0), it));
            let history = source.map(|it| &it.1);
            let speed = Speed::of(turn.using.as_ref().and_then(|it| it.speed.as_deref()));
            let at = (speed, turn.started);
            let cost = prices::turn(&prices, history, model.as_ref(), &tokens, usage.cost, at);
            if let (None, Some(_), Some(model)) = (cost.all, source, &model) {
                unpriced.insert(model.priced(&prices).to_owned());
            }
            let counts_as = model.and_then(|it| it.counts_as(&prices)).map(str::to_owned);
            Some(SpentTurn {
                thread: turn.thread,
                at: turn.started,
                input: usage.input,
                output: usage.output,
                thinking: usage.thinking,
                cache_read: usage.cache_read,
                cache_write: usage.cache_write,
                cost: cost.all,
                kinds: cost.kinds,
                speeds: cost.speeds,
                counts_as,
                using: turn.using,
                limits: usage.limits,
            })
        });
        let turns = turns.collect();
        Ok((Reply::Spent(Spent { turns }), unpriced))
    })
    .await
}

/// The first line with any of the words.
fn line(hit: Hit, words: &[String]) -> SaidLine {
    let words: Vec<String> = words.iter().map(|it| plain(it)).collect();
    let found = hit.text.lines().find_map(|line| {
        let lower = plain(line);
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
        assert_eq!(said("Tee\nZwei Cafés", &["cafe"]), "Zwei Cafés");
        assert_eq!(said("Tee\nZwei Cafes", &["café"]), "Zwei Cafes");
        let late = "Der Puffer wird erst beim nächsten Log geleert.";
        assert_eq!(said(late, &["log"]), "…im nächsten Log geleert.");
        let long = format!("{}Wort", "ä".repeat(200));
        assert_eq!(said(&long, &["wort"]), format!("…{}Wort", "ä".repeat(12)));
    }
}
