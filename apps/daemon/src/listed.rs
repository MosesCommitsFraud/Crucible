//! What models cost by the list that LiteLLM keeps for everybody, for those the agents' own prices do not know, such as
//! ones that came after this version. It is only fetched once such a model was used, and nothing is sent for it.

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crucible_agent::history::{Answer, History, Speed};
use crucible_client::Profile;
use crucible_forge::web::{Asked, send_for};
use crucible_proto::Time;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const ADDRESS: &str =
    "https://raw.githubusercontent.com/BerriAI/litellm/main/model_prices_and_context_window.json";
/// What of it is needed, for when it cannot be reached.
const FILE: &str = "model-prices.json";
/// It is a fourth of that. More is something else.
const LARGEST: usize = 32 << 20;
/// How long the user waits for it, and how long it may take.
const PATIENCE: Duration = Duration::from_secs(10);
const LONGEST: Duration = Duration::from_secs(60);
/// How long it is good for.
const FRESH: Time = 24 * 3_600_000;
/// At least this long passes between two attempts.
const APART: Time = 60_000;
/// Those who make models. What others take for the same ones says nothing about the price at the maker.
const MAKERS: &[&str] =
    &["anthropic", "deepseek", "gemini", "meta", "minimax", "mistral", "moonshot", "openai", "xai", "zai"];

/// US dollars for a token.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Rates {
    input: f64,
    output: f64,
    read: f64,
    write: f64,
    /// Kept in the cache for an hour.
    long: f64,
}

impl Rates {
    /// Those whose names end in `suffix`. What is missing costs as much more as the input does, compared to `usual`.
    fn read(entry: &Value, suffix: &str, usual: Option<Self>) -> Option<Self> {
        let named =
            |name: &str| entry[format!("{name}{suffix}")].as_f64().filter(|it| it.is_finite() && *it >= 0.0);
        let input = named("input_cost_per_token")?;
        let times = usual.map(|it| if it.input > 0.0 { input / it.input } else { 1.0 });
        let or = |name: &str, of: fn(Self) -> f64, other: f64| {
            named(name).or_else(|| Some(of(usual?) * times?)).unwrap_or(other)
        };
        let write = or("cache_creation_input_token_cost", |it| it.write, input);
        Some(Self {
            input,
            output: named("output_cost_per_token").or(usual.map(|it| it.output))?,
            read: or("cache_read_input_token_cost", |it| it.read, input),
            write,
            long: or("cache_creation_input_token_cost_above_1hr", |it| it.long, write),
        })
    }

    fn times(self, more: f64) -> Self {
        Self {
            input: self.input * more,
            output: self.output * more,
            read: self.read * more,
            write: self.write * more,
            long: self.long * more,
        }
    }
}

/// By how fast it answers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Speeds {
    usual: Rates,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fast: Option<Rates>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ultrafast: Option<Rates>,
}

impl Speeds {
    fn read(entry: &Value, suffix: &str, usual: Rates) -> Self {
        let times = entry["provider_specific_entry"]["fast"].as_f64().filter(|it| *it > 0.0);
        let fast = match times {
            Some(more) => Some(usual.times(more)),
            None => Rates::read(entry, &format!("{suffix}_priority"), Some(usual)),
        };
        let ultrafast = Rates::read(entry, &format!("{suffix}_ultrafast"), Some(usual));
        Self { usual, fast, ultrafast }
    }

    fn at(&self, speed: Speed) -> Option<Rates> {
        match speed {
            Speed::Standard => Some(self.usual),
            Speed::Fast => self.fast,
            Speed::Ultrafast => self.ultrafast,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Model {
    short: Speeds,
    /// What everything costs once the prompt has more tokens than that, the most first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    long: Vec<(u64, Speeds)>,
}

impl Model {
    fn read(entry: &Value) -> Option<Self> {
        let usual = Rates::read(entry, "", None)?;
        let above = |name: &String| -> Option<u64> {
            let rest = name.strip_prefix("input_cost_per_token_above_")?;
            let (many, rest) = rest.split_once("k_tokens")?;
            matches!(rest, "" | "_priority" | "_ultrafast").then(|| many.parse().ok())?
        };
        let above: HashSet<u64> =
            entry.as_object()?.keys().filter_map(above).filter(|it| *it < 10_000_000).collect();
        let long = above.into_iter().map(|many| {
            let suffix = format!("_above_{many}k_tokens");
            let usual = Rates::read(entry, &suffix, Some(usual)).unwrap_or(usual);
            (many * 1000, Speeds::read(entry, &suffix, usual))
        });
        let mut long: Vec<_> = long.collect();
        long.sort_by_key(|it| std::cmp::Reverse(it.0));
        Some(Self { short: Speeds::read(entry, "", usual), long })
    }

    fn price(&self, answer: &Answer) -> f64 {
        let tokens = &answer.tokens;
        let long = self.long.iter().find(|it| tokens.prompt() > it.0).map(|it| &it.1);
        let speed = answer.speed;
        let rates = long.and_then(|it| it.at(speed)).or(self.short.at(speed));
        let rates = rates.or(long.map(|it| it.usual)).unwrap_or(self.short.usual);
        let kept = tokens.cache_long.min(tokens.cache_write);
        tokens.input as f64 * rates.input
            + tokens.output as f64 * rates.output
            + tokens.cache_read as f64 * rates.read
            + (tokens.cache_write - kept) as f64 * rates.write
            + kept as f64 * rates.long
    }
}

/// Names that stand for no model in particular, so no list has a price for them.
const NO_MODEL: &[&str] = &["", "<synthetic>", "default", "fable", "haiku", "opus", "sonnet"];

type Models = BTreeMap<String, Model>;

/// The models of their makers by their names alone. The list also names them as `maker/model`, and some only stand
/// for another one.
fn models(text: &str) -> Option<Models> {
    let all: serde_json::Map<String, Value> = serde_json::from_str(text).ok()?;
    let own = |name: &str, entry: &Value| {
        let maker = name.split_once('/').map(|it| it.0).or(entry["litellm_provider"].as_str());
        name.matches('/').count() < 2 && maker.is_some_and(|it| MAKERS.contains(&it))
    };
    let bare = |name: &str| name.rsplit('/').next().unwrap_or(name).to_lowercase();
    let mut models = Models::new();
    // One that is named alone comes before the same one below its maker.
    for alone in [true, false] {
        for (name, entry) in
            all.iter().filter(|(name, entry)| name.contains('/') != alone && own(name, entry))
        {
            // It may stand for one that stands for another.
            let mut at = entry;
            for _ in 0..4 {
                match at["alias_of"].as_str().and_then(|it| all.get(it)) {
                    Some(next) if at["input_cost_per_token"].is_null() => at = next,
                    _ => break,
                }
            }
            if let Some(model) = Model::read(at) {
                models.entry(bare(name)).or_insert(model);
            }
        }
    }
    (!models.is_empty()).then_some(models)
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    at: Time,
    models: Models,
    /// Models that it did not know. Another one is a reason to fetch it early, these are not.
    #[serde(default)]
    unheard: HashSet<String>,
}

#[derive(Default)]
struct State {
    /// The file was read.
    opened: bool,
    kept: Arc<Kept>,
    tried: Time,
}

pub struct Listed {
    address: String,
    file: PathBuf,
    state: Mutex<State>,
    /// Something was priced by it since it was fetched, so it has to stay fresh.
    used: Arc<AtomicBool>,
    /// One fetches it at a time.
    turn: tokio::sync::Mutex<()>,
}

impl Listed {
    pub fn new(profile: &Profile) -> Self {
        let (file, turn) = (profile.data().join(FILE), tokio::sync::Mutex::default());
        Self { address: ADDRESS.into(), file, state: Mutex::default(), used: Arc::default(), turn }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if !std::mem::replace(&mut state.opened, true)
            && let Ok(text) = std::fs::read(&self.file)
        {
            state.kept = Arc::new(serde_json::from_slice(&text).unwrap_or_default());
        }
        state
    }

    /// A history that also knows the prices of the list, for models it knows none for itself.
    pub fn with(&self, history: History) -> History {
        let (kept, own) = (self.state().kept.clone(), history.price);
        let used = self.used.clone();
        let price = move |answer: &Answer| {
            own(answer).or_else(|| {
                let model = find(&kept.models, &answer.model)?;
                used.store(true, Ordering::Relaxed);
                Some(model.price(answer))
            })
        };
        History { price: Arc::new(price), ..history }
    }

    /// Fetches the list if that may help models without a price, or if it was needed and is old. Says whether what was
    /// priced before is to be priced anew. A slow connection goes on fetching after that, for the next time.
    pub async fn ask(self: &Arc<Self>, unpriced: &HashSet<String>, now: Time) -> bool {
        let named = |it: &&String| !NO_MODEL.contains(&it.split('[').next().unwrap_or_default());
        let unpriced: Vec<String> = unpriced.iter().filter(named).cloned().collect();
        let (it, wanted) = (self.clone(), unpriced.clone());
        let fetching = tokio::spawn(async move { it.fetch(&wanted, now).await });
        let other = matches!(tokio::time::timeout(PATIENCE, fetching).await, Ok(Ok(true)));
        // Someone else may have fetched it since these were priced.
        let kept = self.state().kept.clone();
        other || unpriced.iter().any(|it| find(&kept.models, it).is_some())
    }

    async fn fetch(&self, unpriced: &[String], now: Time) -> bool {
        let _turn = self.turn.lock().await;
        let due = |state: &State| {
            let kept = &state.kept;
            let new =
                unpriced.iter().any(|it| !kept.unheard.contains(it) && find(&kept.models, it).is_none());
            let old = now.saturating_sub(kept.at) >= FRESH;
            let needed = !unpriced.is_empty() || self.used.load(Ordering::Relaxed);
            needed && (new || old) && now.saturating_sub(state.tried) >= APART
        };
        {
            let mut state = self.state();
            if !due(&state) {
                return false;
            }
            state.tried = now;
        }
        let asked = Asked { method: "GET", url: &self.address, headers: &[], body: None };
        let answer = send_for(asked, LONGEST).await.ok().filter(|it| it.status == 200);
        let new = answer.filter(|it| it.text.len() <= LARGEST).and_then(|it| models(&it.text));
        let Some(models) = new else {
            log::info!("the list with the prices of models could not be read");
            return false;
        };
        self.used.store(false, Ordering::Relaxed);
        let mut state = self.state();
        let unheard = state.kept.unheard.iter().chain(unpriced).filter(|it| find(&models, it).is_none());
        let unheard = unheard.cloned().collect();
        let other = state.kept.models != models;
        state.kept = Arc::new(Kept { at: now, models, unheard });
        let written = serde_json::to_vec(&*state.kept).map_err(Into::into);
        if let Err(error) = written.and_then(|it| std::fs::write(&self.file, it)) {
            log::warn!("the prices of models are not kept: {error}");
        }
        other
    }
}

/// By its name without its maker, the size of its context and its date.
fn find<'a>(models: &'a Models, name: &str) -> Option<&'a Model> {
    let name = name.split('[').next()?.rsplit('/').next()?.to_lowercase();
    let is_date = |it: &str| it.len() == 8 && it.bytes().all(|it| it.is_ascii_digit());
    let undated = name.rsplit_once('-').filter(|it| is_date(it.1)).map(|it| it.0);
    models.get(&name).or_else(|| models.get(undated?))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use crucible_agent::history::Tokens;

    use super::*;

    /// Made up, in the form of the list.
    const LIST: &str = r#"{
        "sample_spec": { "input_cost_per_token": 9.0, "output_cost_per_token": 9.0 },
        "new-1": { "litellm_provider": "openai", "input_cost_per_token": 2e-6, "output_cost_per_token": 1e-5,
            "cache_read_input_token_cost": 1e-6, "cache_creation_input_token_cost": 3e-6,
            "input_cost_per_token_priority": 4e-6, "output_cost_per_token_priority": 3e-5,
            "input_cost_per_token_above_100k_tokens": 4e-6, "output_cost_per_token_above_100k_tokens": 2e-5 },
        "openai/new-1": { "input_cost_per_token": 5e-6, "output_cost_per_token": 5e-6 },
        "reseller/other-1": { "input_cost_per_token": 5e-6, "output_cost_per_token": 5e-6 },
        "xai/new-2": { "input_cost_per_token": 1e-6, "output_cost_per_token": 2e-6,
            "provider_specific_entry": { "fast": 3 } },
        "xai/new-latest": { "alias_of": "xai/new-2" },
        "xai/free": { "litellm_provider": "xai" }
    }"#;

    fn answer(model: &str, speed: Speed, tokens: Tokens) -> Answer {
        let (session, model) = ("s".into(), model.into());
        let (key, at, effort, folder, cost, asked) = (0, 0, None, None, None, 0);
        Answer { key, session, at, model, effort, folder, tokens, speed, cost, asked }
    }

    #[test]
    fn the_list_says_what_a_new_model_costs() {
        let models = models(LIST).unwrap();
        assert_eq!(
            models.keys().collect::<Vec<_>>(),
            ["new-1", "new-2", "new-latest"],
            "only those of makers"
        );
        // In millionths of a dollar.
        let cost = |name: &str, speed, tokens| {
            find(&models, name).map(|it| (it.price(&answer(name, speed, tokens)) * 1e6).round() as u64)
        };
        let tokens = Tokens {
            input: 10,
            output: 10,
            cache_read: 10,
            cache_write: 10,
            cache_long: 4,
            ..Tokens::default()
        };
        assert_eq!(cost("new-1", Speed::Standard, tokens), Some(20 + 100 + 10 + 30));
        assert_eq!(cost("maker/New-1-20261224[1m]", Speed::Standard, tokens), Some(160));
        assert_eq!(
            cost("new-1", Speed::Fast, tokens),
            Some(40 + 300 + 20 + 60),
            "what is missing grows as well"
        );
        // Everything costs more once the prompt is long, faster ones as far as that is known.
        let long = Tokens { input: 200_000, output: 10, ..Tokens::default() };
        assert_eq!(cost("new-1", Speed::Standard, long), Some(800_000 + 200));
        assert_eq!(cost("new-1", Speed::Fast, long), Some(800_000 + 300));
        assert_eq!(cost("new-latest", Speed::Fast, tokens), Some(30 + 60 + 30 + 30));
        assert_eq!(
            (cost("other-1", Speed::Standard, tokens), cost("free", Speed::Standard, tokens)),
            (None, None)
        );
        assert!(super::models("{}").is_none() && super::models("<html>").is_none());
    }

    #[tokio::test]
    async fn the_list_is_only_fetched_for_a_model_without_a_price() {
        let folder = tempfile::tempdir().unwrap();
        let profile = Profile::new(folder.path().join("data"));
        std::fs::create_dir_all(profile.data()).unwrap();
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/list", server.local_addr().unwrap());
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = asked.clone();
        std::thread::spawn(move || {
            for mut stream in server.incoming().flatten() {
                count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let _ = stream.read(&mut [0; 4096]);
                let head =
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", LIST.len());
                let _ = stream.write_all(format!("{head}{LIST}").as_bytes());
            }
        });
        let asked = || asked.load(std::sync::atomic::Ordering::SeqCst);
        let listed = Arc::new(Listed { address, ..Listed::new(&profile) });
        let names = |names: &[&str]| names.iter().map(|it| (*it).to_owned()).collect::<HashSet<_>>();
        let history = || History {
            folders: Vec::new(),
            reader: || unreachable!(),
            price: Arc::new(|it| (&*it.model == "known").then_some(7.0)),
            teller: None,
        };
        let price = |of: &Listed, name: &str| {
            (of.with(history()).price)(&answer(
                name,
                Speed::Standard,
                Tokens { input: 1, ..Tokens::default() },
            ))
        };
        let start = 100 * FRESH;
        assert!(!listed.ask(&names(&[]), start).await);
        assert_eq!((asked(), price(&listed, "new-1")), (0, None), "every model has a price");
        assert!(!listed.ask(&names(&["<synthetic>", "opus[1m]"]), start).await);
        assert_eq!(asked(), 0, "these are no models");
        assert!(listed.ask(&names(&["new-1", "secret"]), start).await);
        assert!(listed.ask(&names(&["new-1"]), start).await, "it is known by now");
        assert_eq!((asked(), price(&listed, "new-1"), price(&listed, "known")), (1, Some(2e-6), Some(7.0)));
        // One that is not on the list either is looked for again only with a newer list.
        let again = Arc::new(Listed { address: listed.address.clone(), ..Listed::new(&profile) });
        for of in [&listed, &again] {
            assert!(!of.ask(&names(&["secret"]), start + APART).await);
            assert_eq!(asked(), 1);
        }
        assert!(!listed.ask(&names(&["secret", "later"]), start + APART).await);
        assert_eq!(asked(), 2);
        assert!(!listed.ask(&names(&["later"]), start + APART + 1).await);
        assert!(!listed.ask(&names(&["later"]), start + APART + FRESH).await);
        assert_eq!(asked(), 3);
        // What was priced by it is priced anew once it is old.
        assert_eq!(price(&listed, "new-1"), Some(2e-6));
        assert!(!listed.ask(&names(&[]), start + 2 * FRESH).await);
        assert_eq!(asked(), 3, "it is not");
        listed.ask(&names(&[]), start + APART + 2 * FRESH).await;
        assert_eq!(asked(), 4);
        // The next start knows it without asking.
        assert_eq!(price(&Listed::new(&profile), "new-1"), Some(2e-6));
    }
}
