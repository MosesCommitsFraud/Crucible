//! What Grok's own records of its conversations say about use: a line for each message it is through with.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use crucible_agent::Environment;
use crucible_agent::history::{Answer, Found, History, Reader, Speed, Tokens, key, shared};
use crucible_proto::Time;
use serde_json::Value;

use super::{OWN_PROMPTS, TICKS};

/// Names the folder with its login and conversations.
const FOLDER: &str = "GROK_HOME";
/// What a line without a model is counted as.
const NAMELESS: &str = "grok";

pub fn of(environment: &Environment) -> Option<History> {
    let set = environment.iter().rev().find(|it| it.0 == FOLDER).map(|it| it.1.clone());
    let set = set.or_else(|| std::env::var_os(FOLDER)).filter(|it| !it.is_empty());
    let folder = set.map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".grok")))?;
    Some(History {
        folders: vec![folder.join("sessions")],
        reader: || Box::new(Grok::default()),
        // It says itself what it cost, and nothing here knows more.
        price: Arc::new(|it| it.cost),
        teller: None,
    })
}

#[derive(Default)]
struct Grok {
    session: Option<Arc<str>>,
    /// Prompts that were counted as a message.
    asked: HashSet<u64>,
}

fn tokens(said: &Value) -> Tokens {
    let count = |name: &str| said[name].as_u64().unwrap_or(0);
    let (read, written, output) =
        (count("cachedReadTokens"), count("cacheCreationTokens"), count("outputTokens"));
    Tokens {
        // What was read from the cache and written to it is part of the input here.
        input: count("inputTokens").saturating_sub(read + written),
        output,
        thinking: count("reasoningTokens").min(output),
        cache_read: read,
        cache_write: written,
        cache_long: 0,
    }
}

fn all(it: &Tokens) -> u64 {
    it.prompt() + it.output
}

fn dollars(said: &Value) -> Option<f64> {
    said["costUsdTicks"].as_f64().filter(|it| it.is_finite() && *it >= 0.0).map(|it| it / TICKS)
}

/// When it was, from the line of the agent or else of the record, which may be in seconds.
fn when(line: &Value) -> Option<Time> {
    let agent = line["params"]["_meta"]["agentTimestampMs"].as_f64();
    let record = line["timestamp"].as_f64().map(|it| if it > 1e12 { it } else { it * 1000.0 });
    agent.or(record).filter(|it| it.is_finite() && *it > 0.0).map(|it| it as Time)
}

impl Reader for Grok {
    fn marks(&self) -> &'static [&'static str] {
        &["\"turn_completed\""]
    }

    fn read(&mut self, line: &str, found: &mut Found) {
        let Ok(line) = serde_json::from_str::<Value>(line) else { return };
        let update = &line["params"]["update"];
        let (Some(at), true) = (when(&line), update["sessionUpdate"] == "turn_completed") else { return };
        let usage = &update["usage"];
        let session = shared(&mut self.session, line["params"]["sessionId"].as_str().unwrap_or_default());
        // The names of prompts begin anew with each process, so the time belongs to them.
        let prompt = update["prompt_id"].as_str();
        let own = prompt.is_some_and(|it| OWN_PROMPTS.iter().any(|own| it.starts_with(own)));
        let mut parts: Vec<(&str, Tokens, Option<f64>)> = Vec::new();
        for (model, said) in usage["modelUsage"].as_object().into_iter().flatten() {
            parts.push((model, tokens(said), dollars(said)));
        }
        parts.retain(|it| !it.0.is_empty() && all(&it.1) > 0);
        if parts.is_empty() {
            parts.push((NAMELESS, tokens(usage), dollars(usage)));
            parts.retain(|it| all(&it.1) > 0);
        } else if let Some(whole) = dollars(usage) {
            // What the models do not say themselves is shared among them by their tokens.
            let known: f64 = parts.iter().filter_map(|it| it.2).sum();
            let rest: u64 = parts.iter().filter(|it| it.2.is_none()).map(|it| all(&it.1)).sum();
            for part in parts.iter_mut().filter(|it| it.2.is_none()) {
                part.2 = Some((whole - known).max(0.0) * all(&part.1) as f64 / rest as f64);
            }
        }
        let asks = !own && self.asked.insert(key((&session, prompt, at)));
        for (place, (model, tokens, cost)) in parts.into_iter().enumerate() {
            found.add(Answer {
                key: key((&session, prompt, at, model)),
                session: session.clone(),
                at,
                model: model.into(),
                effort: None,
                folder: None,
                tokens,
                speed: Speed::Standard,
                cost,
                asked: u32::from(asks && place == 0),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn read(lines: &[Value]) -> Vec<Answer> {
        let (mut grok, mut found) = (Grok::default(), Found::default());
        lines.iter().for_each(|it| grok.read(&it.to_string(), &mut found));
        found.answers().to_vec()
    }

    fn line(prompt: &str, at: u64, usage: Value) -> Value {
        let update = json!({ "sessionUpdate": "turn_completed", "prompt_id": prompt, "usage": usage });
        json!({ "timestamp": at, "params": { "sessionId": "s", "update": update } })
    }

    #[test]
    fn each_message_says_what_its_models_used() {
        let count = |input: u64, output: u64| json!({ "inputTokens": input, "outputTokens": output });
        let one = json!({ "inputTokens": 100, "cachedReadTokens": 60, "cacheCreationTokens": 10,
            "outputTokens": 8, "reasoningTokens": 3, "costUsdTicks": 5_000_000_000_u64 });
        let mut several = json!({ "costUsdTicks": 40_000_000_000_u64 });
        several["modelUsage"] = json!({ "a": count(10, 0), "b": count(20, 10), "none": count(0, 0) });
        several["modelUsage"]["c"] = one.clone();
        let mut other = line("p", 1_800_000_000, count(1, 1));
        other["params"]["update"]["sessionUpdate"] = "agent_message_chunk".into();
        let mut meant = line("task-completed-1", 1, count(1, 1));
        meant["params"]["_meta"] = json!({ "agentTimestampMs": 1_800_000_009_000_u64 });
        let answers = read(&[
            line("p", 1_800_000_000, one.clone()),
            line("p", 1_800_000_000, one),
            line("p", 1_800_000_005, several),
            other,
            meant,
            line("q", 1_800_000_010, count(0, 0)),
        ]);
        let first =
            Tokens { input: 30, output: 8, thinking: 3, cache_read: 60, cache_write: 10, cache_long: 0 };
        assert_eq!(
            (answers[0].tokens, answers[0].cost, answers[0].at),
            (first, Some(0.5), 1_800_000_000_000)
        );
        let said: Vec<_> = answers.iter().map(|it| (&*it.model, it.cost, it.asked)).collect();
        // Of four dollars one half is known, the rest goes by the tokens.
        let expected = [
            ("grok", Some(0.5), 1),
            ("a", Some(0.875), 1),
            ("b", Some(2.625), 0),
            ("c", Some(0.5), 0),
            ("grok", None, 0),
        ];
        assert_eq!(said, expected);
        assert_eq!(answers[4].at, 1_800_000_009_000);
    }

    #[test]
    fn its_folder_can_be_set() {
        let set = vec![(FOLDER.into(), "/elsewhere".into())];
        assert_eq!(of(&set).unwrap().folders, [PathBuf::from("/elsewhere").join("sessions")]);
    }
}
