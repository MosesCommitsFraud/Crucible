//! What Claude Code's own records of its conversations say about use.

use std::collections::HashMap;
use std::sync::Arc;

use crucible_agent::history::{Answer, Found, Reader, Speed, Tokens, key, shared, time};
use serde::Deserialize;

/// US dollars for a million tokens: input, written to the cache for five minutes and for an hour, read from
/// it, output. From <https://platform.claude.com/docs/en/about-claude/pricing>, 2026-12-23.
const PRICES: &[(&str, [f64; 5])] = &[
    ("claude-fable-5-2", [8.0, 10.0, 16.0, 0.2, 40.0]),
    ("claude-mythos-5-2", [8.0, 10.0, 16.0, 0.2, 40.0]),
    ("claude-fable-5-1", [10.0, 12.5, 20.0, 0.25, 50.0]),
    ("claude-mythos-5-1", [10.0, 12.5, 20.0, 0.25, 50.0]),
    ("claude-fable-5", [10.0, 12.5, 20.0, 1.0, 50.0]),
    ("claude-mythos-5", [10.0, 12.5, 20.0, 1.0, 50.0]),
    ("claude-opus-5-6", [4.0, 5.0, 8.0, 0.2, 20.0]),
    ("claude-opus-5-5", [4.0, 5.0, 8.0, 0.2, 20.0]),
    ("claude-opus-5", [5.0, 6.25, 10.0, 0.5, 25.0]),
    ("claude-opus-4-8", [5.0, 6.25, 10.0, 0.5, 25.0]),
    ("claude-opus-4-7", [5.0, 6.25, 10.0, 0.5, 25.0]),
    ("claude-opus-4-6", [5.0, 6.25, 10.0, 0.5, 25.0]),
    ("claude-opus-4-5", [5.0, 6.25, 10.0, 0.5, 25.0]),
    ("claude-opus-4-1", [15.0, 18.75, 30.0, 1.5, 75.0]),
    ("claude-opus-4", [15.0, 18.75, 30.0, 1.5, 75.0]),
    ("claude-sonnet-5-6", [2.0, 2.5, 4.0, 0.1, 10.0]),
    ("claude-sonnet-5-5", [2.0, 2.5, 4.0, 0.1, 10.0]),
    ("claude-sonnet-5", [2.0, 2.5, 4.0, 0.2, 10.0]),
    ("claude-sonnet-4-6", [3.0, 3.75, 6.0, 0.3, 15.0]),
    ("claude-sonnet-4-5", [3.0, 3.75, 6.0, 0.3, 15.0]),
    ("claude-sonnet-4", [3.0, 3.75, 6.0, 0.3, 15.0]),
    ("claude-haiku-5-5", [0.1, 0.125, 0.2, 0.01, 0.5]),
    ("claude-haiku-4-5", [1.0, 1.25, 2.0, 0.1, 5.0]),
];
/// These cost twice as much where they answer faster.
const FASTER: &[&str] =
    &["claude-fable-5-2", "claude-mythos-5-2", "claude-opus-5-6", "claude-opus-5-5", "claude-opus-5"];
/// A longer prompt of this model costs five times as much.
const LONG: (&str, u64, f64) = ("claude-haiku-5-5", 100_000, 5.0);

pub fn price(answer: &Answer) -> Option<f64> {
    if answer.cost.is_some() {
        return answer.cost;
    }
    // Without the size of its context and its date, such as `claude-opus-4-5-20251101[1m]`.
    let model = answer.model.split('[').next()?;
    let is_date = |it: &str| it.len() == 8 && it.bytes().all(|it| it.is_ascii_digit());
    let model = model.rsplit_once('-').filter(|it| is_date(it.1)).map_or(model, |it| it.0);
    // `opus` alone is the newest one, which comes first.
    let newest = |it: &str| it.split('-').nth(1) == Some(model);
    let (model, [input, short, long, read, output]) =
        *PRICES.iter().find(|it| it.0 == model).or_else(|| PRICES.iter().find(|it| newest(it.0)))?;
    let tokens = &answer.tokens;
    let kept = tokens.cache_long.min(tokens.cache_write);
    let sum = tokens.input as f64 * input
        + (tokens.cache_write - kept) as f64 * short
        + kept as f64 * long
        + tokens.cache_read as f64 * read
        + tokens.output as f64 * output;
    let fast = if answer.speed != Speed::Standard && FASTER.contains(&model) { 2.0 } else { 1.0 };
    let far = if model == LONG.0 && tokens.prompt() > LONG.1 { LONG.2 } else { 1.0 };
    Some(sum * fast * far / 1_000_000.0)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Line {
    #[serde(rename = "type")]
    kind: String,
    timestamp: Option<String>,
    request_id: Option<String>,
    session_id: Option<String>,
    cwd: Option<String>,
    #[serde(default)]
    is_sidechain: bool,
    #[serde(default)]
    is_meta: bool,
    #[serde(default)]
    is_compact_summary: bool,
    #[serde(rename = "costUSD")]
    cost: Option<f64>,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    model: Option<String>,
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(flatten)]
    counts: Counts,
    speed: Option<String>,
    iterations: Option<Vec<Iteration>>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Counts {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    output_tokens_details: Option<Details>,
    cache_read_input_tokens: Option<u64>,
    cache_creation_input_tokens: Option<u64>,
    cache_creation: Option<Creation>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Details {
    thinking_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct Creation {
    ephemeral_1h_input_tokens: Option<u64>,
}

/// A step of an answer. One that asked another model for advice is not part of the answer's own count.
#[derive(Deserialize)]
struct Iteration {
    #[serde(rename = "type")]
    kind: Option<String>,
    model: Option<String>,
    #[serde(flatten)]
    counts: Counts,
}

impl Counts {
    fn tokens(&self) -> Tokens {
        let long = self.cache_creation.as_ref().and_then(|it| it.ephemeral_1h_input_tokens);
        let thinking = self.output_tokens_details.as_ref().and_then(|it| it.thinking_tokens);
        let output = self.output_tokens.unwrap_or(0);
        Tokens {
            input: self.input_tokens.unwrap_or(0),
            output,
            thinking: thinking.unwrap_or(0).min(output),
            cache_read: self.cache_read_input_tokens.unwrap_or(0),
            cache_write: self.cache_creation_input_tokens.unwrap_or(0),
            cache_long: long.unwrap_or(0),
        }
    }
}

#[derive(Default)]
pub struct Claude {
    session: Option<Arc<str>>,
    folder: Option<Arc<str>>,
    models: HashMap<String, Arc<str>>,
    /// Messages of the user that nothing answered yet.
    asked: u32,
}

impl Claude {
    fn model(&mut self, name: &str) -> Arc<str> {
        self.models.entry(name.to_owned()).or_insert_with(|| name.into()).clone()
    }
}

/// What stands for an answer that no model gave.
pub const NOBODY: &str = "<synthetic>";
const USAGE: &str = "\"usage\"";
const RESULT: &str = "\"tool_result\"";

impl Reader for Claude {
    fn marks(&self) -> &'static [&'static str] {
        &[USAGE, "\"type\":\"user\""]
    }

    fn read(&mut self, line: &str, found: &mut Found) {
        // Results of tools are the user's as well, and by far the longest lines.
        if !line.contains(USAGE) && line.contains(RESULT) {
            return;
        }
        let Ok(it) = serde_json::from_str::<Line>(line) else { return };
        if it.kind == "user" {
            let own = it.is_sidechain || it.is_meta || it.is_compact_summary;
            // What a command of the program itself printed is nobody's message either.
            if !own && !line.contains("<local-command-") && !line.contains(RESULT) {
                self.asked += 1;
            }
            return;
        }
        let (Some(at), Some(message)) = (it.timestamp.as_deref().and_then(time), it.message) else { return };
        let (Some(model), Some(usage)) = (message.model, message.usage) else { return };
        if it.kind != "assistant" || model.is_empty() || model == NOBODY {
            return;
        }
        let id = match (&message.id, &it.request_id) {
            (None, None) => key(line),
            id => key(id),
        };
        let answer = Answer {
            key: id,
            session: shared(&mut self.session, it.session_id.as_deref().unwrap_or_default()),
            at,
            model: self.model(&model),
            effort: None,
            folder: it.cwd.as_deref().map(|it| shared(&mut self.folder, it)),
            tokens: usage.counts.tokens(),
            speed: Speed::of(usage.speed.as_deref()),
            cost: it.cost,
            // An agent of its own answers the agent and not the user.
            asked: if it.is_sidechain { 0 } else { std::mem::take(&mut self.asked) },
        };
        for (place, step) in usage.iterations.iter().flatten().enumerate() {
            let advice = step.kind.as_deref() == Some("advisor_message");
            if let Some(model) = step.model.as_deref().filter(|_| advice) {
                let (model, tokens) = (self.model(model), step.counts.tokens());
                let key = key((id, place));
                found.add(Answer { key, model, tokens, cost: None, asked: 0, ..answer.clone() });
            }
        }
        found.add(answer);
    }
}

#[cfg(test)]
mod tests {
    use crucible_agent::history::History;
    use serde_json::{Value, json};

    use super::*;

    fn read(lines: &[Value]) -> Vec<Answer> {
        let (mut claude, mut found) = (Claude::default(), Found::default());
        lines.iter().for_each(|it| claude.read(&it.to_string(), &mut found));
        found.answers().to_vec()
    }

    fn said(id: &str, model: &str, output: u64) -> Value {
        json!({
            "type": "assistant", "timestamp": "2026-12-20T10:00:00.000Z", "requestId": "r", "sessionId": "s",
            "cwd": "/code/idea", "message": { "id": id, "model": model, "content": [], "usage": {
                "input_tokens": 10, "output_tokens": output, "cache_read_input_tokens": 100,
                "cache_creation_input_tokens": 30, "cache_creation": { "ephemeral_1h_input_tokens": 20 },
                "server_tool_use": { "web_search_requests": 0 },
                "output_tokens_details": { "thinking_tokens": 2 },
            } },
        })
    }

    #[test]
    fn an_answer_counts_once_with_the_messages_before_it() {
        let user =
            |content: Value| json!({ "type": "user", "message": { "role": "user", "content": content } });
        let mut meta = user("by the program".into());
        meta["isMeta"] = true.into();
        let mut advised = said("b", "claude-opus-5-5", 5);
        let advice = json!({ "type": "advisor_message", "model": "claude-fable-5-2", "output_tokens": 7 });
        advised["message"]["usage"]["iterations"] = json!([{ "type": "message" }, advice]);
        let mut inner = said("c", "claude-haiku-5-5", 1);
        inner["isSidechain"] = true.into();
        let answers = read(&[
            user("do it".into()),
            meta,
            user("<local-command-stdout>done</local-command-stdout>".into()),
            said("a", "claude-opus-5-5", 1),
            said("a", "claude-opus-5-5", 9),
            user(json!([{ "type": "tool_result", "content": "long" }])),
            said("x", NOBODY, 3),
            user("and that".into()),
            inner,
            advised,
            json!({ "type": "assistant", "message": { "usage": "broken" } }),
        ]);
        let tokens =
            Tokens { input: 10, output: 9, thinking: 2, cache_read: 100, cache_write: 30, cache_long: 20 };
        assert_eq!((answers.len(), answers[0].tokens, answers[0].asked), (4, tokens, 1));
        assert_eq!((&*answers[0].session, answers[0].folder.as_deref()), ("s", Some("/code/idea")));
        assert_eq!((&*answers[1].model, answers[1].asked), ("claude-haiku-5-5", 0));
        assert_eq!((&*answers[2].model, answers[2].tokens.output), ("claude-fable-5-2", 7));
        assert_eq!((&*answers[3].model, answers[3].asked), ("claude-opus-5-5", 1));
    }

    #[test]
    fn an_answer_costs_what_the_list_says() {
        let answer = &read(&[said("a", "claude-opus-5-5", 9)])[0];
        let cost = |model: &str, speed, tokens| {
            price(&Answer { model: model.into(), speed, tokens, ..answer.clone() })
                .map(|it| (it * 1e6).round() as u64)
        };
        // 10 read anew, 10 kept briefly, 20 kept for an hour, 100 from the cache and 9 written.
        let sum = 10 * 4 + 10 * 5 + 20 * 8 + 100 / 5 + 9 * 20;
        assert_eq!(cost("claude-opus-5-5", Speed::Standard, answer.tokens), Some(sum));
        assert_eq!(cost("claude-opus-5-5[1m]", Speed::Fast, answer.tokens), Some(sum * 2));
        let output = Tokens { output: 1_000_000, ..Tokens::default() };
        assert_eq!(cost("claude-opus-4-5-20251101", Speed::Standard, output), Some(25_000_000));
        assert_eq!(cost("claude-opus-4-20250514", Speed::Fast, output), Some(75_000_000));
        assert_eq!(cost("claude-unheard-of-9", Speed::Standard, output), None, "nobody guesses");
        let long = Tokens { input: 200_000, ..Tokens::default() };
        assert_eq!(cost("claude-haiku-5-5", Speed::Standard, long), Some(100_000));
        assert_eq!(price(&Answer { cost: Some(0.5), ..answer.clone() }), Some(0.5));
        assert_eq!(cost("sonnet", Speed::Standard, output), Some(10_000_000), "the newest");
        assert_eq!(cost("claude", Speed::Standard, output), None);
    }

    #[test]
    fn each_kind_of_token_has_its_part_of_the_cost() {
        let history = History {
            folders: Vec::new(),
            reader: || Box::new(Claude::default()),
            price: Arc::new(price),
            teller: None,
        };
        let tokens = Tokens { input: 1_000_000, output: 200_000, cache_read: 5_000_000, ..Tokens::default() };
        let of = |cost| history.kinds("claude-opus-5-5", &tokens, cost).unwrap();
        let rounded = |it: f64| (it * 1000.0).round() / 1000.0;
        let known = of(None);
        assert_eq!([known.input, known.output, known.cache_read].map(rounded), [4.0, 4.0, 1.0]);
        assert_eq!((known.cache_write, rounded(known.saved)), (0.0, 19.0));
        // What the agent said it cost is split the same way.
        let said = of(Some(18.0));
        assert_eq!([said.input, said.output, said.cache_read].map(rounded), [8.0, 8.0, 2.0]);
        assert_eq!(history.kinds("claude-unheard-of-9", &tokens, Some(1.0)), None);
    }
}
