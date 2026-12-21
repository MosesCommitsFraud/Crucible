//! The models Claude Code offers a login, and what each can be told.

use crucible_proto::{Extra, Model, Offer, Pick};
use serde_json::Value;

use crate::translate::text;

/// How hard a model can be told to think, unless Claude Code says otherwise.
pub const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// What the choices are called.
pub const FAST: &str = "fast";
pub const OFF: &str = "off";
pub const LARGE: &str = "1m";

/// Added to a model's name, it reads [`LARGE`].
pub const LARGE_NAME: &str = "[1m]";

/// Only these come in two sizes. Claude Code does not say so.
const TWO_SIZES: [&str; 2] = ["claude-opus-4-6", "claude-sonnet-4-6"];

/// Why nobody with this login gets the fast mode.
const NEVER_FAST: [&str; 5] =
    ["free", "extra_usage_disabled", "not_first_party", "disabled_by_env", "model_not_allowed"];

/// The models in the answer to the first request.
pub fn read(response: &Value) -> Option<Vec<Model>> {
    let listed = response["models"].as_array()?;
    let fast = !NEVER_FAST.contains(&text(&response["fast_mode_disabled_reason"]));
    // Older versions do not say which models can be told.
    let told = listed.iter().any(|it| it["supportsEffort"] == true);
    let models: Vec<Model> = listed
        .iter()
        .filter_map(|it| {
            // "default" is what no choice means.
            let id = it["value"].as_str().filter(|id| !id.is_empty() && *id != "default")?;
            let mut model = Model::new(id, it["displayName"].as_str().unwrap_or(id));
            model.steady = told && it["supportsEffort"] != true;
            let efforts = it["supportedEffortLevels"].as_array().into_iter().flatten();
            let efforts: Vec<&str> = efforts.filter_map(Value::as_str).collect();
            if efforts != EFFORTS {
                model.efforts = efforts.into_iter().map(str::to_owned).collect();
            }
            model.offers = offers(it, id, fast);
            Some(model)
        })
        .collect();
    (!models.is_empty()).then_some(models)
}

fn offers(said: &Value, id: &str, fast: bool) -> Vec<Offer> {
    let offer = |extra, id: &str, name: &str| Offer {
        extra,
        choices: vec![Pick { id: id.into(), name: name.into(), detail: String::new() }],
    };
    let real = said["resolvedModel"].as_str().unwrap_or(id);
    let two = TWO_SIZES.iter().any(|it| real.starts_with(it)) && !id.ends_with(LARGE_NAME);
    let fast = fast && said["supportsFastMode"] == true;
    let speed = fast.then(|| offer(Extra::Speed, FAST, "Fast"));
    let thinking = (said["supportsThinkingOff"] == true).then(|| offer(Extra::Thinking, OFF, "Off"));
    let window = two.then(|| offer(Extra::Window, LARGE, "1M"));
    speed.into_iter().chain(thinking).chain(window).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_model_says_what_it_can_be_told() {
        let all = json!(EFFORTS);
        let mut said = json!({ "fast_mode_disabled_reason": "sdk_opt_in_required", "models": [
            { "value": "default", "supportsEffort": true, "supportedEffortLevels": all },
            { "value": "fable", "displayName": "Fable", "supportsEffort": true, "supportedEffortLevels": all,
              "supportsFastMode": true, "supportsThinkingOff": false },
            { "value": "claude-opus-4-6", "resolvedModel": "claude-opus-4-6", "supportsEffort": true,
              "supportedEffortLevels": ["low", "high"], "supportsThinkingOff": true },
            { "value": "claude-haiku-4-5", "supportsThinkingOff": true },
        ] });
        let extras = |it: &Model| it.offers.iter().map(|it| it.extra).collect::<Vec<_>>();
        let models = read(&said).unwrap();
        let [fable, opus, haiku] = models.as_slice() else { panic!("{models:?}") };
        assert_eq!((extras(fable), fable.efforts.len(), fable.steady), (vec![Extra::Speed], 0, false));
        assert_eq!((extras(opus), opus.efforts.len()), (vec![Extra::Thinking, Extra::Window], 2));
        assert_eq!((extras(haiku), haiku.steady), (vec![Extra::Thinking], true));

        said["fast_mode_disabled_reason"] = "free".into();
        assert!(read(&said).unwrap()[0].offers.is_empty());
        // An old version only names them.
        let old = read(&json!({ "models": [{ "value": "opus" }] })).unwrap();
        assert_eq!(old, [Model::new("opus", "opus")]);
    }
}
