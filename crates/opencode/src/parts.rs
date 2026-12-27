//! What OpenCode 2 tells about calls, questions and models, as Crucible shows it.

use std::path::Path;

use crucible_acp::tools::{text, title};
use crucible_agent::{clip, inside};
use crucible_proto::{Choice, Model, Question, Server, ServerState, Tool, ToolClass};
use serde_json::{Value, json};

pub fn class(name: &str) -> ToolClass {
    match name {
        "read" => ToolClass::Read,
        "codesearch" | "glob" | "grep" | "list" => ToolClass::Search,
        "edit" | "patch" | "write" => ToolClass::Edit,
        "shell" => ToolClass::Command,
        "webfetch" | "websearch" => ToolClass::Web,
        "subagent" => ToolClass::Task,
        "todowrite" => ToolClass::Todo,
        _ => ToolClass::Other,
    }
}

/// What the call is about to do.
pub fn call(tool: &mut Tool, input: &Value, workdir: &Path) {
    tool.input = input.clone();
    tool.title = title(input, workdir);
}

/// What came of it so far.
pub fn details(tool: &mut Tool, metadata: &Value, workdir: &Path) {
    if tool.class != ToolClass::Edit {
        return;
    }
    let files = || metadata["files"].as_array().into_iter().flatten();
    let diffs: String = files().filter_map(|it| diff(it, workdir)).collect();
    if diffs.is_empty() {
        return;
    }
    if tool.title.is_empty() {
        let names: Vec<_> = files().map(|it| inside(text(&it["file"]), workdir)).collect();
        tool.title = names.join(", ");
    }
    changed(tool, diffs);
}

pub fn changed(tool: &mut Tool, diff: String) {
    tool.diff = Some(diff);
    // The input repeats the change.
    if let Some(input) = tool.input.as_object_mut() {
        ["content", "oldString", "newString", "patchText"].iter().for_each(|key| {
            input.remove(*key);
        });
    }
}

/// One file's change, from the line that names it on.
pub fn diff(file: &Value, workdir: &Path) -> Option<String> {
    let patch = text(&file["patch"]);
    let hunks = &patch[patch.find("@@ ")?..];
    let name = inside(text(&file["file"]), workdir);
    let (mut from, mut to) = (name.as_str(), name.as_str());
    match text(&file["status"]) {
        "added" => from = "/dev/null",
        "deleted" => to = "/dev/null",
        _ => {}
    }
    Some(format!("--- {from}\n+++ {to}\n{}\n", hunks.trim_end_matches('\n')))
}

pub fn output(content: &Value) -> String {
    let parts = content.as_array().into_iter().flatten().filter_map(|it| it["text"].as_str());
    clip(parts.collect::<Vec<_>>().join("\n").trim_end())
}

/// One field of a form, as far as its answer needs it.
#[derive(Debug, PartialEq)]
pub struct Field {
    key: String,
    kind: Kind,
    /// Labels and what they stand for.
    options: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Text,
    Several,
    Number,
    Decision,
    /// A page to open. There is nothing to say about it.
    Page,
}

/// The form as questions, or nothing if it has something that no question can stand for.
pub fn questions(form: &Value) -> Option<(Vec<Question>, Vec<Field>)> {
    let shown = form["fields"].as_array()?.iter().filter(|it| it["hidden"] != true);
    let both = shown.map(|field| {
        if field["when"].as_array().is_some_and(|it| !it.is_empty()) {
            return None;
        }
        let kind = match text(&field["type"]) {
            "string" => Kind::Text,
            "multiselect" => Kind::Several,
            "number" | "integer" => Kind::Number,
            "boolean" => Kind::Decision,
            "external" => Kind::Page,
            _ => return None,
        };
        let choice = |label: &str| Choice { label: label.into(), description: String::new() };
        let mut offered = Vec::new();
        let mut options = Vec::new();
        for option in field["options"].as_array().into_iter().flatten() {
            let value = text(&option["value"]);
            let label = Some(text(&option["label"])).filter(|it| !it.is_empty()).unwrap_or(value);
            let description = text(&option["description"]).into();
            offered.push(Choice { label: label.into(), description });
            options.push((label.to_owned(), value.to_owned()));
        }
        match kind {
            Kind::Decision => offered = ["Yes", "No"].map(choice).into(),
            Kind::Page => offered = vec![choice("Done")],
            _ => {}
        }
        let header = Some(text(&field["title"])).filter(|it| !it.is_empty()).unwrap_or(text(&form["title"]));
        let said = [text(&field["description"]), text(&field["url"])];
        let said: Vec<&str> = said.into_iter().filter(|it| !it.is_empty()).collect();
        let question = Question {
            header: header.into(),
            text: if said.is_empty() { header.into() } else { said.join("\n") },
            multiple: kind == Kind::Several,
            options: offered,
        };
        Some((question, Field { key: text(&field["key"]).into(), kind, options }))
    });
    let both: Vec<_> = both.collect::<Option<_>>()?;
    (!both.is_empty()).then(|| both.into_iter().unzip())
}

/// The answers as the form wants them. What was left out stays out.
pub fn reply(fields: &[Field], choices: &[Vec<String>]) -> Value {
    let mut answer = json!({});
    for (field, chosen) in fields.iter().zip(choices) {
        let value = |label: &String| {
            let known = field.options.iter().find(|(name, _)| name == label);
            known.map_or_else(|| label.clone(), |(_, value)| value.clone())
        };
        let values: Vec<String> = chosen.iter().filter(|it| !it.trim().is_empty()).map(value).collect();
        if values.is_empty() || field.kind == Kind::Page {
            continue;
        }
        answer[&field.key] = match field.kind {
            Kind::Several => json!(values),
            Kind::Decision => json!(values[0] == "Yes"),
            Kind::Number => number(&values[0]),
            Kind::Text | Kind::Page => values.join(", ").into(),
        };
    }
    json!({ "answer": answer })
}

fn number(said: &str) -> Value {
    let said = said.trim();
    let whole = said.parse::<i64>().map(Value::from);
    // The server says what is wrong with anything else.
    whole.or_else(|_| said.replace(',', ".").parse::<f64>().map(Value::from)).unwrap_or_else(|_| said.into())
}

/// The models that can be used, and how much each can hold.
pub fn models(answer: &Value) -> Vec<(Model, Option<u64>)> {
    let models = answer["data"].as_array().into_iter().flatten();
    let models = models.filter(|it| it["enabled"] != false && it["status"] != "deprecated");
    let models = models.filter_map(|it| {
        let id = format!("{}/{}", it["providerID"].as_str()?, it["id"].as_str()?);
        let mut model = Model::new(&*id, it["name"].as_str().unwrap_or(&id));
        model.blind = it["capabilities"]["input"].as_array().is_some_and(|it| !it.contains(&"image".into()));
        let variants = it["variants"].as_array().into_iter().flatten();
        model.efforts = variants.filter_map(|it| it["id"].as_str()).map(str::to_owned).collect();
        Some((model, it["limit"]["context"].as_u64().filter(|it| *it > 0)))
    });
    models.collect()
}

/// Puts the model first that a session takes unless told otherwise.
pub fn default_first(models: &mut [Model], answer: &Value) {
    let model = &answer["data"];
    let id = format!("{}/{}", text(&model["providerID"]), text(&model["id"]));
    if let Some(at) = models.iter().position(|it| it.id == id) {
        models[..=at].rotate_right(1);
    }
}

/// A model by the name Crucible knows it, as version 2 wants it.
pub fn model(id: &str, effort: Option<&str>) -> Option<Value> {
    let (provider, id) = id.split_once('/')?;
    let mut model = json!({ "providerID": provider, "id": id });
    if let Some(effort) = effort {
        model["variant"] = effort.into();
    }
    Some(model)
}

pub fn servers(answer: &Value, off: &[String]) -> Vec<Server> {
    let servers = answer["data"].as_array().into_iter().flatten();
    let servers = servers.filter_map(|it| {
        let (name, status) = (it["name"].as_str()?, &it["status"]);
        let state = match text(&status["status"]) {
            "connected" => ServerState::Ready,
            "pending" => ServerState::Starting,
            "needs_auth" => ServerState::SignIn,
            "failed" => ServerState::Failed,
            "disabled" => ServerState::Off,
            _ => ServerState::Unknown,
        };
        Some(Server {
            name: name.into(),
            state,
            tools: Vec::new(),
            problem: status["error"].as_str().map(str::to_owned),
            switched_off: off.iter().any(|it| it == name),
        })
    });
    servers.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_becomes_questions_and_the_answers_a_form() {
        let form = json!({ "title": "Release", "fields": [
            { "key": "how", "type": "string", "title": "How", "description": "Which way?",
              "options": [{ "value": "a", "label": "The short way", "description": "Fast" }], "custom": true },
            { "key": "what", "type": "multiselect", "options": [{ "value": "x", "label": "X" }, { "value": "y" }] },
            { "key": "sure", "type": "boolean", "title": "Sure?" },
            { "key": "often", "type": "integer" },
            { "key": "secret", "type": "string", "hidden": true },
            { "key": "page", "type": "external", "url": "https://example.com" },
        ] });
        let (questions, fields) = questions(&form).unwrap();
        let shown: Vec<_> = questions.iter().map(|it| (it.header.as_str(), it.text.as_str())).collect();
        assert_eq!(
            shown,
            [
                ("How", "Which way?"),
                ("Release", "Release"),
                ("Sure?", "Sure?"),
                ("Release", "Release"),
                ("Release", "https://example.com")
            ]
        );
        assert_eq!(questions[0].options[0].description, "Fast");
        assert!(questions[1].multiple && questions[1].options[1].label == "y");
        let said = |it: &[&str]| it.iter().map(|it| it.to_string()).collect::<Vec<_>>();
        let choices =
            [said(&["The short way"]), said(&["X", "y"]), said(&["No"]), said(&["3"]), said(&["Done"])];
        let answer = json!({ "how": "a", "what": ["x", "y"], "sure": false, "often": 3 });
        assert_eq!(reply(&fields, &choices), json!({ "answer": answer }));
        let own = [said(&["my own way"]), said(&[]), said(&["Yes"]), said(&["1,5"])];
        assert_eq!(
            reply(&fields, &own),
            json!({ "answer": { "how": "my own way", "sure": true, "often": 1.5 } })
        );
    }

    #[test]
    fn a_form_that_changes_with_its_answers_is_no_question() {
        let field = json!({ "key": "a", "type": "string", "when": [{ "key": "b", "op": "eq", "value": 1 }] });
        assert_eq!(questions(&json!({ "fields": [field] })), None);
        assert_eq!(questions(&json!({ "fields": [] })), None);
    }

    #[test]
    fn models_say_what_they_can() {
        let one = json!({ "providerID": "a", "id": "b/c", "name": "C", "enabled": true, "status": "active",
            "capabilities": { "input": ["text"] }, "variants": [{ "id": "low" }], "limit": { "context": 1000 } });
        let gone = json!({ "providerID": "a", "id": "d", "enabled": false });
        let found = models(&json!({ "data": [one, gone] }));
        let expected = Model { blind: true, efforts: vec!["low".into()], ..Model::new("a/b/c", "C") };
        assert_eq!(found, [(expected, Some(1000))]);
        assert_eq!(
            model("a/b/c", Some("low")),
            Some(json!({ "providerID": "a", "id": "b/c", "variant": "low" }))
        );
        assert_eq!(model("odd", None), None);
        let mut all = ["a/x", "a/y", "a/z"].map(|it| Model::new(it, it));
        default_first(&mut all, &json!({ "data": { "providerID": "a", "id": "y" } }));
        assert_eq!(all.each_ref().map(|it| it.id.as_str()), ["a/y", "a/x", "a/z"]);
        default_first(&mut all, &Value::Null);
        assert_eq!(all[0].id, "a/y");
    }
}
