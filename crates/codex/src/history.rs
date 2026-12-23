//! What Codex's own records of its conversations say about use.

use std::sync::Arc;

use crucible_agent::history::{Answer, Found, Reader, Speed, Tokens, key, shared, time};
use crucible_proto::Time;
use serde::Deserialize;

/// US dollars for a million tokens: input, read from the cache, written to it for half an hour, output. From
/// <https://developers.openai.com/api/docs/pricing>, 2026-12-20. What it names no price for costs as input.
const PRICES: &[(&str, [f64; 4])] = &[
    ("gpt-6.3-astra", [8.0, 0.4, 10.0, 40.0]),
    ("gpt-6.2-astra", [8.0, 0.4, 10.0, 40.0]),
    ("gpt-6-astra", [10.0, 1.0, 12.5, 50.0]),
    ("gpt-6.2-sol", [2.0, 0.1, 2.5, 10.0]),
    ("gpt-6.1-sol", [2.0, 0.1, 2.5, 10.0]),
    ("gpt-6-sol", [2.0, 0.2, 2.5, 10.0]),
    ("gpt-6.1-terra", [1.0, 0.05, 1.25, 5.0]),
    ("gpt-6-luna", [0.1, 0.01, 0.125, 0.5]),
    ("gpt-5.6-sol", [5.0, 0.5, 6.25, 30.0]),
    ("gpt-5.6-terra", [2.0, 0.2, 2.5, 12.0]),
    ("gpt-5.6-luna", [0.2, 0.02, 0.25, 1.2]),
    ("gpt-5.5", [5.0, 0.5, 5.0, 30.0]),
    ("gpt-5.4", [2.5, 0.25, 2.5, 15.0]),
    ("gpt-5.4-mini", [0.75, 0.075, 0.75, 4.5]),
    ("gpt-5.4-nano", [0.2, 0.02, 0.2, 1.25]),
    ("gpt-5.3-codex", [1.75, 0.175, 1.75, 14.0]),
    ("gpt-5.2", [1.75, 0.175, 1.75, 14.0]),
    ("gpt-5.1", [1.25, 0.125, 1.25, 10.0]),
];
/// Above this many tokens in the prompt, models with a long context cost twice as much, and their output half
/// as much again.
const LONG: u64 = 272_000;
const SHORT: &[&str] = &["gpt-5.4-mini", "gpt-5.4-nano", "gpt-5.3-codex", "gpt-5.2", "gpt-5.1"];

/// Ultrafast answers of these cost half of what they will from then on, after 2027-02-28 in California.
const CHEAPER: (&[&str], Time) = (&["gpt-6.2-astra", "gpt-6.2-sol"], 1_803_888_000_000);

/// How many times the usual price a model costs.
fn faster(model: &str, speed: Speed, at: Time) -> f64 {
    match speed {
        Speed::Standard => 1.0,
        Speed::Fast if model == "gpt-5.5" => 2.5,
        Speed::Fast => 2.0,
        Speed::Ultrafast if CHEAPER.0.contains(&model) && at < CHEAPER.1 => 3.0,
        Speed::Ultrafast => 6.0,
    }
}

pub fn price(answer: &Answer) -> Option<f64> {
    let model = &*answer.model;
    let [input, read, write, output] = PRICES.iter().find(|it| it.0 == model)?.1;
    let tokens = &answer.tokens;
    let long = tokens.prompt() > LONG && !SHORT.contains(&model);
    let (sent, said) = if long { (2.0, 1.5) } else { (1.0, 1.0) };
    let prompt =
        tokens.input as f64 * input + tokens.cache_read as f64 * read + tokens.cache_write as f64 * write;
    let sum = prompt * sent + tokens.output as f64 * output * said;
    Some(sum * faster(model, answer.speed, answer.at) / 1_000_000.0)
}

#[derive(Deserialize)]
struct Line {
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: String,
    payload: Payload,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Payload {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    turn_id: Option<String>,
    response_id: Option<String>,
    forked_from_id: Option<String>,
    source: Option<serde_json::Value>,
    thread_settings: Option<Settings>,
    info: Option<Info>,
    usage: Option<Count>,
}

#[derive(Deserialize)]
struct Settings {
    service_tier: Option<String>,
}

#[derive(Deserialize)]
struct Info {
    last_token_usage: Option<Count>,
    total_token_usage: Option<Count>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Hash, PartialEq, Eq)]
#[serde(default)]
struct Count {
    input_tokens: u64,
    cached_input_tokens: u64,
    cache_write_input_tokens: u64,
    output_tokens: u64,
    reasoning_output_tokens: u64,
}

impl Count {
    fn tokens(self) -> Tokens {
        // What was read from the cache and written to it is part of the input here.
        let cached = self.cached_input_tokens + self.cache_write_input_tokens;
        Tokens {
            input: self.input_tokens.saturating_sub(cached),
            output: self.output_tokens,
            thinking: self.reasoning_output_tokens.min(self.output_tokens),
            cache_read: self.cached_input_tokens,
            cache_write: self.cache_write_input_tokens,
            cache_long: 0,
        }
    }
}

/// A conversation that branched off begins with copies of the old one, written down in one go. Nobody gets an
/// answer that fast.
const COPIED: Time = 1000;

#[derive(Default)]
pub struct Codex {
    /// The conversation that started this one, if an agent did, else its own.
    session: Option<Arc<str>>,
    inner: bool,
    folder: Option<Arc<str>>,
    model: Option<Arc<str>>,
    effort: Option<Arc<str>>,
    speed: Speed,
    turn: Option<String>,
    /// Messages of the user that nothing answered yet.
    asked: u32,
    /// When the last copied line was written, while there are any.
    copying: Option<Time>,
    /// Everything so far, as it was last told, and when.
    total: Option<Count>,
    told: Time,
    last: Option<Count>,
    /// Each answer is told by its id, so the sums say nothing new.
    by_id: bool,
}

impl Codex {
    fn copied(&mut self, at: Time) -> bool {
        self.copying = self.copying.filter(|it| at.saturating_sub(*it) < COPIED).map(|_| at);
        self.copying.is_some()
    }

    fn answer(&mut self, key: u64, at: Time, count: Count, found: &mut Found) {
        let Some(model) = self.model.clone() else { return };
        found.add(Answer {
            key,
            session: self.session.clone().unwrap_or_default(),
            at,
            model,
            effort: self.effort.clone(),
            folder: self.folder.clone(),
            tokens: count.tokens(),
            speed: self.speed,
            cost: None,
            asked: std::mem::take(&mut self.asked),
        });
    }

    fn begin(&mut self, payload: &Payload, at: Option<Time>) {
        // Later ones are copied from the conversation this one branched off from.
        if self.session.is_some() {
            return;
        }
        let source = payload.source.as_ref();
        let parent = source.and_then(|it| it["subagent"]["thread_spawn"]["parent_thread_id"].as_str());
        if parent.is_some() || payload.forked_from_id.is_some() {
            self.copying = at;
        }
        self.inner = parent.is_some();
        self.session = Some(parent.or(payload.id.as_deref()).unwrap_or_default().into());
        self.folder = payload.cwd.as_deref().map(Into::into);
    }

    fn turn(&mut self, payload: Payload, at: Option<Time>) {
        self.by_id = false;
        if let Some(model) = payload.model.as_deref().filter(|it| !it.is_empty()) {
            shared(&mut self.model, model);
        }
        self.effort = payload.effort.as_deref().map(|it| shared(&mut self.effort, it));
        if let Some(folder) = payload.cwd.as_deref() {
            shared(&mut self.folder, folder);
        }
        // The same turn says it again when something about it changes.
        let again = payload.turn_id.is_some() && payload.turn_id == self.turn;
        self.turn = payload.turn_id;
        if !at.is_some_and(|it| self.copied(it)) && !self.inner && !again {
            self.asked += 1;
        }
    }

    /// Of what is counted, one part is the last answer, the other everything until then.
    fn count(&mut self, at: Time, info: &Info, found: &mut Found) {
        let (last, total) = (info.last_token_usage, info.total_token_usage);
        // An old state may be told again.
        if total.is_some() && (total == self.total || at < self.told) {
            return;
        }
        let again = total.is_none() && last == self.last;
        self.total = total.or(self.total);
        self.told = at;
        self.last = last;
        let Some(last) = last.filter(|it| it.input_tokens + it.output_tokens > 0 && !again) else { return };
        if !self.by_id {
            // Where a conversation was moved to another folder, both say the same at the same time.
            self.answer(key((&self.session, at, last, total)), at, last, found);
        }
    }
}

impl Reader for Codex {
    fn marks(&self) -> &'static [&'static str] {
        &[
            "\"token_count\"",
            "\"token_usage_record\"",
            "\"turn_context\"",
            "\"thread_settings_applied\"",
            "\"session_meta\"",
        ]
    }

    fn read(&mut self, line: &str, found: &mut Found) {
        let Ok(Line { timestamp, kind, payload }) = serde_json::from_str(line) else { return };
        let at = timestamp.as_deref().and_then(time);
        match (kind.as_str(), payload.kind.as_deref()) {
            ("session_meta", _) => self.begin(&payload, at),
            ("turn_context", _) => self.turn(payload, at),
            ("token_usage_record", _) => {
                let (Some(at), Some(count), Some(id)) = (at, payload.usage, payload.response_id) else {
                    return;
                };
                if !self.copied(at) {
                    self.by_id = true;
                    self.answer(key((&self.session, id)), at, count, found);
                }
            }
            (_, Some("thread_settings_applied")) => {
                let tier = payload.thread_settings.and_then(|it| it.service_tier);
                self.speed = Speed::of(tier.as_deref());
            }
            (_, Some("token_count")) => {
                let (Some(at), Some(info)) = (at, payload.info) else { return };
                if self.copied(at) {
                    self.total = info.total_token_usage.or(self.total);
                    self.told = at;
                    self.last = info.last_token_usage;
                } else {
                    self.count(at, &info, found);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn read(lines: &[(u64, &str, Value)]) -> Vec<Answer> {
        let (mut codex, mut found) = (Codex::default(), Found::default());
        for (second, kind, payload) in lines {
            let at = format!("2026-12-20T10:{:02}:{:02}.000Z", second / 60, second % 60);
            let line = json!({ "timestamp": at, "type": kind, "payload": payload }).to_string();
            codex.read(&line, &mut found);
        }
        found.answers().to_vec()
    }

    fn count(output: u64) -> Value {
        json!({ "input_tokens": 100, "cached_input_tokens": 60, "output_tokens": output })
    }

    fn told(last: u64, total: u64) -> Value {
        let info = json!({ "last_token_usage": count(last), "total_token_usage": count(total) });
        json!({ "type": "token_count", "info": info })
    }

    fn turn(id: &str) -> Value {
        json!({ "turn_id": id, "cwd": "/code/idea", "model": "gpt-6.2-sol", "effort": "high" })
    }

    #[test]
    fn an_answer_counts_once_however_often_it_is_told() {
        let faster =
            json!({ "type": "thread_settings_applied", "thread_settings": { "service_tier": "priority" } });
        let answers = read(&[
            (0, "session_meta", json!({ "id": "s", "cwd": "/code" })),
            (1, "turn_context", turn("a")),
            (9, "event_msg", told(5, 5)),
            (9, "event_msg", told(5, 5)),
            (10, "event_msg", json!({ "type": "token_count", "info": null })),
            (20, "turn_context", turn("a")),
            (21, "event_msg", told(7, 12)),
            (30, "event_msg", faster),
            (31, "turn_context", turn("b")),
            (40, "token_usage_record", json!({ "response_id": "r1", "usage": count(3) })),
            (41, "event_msg", told(3, 15)),
            // Written again from before.
            (21, "event_msg", told(7, 12)),
        ]);
        let said: Vec<_> = answers.iter().map(|it| (it.tokens.output, it.asked, it.speed)).collect();
        assert_eq!(said, [(5, 1, Speed::Standard), (7, 0, Speed::Standard), (3, 1, Speed::Fast)]);
        let first = &answers[0];
        let tokens = Tokens { input: 40, output: 5, cache_read: 60, ..Tokens::default() };
        assert_eq!((first.tokens, &*first.session), (tokens, "s"));
        assert_eq!((first.effort.as_deref(), first.folder.as_deref()), (Some("high"), Some("/code/idea")));
    }

    #[test]
    fn what_was_copied_from_another_conversation_is_not_counted_again() {
        let source = json!({ "subagent": { "thread_spawn": { "parent_thread_id": "parent" } } });
        for (meta, session, asked) in [
            (json!({ "id": "s", "forked_from_id": "old" }), "s", 1),
            (json!({ "id": "s", "source": source }), "parent", 0),
        ] {
            let answers = read(&[
                (0, "session_meta", meta),
                (0, "session_meta", json!({ "id": "old" })),
                (0, "turn_context", turn("a")),
                (0, "event_msg", told(5, 5)),
                (0, "event_msg", told(7, 12)),
                (8, "turn_context", turn("b")),
                (14, "event_msg", told(4, 16)),
            ]);
            let said: Vec<_> = answers.iter().map(|it| (&*it.session, it.tokens.output, it.asked)).collect();
            assert_eq!(said, [(session, 4, asked)]);
        }
    }

    #[test]
    fn an_answer_costs_what_the_list_says() {
        let answers = read(&[(0, "turn_context", turn("a")), (5, "event_msg", told(5, 5))]);
        let cost = |model: &str, speed, tokens| {
            price(&Answer { model: model.into(), speed, tokens, ..answers[0].clone() })
                .map(|it| (it * 1e6).round() as u64)
        };
        let sum = 40 * 5 + 60 / 2 + 5 * 30;
        assert_eq!(cost("gpt-5.5", Speed::Standard, answers[0].tokens), Some(sum));
        assert_eq!(cost("gpt-5.5", Speed::Fast, answers[0].tokens), Some(sum * 5 / 2));
        let output = Tokens { output: 1000, ..Tokens::default() };
        assert_eq!(cost("gpt-6.1-sol", Speed::Ultrafast, output), Some(1000 * 60));
        assert_eq!(cost("gpt-6.2-sol", Speed::Ultrafast, output), Some(1000 * 30));
        let later = Answer { at: CHEAPER.1, speed: Speed::Ultrafast, tokens: output, ..answers[0].clone() };
        assert_eq!(price(&later).map(|it| (it * 1e6).round() as u64), Some(1000 * 60));
        let long = Tokens { input: 300_000, output: 1000, ..Tokens::default() };
        assert_eq!(cost("gpt-6.2-sol", Speed::Standard, long), Some(300_000 * 4 + 1000 * 15));
        assert_eq!(cost("gpt-5.1", Speed::Standard, long), Some(375_000 + 1000 * 10));
        assert_eq!(cost("gpt-unheard-of", Speed::Standard, long), None, "nobody guesses");
    }
}
