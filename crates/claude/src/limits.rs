//! The windows of the subscription, as Claude Code says them during a turn and when it is asked.

use crucible_agent::history::time;
use crucible_proto::{Limit, Time};
use serde_json::Value;

use crate::translate::text;

/// What a turn calls the window for one model alone, without saying which.
const SCOPED: &str = "seven_day_overage_included";

fn window(name: &str) -> bool {
    name == "five_hour" || name.starts_with("seven_day")
}

/// The window called `name`, which is new if it was not known yet.
fn named<'a>(name: &str, into: &'a mut Vec<Limit>) -> &'a mut Limit {
    const HOUR: Time = 60 * 60 * 1000;
    let at = into.iter().position(|it| it.window == name).unwrap_or_else(|| {
        let lasts = if name == "five_hour" { 5 * HOUR } else { 7 * 24 * HOUR };
        into.push(Limit {
            window: name.to_owned(),
            lasts: Some(lasts),
            used: None,
            resets: None,
            warned: false,
            reached: false,
        });
        into.len() - 1
    });
    &mut into[at]
}

/// Takes in what is said during a turn. The window that limits now stands at the top; the others, where it reports
/// them, stand under their names. A window keeps what was not said again.
pub fn reported(info: &Value, scope: Option<&str>, into: &mut Vec<Limit>) {
    fn put(name: &str, info: &Value, into: &mut Vec<Limit>) {
        let used = info["utilization"].as_f64().filter(|it| it.is_finite() && *it >= 0.0);
        let resets = info["resetsAt"]
            .as_f64()
            .filter(|it| it.is_finite() && *it > 0.0)
            .map(|it| (it * 1000.0) as Time);
        let status = text(&info["status"]);
        if used.is_none() && resets.is_none() && status.is_empty() {
            return;
        }
        let limit = named(name, into);
        limit.used = used.or(limit.used);
        limit.resets = resets.or(limit.resets);
        if !status.is_empty() {
            limit.warned = status == "allowed_warning";
            limit.reached = status == "rejected";
        }
    }
    fn under(value: &Value, depth: u8, into: &mut Vec<Limit>) {
        let Some(fields) = value.as_object().filter(|_| depth > 0) else { return };
        for (name, value) in fields {
            if window(name) && value.is_object() {
                put(name, value, into);
            } else {
                under(value, depth - 1, into);
            }
        }
    }
    if let Some(name) = info["rateLimitType"].as_str().filter(|it| window(it)) {
        put(scope.filter(|_| name == SCOPED).unwrap_or(name), info, into);
    }
    under(info, 3, into);
}

/// The answer to [`protocol::usage`](crate::protocol::usage). Empty with an API key, which has no windows.
pub fn asked(response: &Value) -> Vec<Limit> {
    let said = &response["rate_limits"];
    let mut limits = Vec::new();
    let mut put = |name: &str, info: &Value| {
        let percent = info["utilization_precise"].as_f64().or(info["utilization"].as_f64());
        let Some(percent) = percent.filter(|it| it.is_finite() && *it >= 0.0) else { return };
        let limit = named(name, &mut limits);
        limit.used = Some(percent / 100.0);
        limit.resets = info["resets_at"].as_str().and_then(|it| time(&it.replace("+00:00", "Z")));
        limit.reached = percent >= 100.0;
    };
    for (name, info) in said.as_object().into_iter().flatten().filter(|it| window(it.0)) {
        put(name, info);
    }
    for info in said["model_scoped"].as_array().into_iter().flatten() {
        let name = text(&info["display_name"]).trim().to_lowercase();
        if !name.is_empty() {
            put(&format!("seven_day_{name}"), info);
        }
    }
    limits
}

/// The window for one model alone, as the account knows it: what a turn means with [`SCOPED`].
pub fn scope(known: &[Limit]) -> Option<String> {
    known.iter().map(|it| &it.window).rfind(|it| it.starts_with("seven_day_") && *it != SCOPED).cloned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn asked_for_the_limits_every_window_is_told() {
        let said = json!({
            "rate_limits_available": true,
            "rate_limits": {
                "five_hour": { "utilization": 39, "utilization_precise": 38.8, "resets_at": "2026-12-22T01:00:00.5+00:00" },
                "seven_day": { "utilization": 100, "resets_at": null },
                "seven_day_opus": null,
                "seven_day_breakdown": { "rows": [] },
                "extra_usage": { "utilization": 5 },
                "model_scoped": [{ "display_name": "Fable", "utilization": 35, "resets_at": "2026-12-27T00:00:00Z" }],
            },
        });
        let limits = asked(&said);
        let names: Vec<&str> = limits.iter().map(|it| it.window.as_str()).collect();
        assert_eq!(names, ["five_hour", "seven_day", "seven_day_fable"]);
        assert!((limits[0].used.unwrap() - 0.388).abs() < 1e-9 && !limits[0].reached);
        assert_eq!(limits[0].resets, time("2026-12-22T01:00:00.500Z"));
        assert!(limits[0].resets.is_some() && limits[1].resets.is_none() && limits[1].reached);
        assert!(asked(&json!({ "rate_limits_available": false, "rate_limits": null })).is_empty());

        // During a turn the last one has another name.
        let mut again = limits.clone();
        let info = json!({ "rateLimitType": SCOPED, "utilization": 0.4 });
        reported(&info, scope(&limits).as_deref(), &mut again);
        assert_eq!((again.len(), again[2].used), (3, Some(0.4)));
    }
}
