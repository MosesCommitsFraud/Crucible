//! What models cost where the user says so. A model can also count as another one, such as a preview as what it became.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crucible_agent::history::{Answer, History, Tokens};
use crucible_proto::{Account, Failure, KindCosts, Price, Prices, Reason, priced_name};

/// What `price` is for.
const MILLION: f64 = 1_000_000.0;

pub fn check(prices: &Prices) -> Result<(), Failure> {
    let rates = |it: &Price| [Some(it.input), Some(it.output), it.cache_read, it.cache_write];
    let sound = prices.own.iter().all(|(model, price)| {
        !model.trim().is_empty() && rates(price).into_iter().flatten().all(|it| it.is_finite() && it >= 0.0)
    });
    let ends = prices
        .counts_as
        .iter()
        .all(|(model, other)| !model.trim().is_empty() && !other.trim().is_empty() && ends(prices, model));
    if sound && ends { Ok(()) } else { Err(Reason::BadPrices.into()) }
}

/// Whether a model counts as one that counts as nothing else.
fn ends(prices: &Prices, model: &str) -> bool {
    let mut at = model;
    for _ in 0..=prices.counts_as.len() {
        match prices.counts_as.get(at) {
            Some(next) => at = next,
            None => return true,
        }
    }
    false
}

/// The names a model goes by: the one in the prices of its maker, as the window shows it, and the agent's own.
pub struct Named<'a> {
    known: Cow<'a, str>,
    own: &'a str,
}

impl<'a> Named<'a> {
    pub fn of(account: Option<&Account>, model: &'a str) -> Self {
        Self { known: priced_name(account, model), own: model }
    }

    fn find<'b, T>(&self, all: &'b BTreeMap<String, T>) -> Option<&'b T> {
        all.get(&*self.known).or_else(|| all.get(self.own))
    }

    /// What it counts as, where the user says so.
    pub fn counts_as<'b>(&self, prices: &'b Prices) -> Option<&'b str> {
        let mut at = self.find(&prices.counts_as)?;
        for _ in 0..prices.counts_as.len() {
            let Some(next) = prices.counts_as.get(at) else { break };
            at = next;
        }
        Some(at)
    }
}

/// What tokens cost at the price the user set.
fn at(price: &Price, tokens: &Tokens) -> KindCosts {
    let cost = |tokens: u64, rate: f64| tokens as f64 * rate / MILLION;
    let cache_read = cost(tokens.cache_read, price.cache_read.unwrap_or(price.input));
    KindCosts {
        input: cost(tokens.input, price.input),
        output: cost(tokens.output, price.output),
        cache_read,
        cache_write: cost(tokens.cache_write, price.cache_write.unwrap_or(price.input)),
        saved: cost(tokens.cache_read, price.input) - cache_read,
    }
}

pub fn sum(kinds: &KindCosts) -> f64 {
    kinds.input + kinds.output + kinds.cache_read + kinds.cache_write
}

/// What a turn cost in all and by the kind of its tokens. `said` is what the agent itself said about it, which only
/// counts as long as the user says nothing else about its model.
pub fn turn(
    prices: &Prices,
    history: Option<&History>,
    model: Option<&Named>,
    tokens: &Tokens,
    said: Option<f64>,
) -> (Option<f64>, Option<KindCosts>) {
    let Some(model) = model else { return (said, None) };
    let other = model.counts_as(prices);
    if let Some(price) = other.map_or_else(|| model.find(&prices.own), |it| prices.own.get(it)) {
        let kinds = at(price, tokens);
        return (Some(sum(&kinds)), Some(kinds));
    }
    let said = said.filter(|_| other.is_none());
    let kinds = history.and_then(|it| it.kinds(other.unwrap_or(model.own), tokens, said));
    (said.or(kinds.as_ref().map(sum)), kinds)
}

/// The same for an answer in the records of an agent.
pub fn answer(
    prices: &Prices,
    history: &History,
    model: &Named,
    answer: &Answer,
) -> (Option<f64>, Option<KindCosts>) {
    let other = model.counts_as(prices);
    if let Some(price) = other.map_or_else(|| model.find(&prices.own), |it| prices.own.get(it)) {
        let kinds = at(price, &answer.tokens);
        return (Some(sum(&kinds)), Some(kinds));
    }
    let cost = match other {
        Some(other) => (history.price)(&Answer { model: other.into(), cost: None, ..answer.clone() }),
        None => (history.price)(answer),
    };
    let model = other.unwrap_or(&answer.model);
    (cost, cost.and_then(|it| history.kinds(model, &answer.tokens, Some(it))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prices() -> Prices {
        let price = Price { input: 2.0, output: 10.0, cache_read: Some(0.5), cache_write: None };
        let counts_as = [("preview", "beta"), ("beta", "known"), ("other", "listed")];
        Prices {
            own: [("known".to_owned(), price)].into(),
            counts_as: counts_as.map(|(one, other)| (one.to_owned(), other.to_owned())).into(),
        }
    }

    fn named(model: &str) -> Named<'_> {
        Named::of(None, model)
    }

    fn history() -> History {
        History {
            folders: Vec::new(),
            reader: || unreachable!(),
            teller: None,
            price: |it| (&*it.model == "listed").then(|| it.tokens.prompt() as f64),
        }
    }

    #[test]
    fn a_price_of_the_user_counts_more_than_any_other() {
        let tokens =
            Tokens { input: 1_000_000, cache_read: 2_000_000, cache_write: 1_000_000, ..Tokens::default() };
        for model in ["known", "known[1m]", "preview"] {
            let (cost, kinds) = turn(&prices(), None, Some(&named(model)), &tokens, Some(99.0));
            // Without a price of its own, the cache costs as much as what is sent.
            assert_eq!((cost, kinds.unwrap().cache_write, kinds.unwrap().saved), (Some(5.0), 2.0, 3.0));
        }
        assert_eq!(turn(&prices(), None, Some(&named("free")), &tokens, Some(99.0)), (Some(99.0), None));
        assert_eq!(turn(&prices(), None, None, &tokens, None), (None, None));
    }

    #[test]
    fn a_model_that_counts_as_another_costs_what_that_one_does() {
        let tokens = Tokens { input: 3, ..Tokens::default() };
        let (cost, _) = turn(&prices(), Some(&history()), Some(&named("other")), &tokens, Some(99.0));
        assert_eq!(cost, Some(3.0));
        let said = Answer {
            key: 0,
            session: "s".into(),
            at: 0,
            model: "other".into(),
            effort: None,
            folder: None,
            tokens,
            fast: false,
            cost: Some(99.0),
            asked: 1,
        };
        assert_eq!(answer(&prices(), &history(), &named("other"), &said).0, Some(3.0));
        assert_eq!(answer(&Prices::default(), &history(), &named("other"), &said).0, None);
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        assert!(check(&prices()).is_ok() && check(&Prices::default()).is_ok());
        let mut round = prices();
        round.counts_as.insert("known".into(), "preview".into());
        let mut less = prices();
        less.own.insert("less".into(), Price { input: -1.0, ..Price::default() });
        let mut nameless = prices();
        nameless.own.insert(" ".into(), Price::default());
        for wrong in [round, less, nameless] {
            assert_eq!(check(&wrong).unwrap_err().reason, Some(Reason::BadPrices));
        }
    }
}
