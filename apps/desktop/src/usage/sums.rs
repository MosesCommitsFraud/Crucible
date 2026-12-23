//! Adds up what was used, by when it was and by what caused it.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use crucible_proto::{Account, KindCosts, SpeedCosts, SpentTurn, ThreadId, Time, Use};

use super::Measure;
use super::figures::Slots;

/// Where something was used.
#[derive(Clone, Copy)]
pub enum Place<'a> {
    Here(&'a SpentTurn),
    /// Without Crucible.
    Elsewhere(&'a Use),
}

/// What was used at a time, by one turn or in one hour without Crucible.
#[derive(Clone, Copy)]
pub struct Used<'a> {
    pub at: Time,
    pub turns: usize,
    pub input: u64,
    pub output: u64,
    pub thinking: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub cost: Option<f64>,
    pub kinds: Option<KindCosts>,
    pub speeds: Option<SpeedCosts>,
    /// The other computer it was on, if it was not this one.
    pub home: Option<&'a str>,
    /// Whose it was. Nobody knows once the thread is deleted.
    pub account: Option<&'a Account>,
    pub place: Place<'a>,
}

impl<'a> Used<'a> {
    pub fn turn(it: &'a SpentTurn, home: Option<&'a str>, account: Option<&'a Account>) -> Self {
        let SpentTurn { at, input, output, thinking, cache_read, cache_write, cost, kinds, speeds, .. } = *it;
        let place = Place::Here(it);
        Self {
            at,
            turns: 1,
            input,
            output,
            thinking,
            cache_read,
            cache_write,
            cost,
            kinds,
            speeds,
            home,
            account,
            place,
        }
    }

    pub fn outside(it: &'a Use, home: Option<&'a str>, account: Option<&'a Account>) -> Self {
        let Use { at, input, output, thinking, cache_read, cache_write, cost, kinds, speeds, .. } = *it;
        let (turns, place) = (it.turns as usize, Place::Elsewhere(it));
        Self {
            at,
            turns,
            input,
            output,
            thinking,
            cache_read,
            cache_write,
            cost,
            kinds,
            speeds,
            home,
            account,
            place,
        }
    }

    pub fn provider(&self) -> &'a str {
        self.account.map_or("", |it| it.provider.as_str())
    }

    fn tokens(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }
}

/// What a number of turns used together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sum {
    pub turns: usize,
    pub input: u64,
    pub output: u64,
    pub thinking: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub cost: f64,
    pub kinds: KindCosts,
    /// What of the cost was for answers that came faster.
    pub speeds: SpeedCosts,
    /// What of the cost belongs to no kind of token, because the prices are not known.
    pub unsplit: f64,
    /// Some of what was read from the cache has a known price, and some has none.
    pub saved_known: bool,
    pub saved_unknown: bool,
    /// Turns that do not say what they cost, and their tokens.
    pub unpriced: usize,
    pub unpriced_tokens: u64,
}

impl Sum {
    fn add(&mut self, used: &Used) {
        self.turns += used.turns;
        self.input += used.input;
        self.output += used.output;
        self.thinking += used.thinking;
        match used.kinds {
            _ if used.cache_read == 0 => {}
            Some(_) => self.saved_known = true,
            None => self.saved_unknown = true,
        }
        self.cache_read += used.cache_read;
        self.cache_write += used.cache_write;
        let Some(cost) = used.cost else {
            self.unpriced += used.turns;
            self.unpriced_tokens += used.tokens();
            return;
        };
        self.cost += cost;
        self.speeds += used.speeds.unwrap_or_default();
        let Some(kinds) = used.kinds else {
            self.unsplit += cost;
            return;
        };
        self.kinds.input += kinds.input;
        self.kinds.output += kinds.output;
        self.kinds.cache_read += kinds.cache_read;
        self.kinds.cache_write += kinds.cache_write;
        self.kinds.saved += kinds.saved;
    }

    pub fn of<'a>(used: impl IntoIterator<Item = &'a Used<'a>>) -> Self {
        let mut sum = Self::default();
        used.into_iter().for_each(|it| sum.add(it));
        sum
    }

    /// Several sums as one.
    pub fn all<'a>(sums: impl IntoIterator<Item = &'a Self>) -> Self {
        sums.into_iter().fold(Self::default(), |all, it| Self {
            turns: all.turns + it.turns,
            input: all.input + it.input,
            output: all.output + it.output,
            thinking: all.thinking + it.thinking,
            saved_known: all.saved_known || it.saved_known,
            saved_unknown: all.saved_unknown || it.saved_unknown,
            cache_read: all.cache_read + it.cache_read,
            cache_write: all.cache_write + it.cache_write,
            cost: all.cost + it.cost,
            unpriced: all.unpriced + it.unpriced,
            unpriced_tokens: all.unpriced_tokens + it.unpriced_tokens,
            ..all
        })
    }

    pub fn tokens(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }

    pub fn amount(&self, measure: Measure) -> f64 {
        match measure {
            Measure::Cost => self.cost,
            Measure::Tokens => self.tokens() as f64,
        }
    }

    /// Whether nobody knows what any of it cost.
    pub fn unknown_cost(&self) -> bool {
        self.unpriced > 0 && self.unpriced == self.turns
    }
}

/// In how many conversations it was.
pub fn sessions<'a>(used: impl IntoIterator<Item = &'a Used<'a>>) -> usize {
    #[derive(PartialEq, Eq, Hash)]
    enum Session {
        Thread(ThreadId),
        Elsewhere(u64),
    }
    let mut seen = HashSet::new();
    for it in used {
        match it.place {
            Place::Here(turn) => {
                seen.insert((it.home, Session::Thread(turn.thread)));
            }
            Place::Elsewhere(outside) => {
                seen.extend(outside.sessions.iter().map(|session| (it.home, Session::Elsewhere(*session))));
            }
        }
    }
    seen.len()
}

/// One sum for each hour or day, the oldest first.
pub fn by_slot<'a>(used: impl IntoIterator<Item = &'a Used<'a>>, slots: &Slots) -> Vec<Sum> {
    let mut sums = vec![Sum::default(); slots.count];
    for it in used {
        if let Some(at) = slots.place(it.at) {
            sums[at].add(it);
        }
    }
    sums
}

/// Each cause with what it used, the largest first. Equal ones stay in the order in which they first worked.
pub fn caused<K: Eq + Hash + Clone>(
    used: &[Used],
    measure: Measure,
    key: impl Fn(&Used) -> K,
) -> Vec<(K, Sum)> {
    let mut places: HashMap<K, usize> = HashMap::new();
    let mut sums: Vec<(K, Sum)> = Vec::new();
    for it in used {
        let key = key(it);
        let at = *places.entry(key.clone()).or_insert_with(|| {
            sums.push((key, Sum::default()));
            sums.len() - 1
        });
        sums[at].1.add(it);
    }
    // What has no price is told apart by its tokens.
    sums.sort_by(|(_, one), (_, other)| {
        let by = |measure| other.amount(measure).total_cmp(&one.amount(measure));
        by(measure).then_with(|| by(Measure::Tokens))
    });
    sums
}

#[cfg(test)]
mod tests {
    use rune::LocalTime;

    use super::super::{DAY, HOUR, Period};
    use super::*;

    fn turn(thread: ThreadId, at: Time, tokens: u64, cost: Option<f64>) -> SpentTurn {
        let limits = Vec::new();
        SpentTurn {
            using: None,
            counts_as: None,
            thread,
            at,
            input: tokens,
            output: 0,
            thinking: 0,
            cache_read: 0,
            cache_write: 0,
            cost,
            kinds: None,
            speeds: None,
            limits,
        }
    }

    #[test]
    fn turns_are_summed_by_time_and_by_cause() {
        let (one, other) = (ThreadId::new(), ThreadId::new());
        let now = 100 * DAY + 12 * HOUR;
        let split = KindCosts { input: 1.0, saved: 3.0, ..KindCosts::default() };
        let turns = [
            turn(one, now - 8 * DAY, 1_000, Some(9.0)),
            SpentTurn { kinds: Some(split), ..turn(one, now - 2 * DAY - HOUR, 100, Some(1.0)) },
            turn(other, now - 2 * DAY - 2 * HOUR, 50, None),
            turn(other, now - HOUR / 2, 400, Some(0.5)),
        ];
        let slots = |period| Slots::in_zone(period, now, |it| LocalTime::at_offset(it, 0));
        let within = |period| {
            let turns = turns.iter().map(|it| Used::turn(it, None, None));
            turns.filter(|it| slots(period).place(it.at).is_some()).collect::<Vec<_>>()
        };
        let week = within(Period::Week);
        assert_eq!(week.len(), 3, "the oldest is before the week");
        let total = Sum::of(&week);
        assert_eq!((total.turns, total.tokens(), total.cost), (3, 550, 1.5));
        assert_eq!((total.unpriced, total.unpriced_tokens, total.unknown_cost()), (1, 50, false));
        assert_eq!((total.kinds, total.unsplit), (split, 0.5));
        assert_eq!(sessions(&week), 2);

        // What came faster is told apart, without what has no price.
        let faster = SpeedCosts { fast: 0.5, premium: 0.25, ..SpeedCosts::default() };
        let fast = |at: usize| Used { speeds: Some(faster), ..Used::turn(&turns[at], None, None) };
        assert_eq!(Sum::of(&[fast(3), fast(2)]).speeds, faster);

        // What the cache saved is only known where the price of each kind is.
        let cached = |kinds| Used { cache_read: 5, kinds, ..Used::turn(&turns[2], None, None) };
        let known = |used: &[Used]| (Sum::of(used).saved_known, Sum::of(used).saved_unknown);
        assert_eq!(known(&week), (false, false), "nothing came from the cache");
        assert_eq!(known(&[cached(None)]), (false, true));
        assert_eq!(known(&[cached(None), cached(Some(split))]), (true, true));

        // The latest is the last one.
        let days = by_slot(&week, &slots(Period::Week));
        assert_eq!(days.iter().map(Sum::tokens).collect::<Vec<_>>(), [0, 0, 0, 0, 150, 0, 400]);
        let hours = by_slot(&within(Period::Day), &slots(Period::Day));
        assert_eq!((hours.len(), hours[23].tokens()), (24, 400));

        // The largest first, by what is counted.
        let thread = |it: &Used| if let Place::Here(it) = it.place { it.thread } else { panic!() };
        let by_cost = caused(&week, Measure::Cost, thread);
        assert_eq!(by_cost.iter().map(|it| it.0).collect::<Vec<_>>(), [one, other]);
        let by_tokens = caused(&week, Measure::Tokens, thread);
        assert_eq!(by_tokens.iter().map(|it| it.0).collect::<Vec<_>>(), [other, one]);
    }
}
