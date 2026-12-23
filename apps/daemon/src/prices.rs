//! What models cost where the user says so. A model can also count as another one, such as a preview as what it became.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crucible_agent::history::{Answer, History, Speed, Tokens};
use crucible_proto::{Account, Failure, KindCosts, Price, Prices, Reason, SpeedCosts, Time, priced_name};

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

    /// The name its price is looked for by.
    pub fn priced<'b>(&'b self, prices: &'b Prices) -> &'b str {
        self.counts_as(prices).unwrap_or(self.own)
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

/// What something cost, as far as that is known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    pub all: Option<f64>,
    pub kinds: Option<KindCosts>,
    /// Only where it came faster.
    pub speeds: Option<SpeedCosts>,
}

impl Cost {
    /// At the price of the user, which is the same at any speed.
    fn own(price: &Price, tokens: &Tokens, speed: Speed) -> Self {
        let kinds = at(price, tokens);
        Self { all: Some(sum(&kinds)), kinds: Some(kinds), speeds: None }.at(speed, 1.0)
    }

    /// `faster` is how many times the usual price it was.
    fn at(self, speed: Speed, faster: f64) -> Self {
        let cost = self.all.unwrap_or(0.0);
        let premium = cost * (1.0 - 1.0 / faster);
        let speeds = match speed {
            Speed::Standard => None,
            Speed::Fast => Some(SpeedCosts { fast: cost, premium, ..SpeedCosts::default() }),
            Speed::Ultrafast => Some(SpeedCosts { ultrafast: cost, premium, ..SpeedCosts::default() }),
        };
        Self { speeds, ..self }
    }
}

/// What a turn cost. `said` is what the agent itself said about it, which only
/// counts as long as the user says nothing else about its model.
pub fn turn(
    prices: &Prices,
    history: Option<&History>,
    model: Option<&Named>,
    tokens: &Tokens,
    said: Option<f64>,
    (speed, when): (Speed, Time),
) -> Cost {
    let Some(model) = model else { return Cost { all: said, ..Cost::default() }.at(speed, 1.0) };
    let other = model.counts_as(prices);
    if let Some(price) = other.map_or_else(|| model.find(&prices.own), |it| prices.own.get(it)) {
        return Cost::own(price, tokens, speed);
    }
    let said = said.filter(|_| other.is_none());
    let name = other.unwrap_or(model.own);
    let faster = history.and_then(|it| it.faster(name, speed, when)).unwrap_or(1.0);
    let kinds = |cost| history.and_then(|it| it.kinds(name, tokens, cost));
    let all = said.or_else(|| Some(sum(&kinds(None)?) * faster));
    Cost { all, kinds: kinds(all), speeds: None }.at(speed, faster)
}

/// The same for an answer in the records of an agent.
pub fn answer(prices: &Prices, history: &History, model: &Named, answer: &Answer) -> Cost {
    let other = model.counts_as(prices);
    if let Some(price) = other.map_or_else(|| model.find(&prices.own), |it| prices.own.get(it)) {
        return Cost::own(price, &answer.tokens, answer.speed);
    }
    let cost = match other {
        Some(other) => (history.price)(&Answer { model: other.into(), cost: None, ..answer.clone() }),
        None => (history.price)(answer),
    };
    let model = other.unwrap_or(&answer.model);
    let kinds = cost.and_then(|it| history.kinds(model, &answer.tokens, Some(it)));
    let faster = history.faster(model, answer.speed, answer.at).unwrap_or(1.0);
    Cost { all: cost, kinds, speeds: None }.at(answer.speed, faster)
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

    const USUAL: (Speed, Time) = (Speed::Standard, 0);

    fn named(model: &str) -> Named<'_> {
        Named::of(None, model)
    }

    fn history() -> History {
        History {
            folders: Vec::new(),
            reader: || unreachable!(),
            teller: None,
            price: std::sync::Arc::new(|it| {
                let faster = if it.speed == Speed::Standard { 1.0 } else { 4.0 };
                (&*it.model == "listed").then(|| (it.tokens.prompt() + it.tokens.output) as f64 * faster)
            }),
        }
    }

    #[test]
    fn a_price_of_the_user_counts_more_than_any_other() {
        let tokens =
            Tokens { input: 1_000_000, cache_read: 2_000_000, cache_write: 1_000_000, ..Tokens::default() };
        for model in ["known", "known[1m]", "preview"] {
            let Cost { all, kinds, speeds } =
                turn(&prices(), None, Some(&named(model)), &tokens, Some(99.0), USUAL);
            // Without a price of its own, the cache costs as much as what is sent.
            assert_eq!((all, kinds.unwrap().cache_write, kinds.unwrap().saved), (Some(5.0), 2.0, 3.0));
            assert_eq!(speeds, None);
        }
        let said = turn(&prices(), None, Some(&named("free")), &tokens, Some(99.0), USUAL);
        assert_eq!(said, Cost { all: Some(99.0), ..Cost::default() });
        assert_eq!(turn(&prices(), None, None, &tokens, None, USUAL), Cost::default());
    }

    #[test]
    fn a_model_that_counts_as_another_costs_what_that_one_does() {
        let tokens = Tokens { input: 3, ..Tokens::default() };
        let cost = turn(&prices(), Some(&history()), Some(&named("other")), &tokens, Some(99.0), USUAL);
        assert_eq!(cost.all, Some(3.0));
        let said = Answer {
            key: 0,
            session: "s".into(),
            at: 0,
            model: "other".into(),
            effort: None,
            folder: None,
            tokens,
            speed: Speed::Standard,
            cost: Some(99.0),
            asked: 1,
        };
        assert_eq!(answer(&prices(), &history(), &named("other"), &said).all, Some(3.0));
        assert_eq!(answer(&Prices::default(), &history(), &named("other"), &said).all, None);
    }

    #[test]
    fn what_came_faster_is_told_apart() {
        let tokens = Tokens { input: 3, ..Tokens::default() };
        let of = |model: &str, speed, said| {
            let cost = turn(&prices(), Some(&history()), Some(&named(model)), &tokens, said, (speed, 0));
            let speeds = cost.speeds.map(|it| (it.fast, it.ultrafast, it.premium));
            (cost.all, cost.kinds.map(|it| it.input), speeds)
        };
        assert_eq!(of("listed", Speed::Standard, None), (Some(3.0), Some(3.0), None));
        assert_eq!(of("listed", Speed::Fast, None), (Some(12.0), Some(12.0), Some((12.0, 0.0, 9.0))));
        // What the agent said it cost already is the price of that speed.
        assert_eq!(of("listed", Speed::Ultrafast, Some(8.0)), (Some(8.0), Some(8.0), Some((0.0, 8.0, 6.0))));
        // The user names one price for every speed, and nobody knows that of others.
        assert_eq!(of("known", Speed::Fast, Some(8.0)).2, Some((6e-6, 0.0, 0.0)));
        assert_eq!(of("free", Speed::Fast, Some(8.0)), (Some(8.0), None, Some((8.0, 0.0, 0.0))));
        assert_eq!(of("free", Speed::Fast, None), (None, None, Some((0.0, 0.0, 0.0))));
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
