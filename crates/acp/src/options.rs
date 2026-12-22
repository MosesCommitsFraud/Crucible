//! The settings a session offers. Older agents list modes and models apart from them.

use crucible_proto::Model;
use serde_json::{Value, json};

use crate::tools::text;

const MODE: &str = "session/set_mode";
pub const MODEL: &str = "session/set_model";
/// Where an option that came apart says how it is set.
const BY: &str = "by";

#[derive(Debug, Default)]
pub struct Options(Vec<Value>);

impl Options {
    /// Takes what an answer or an update says. What it does not mention stays.
    pub fn read(&mut self, said: &Value) {
        if let Some(options) = said["configOptions"].as_array() {
            self.0.retain(|it| it[BY].is_string());
            self.0.extend(options.iter().cloned());
        }
        let apart = |list: &Value, id: &str, name: &str, by: &str| {
            let options = list.as_array()?.iter();
            let options = options.map(|it| json!({ "value": it[id], "name": it["name"] }));
            Some(json!({ "id": name, "category": name, BY: by, "options": options.collect::<Value>() }))
        };
        let modes = apart(&said["modes"]["availableModes"], "id", "mode", MODE);
        let models = apart(&said["models"]["availableModels"], "modelId", "model", MODEL);
        let now = [&said["modes"]["currentModeId"], &said["models"]["currentModelId"]];
        for (option, now) in [modes, models].into_iter().zip(now) {
            let Some(mut option) = option else { continue };
            option["currentValue"] = now.clone();
            self.0.retain(|it| !it[BY].is_string() || it["id"] != option["id"]);
            self.0.push(option);
        }
        self.0.sort_by_key(|it| it[BY].is_string());
        if let Some(mode) = said["currentModeId"].as_str() {
            self.set("mode", mode);
        }
    }

    /// By its id or else its category, and before one that came apart.
    pub fn find(&self, name: &str) -> Option<&Value> {
        self.0.iter().find(|it| it["id"] == name).or_else(|| self.0.iter().find(|it| it["category"] == name))
    }

    pub fn now(&self, name: &str) -> Option<&str> {
        self.find(name)?["currentValue"].as_str()
    }

    pub fn offers(&self, name: &str, value: &str) -> bool {
        self.find(name).is_some_and(|it| values(it).any(|it| it["value"] == value))
    }

    pub fn values(&self, name: &str) -> Vec<String> {
        let named = self.find(name).into_iter().flat_map(values).filter_map(|it| it["value"].as_str());
        named.map(str::to_owned).collect()
    }

    /// The request that sets it.
    pub fn change(&self, name: &str, value: &str, session: Option<&str>) -> (&'static str, Value) {
        let option = self.find(name);
        match option.map_or("", |it| text(&it[BY])) {
            MODE => (MODE, json!({ "sessionId": session, "modeId": value })),
            MODEL => (MODEL, json!({ "sessionId": session, "modelId": value })),
            _ => {
                let id = option.map_or(name, |it| text(&it["id"]));
                let params = json!({ "sessionId": session, "configId": id, "value": value });
                ("session/set_config_option", params)
            }
        }
    }

    /// For an answer that does not say so itself.
    pub fn set(&mut self, name: &str, value: &str) {
        for option in self.0.iter_mut().filter(|it| it["id"] == name) {
            option["currentValue"] = value.into();
        }
    }

    /// How long the current one can think is under `thinking`.
    pub fn models(&self, thinking: Option<&str>) -> Option<Vec<Model>> {
        let now = self.now("model");
        let model = |it: &Value| {
            let id = it["value"].as_str()?;
            let mut model = Model::new(id, it["name"].as_str().unwrap_or(id));
            if let Some(thinking) = thinking.filter(|_| now == Some(id)) {
                model.efforts = self.values(thinking);
            }
            Some(model)
        };
        let models: Vec<Model> = values(self.find("model")?).filter_map(model).collect();
        (!models.is_empty()).then_some(models)
    }
}

/// They may come in groups.
fn values(option: &Value) -> impl Iterator<Item = &Value> {
    let entries = option["options"].as_array().into_iter().flatten();
    entries.flat_map(|it| it["options"].as_array().map_or(std::slice::from_ref(it), Vec::as_slice))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_and_models_that_come_apart_are_options_too() {
        let mut options = Options::default();
        options.read(&json!({
            "modes": { "currentModeId": "ask", "availableModes": [{ "id": "ask" }, { "id": "auto" }] },
            "models": { "currentModelId": "a", "availableModels": [{ "modelId": "a", "name": "A" }] },
            "configOptions": [{ "id": "effort", "category": "thought_level", "currentValue": "low" }],
        }));
        assert_eq!(options.now("mode"), Some("ask"));
        assert!(options.offers("mode", "auto") && !options.offers("mode", "full"));
        let change = json!({ "sessionId": "s", "modeId": "auto" });
        assert_eq!(options.change("mode", "auto", Some("s")), (MODE, change));
        let change = json!({ "sessionId": "s", "configId": "effort", "value": "high" });
        assert_eq!(options.change("thought_level", "high", Some("s")), ("session/set_config_option", change));
        assert_eq!(
            options.models(Some("effort")),
            Some(vec![Model { efforts: Vec::new(), ..Model::new("a", "A") }])
        );

        // One that is there both ways is set as an option.
        options.read(&json!({ "configOptions": [{ "id": "mode", "currentValue": "auto" }] }));
        assert_eq!((options.now("mode"), options.now("effort")), (Some("auto"), None));
        assert_eq!(options.change("mode", "ask", None).0, "session/set_config_option");
        options.read(&json!({ "currentModeId": "ask" }));
        assert_eq!(options.now("mode"), Some("ask"));
    }
}
