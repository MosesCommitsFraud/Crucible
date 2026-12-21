//! Forms an agent wants filled in, as questions. The schema only allows flat objects.

use crucible_proto::{Choice, Question};
use serde_json::{Map, Value, json};

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// What the options of a field are called, and what they stand for.
type Options = Vec<(String, String)>;

/// One field of a form, as far as its answer needs it.
#[derive(Debug, PartialEq)]
pub struct Field {
    key: String,
    kind: Kind,
    needed: bool,
    options: Options,
    /// Where the user's own words go, if this field only takes its options.
    other: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Text,
    Choice,
    Several,
    Number,
    Whole,
    Decision,
}

const YES: &str = "Yes";

/// The form as questions, or nothing if it has something that no question can stand for.
pub fn questions(params: &Value) -> Option<(Vec<Question>, Vec<Field>)> {
    let schema = &params["requestedSchema"];
    let needed = |key: &str| schema["required"].as_array().is_some_and(|it| it.contains(&key.into()));
    let properties = schema["properties"].as_object()?;
    // Where an agent offers a list and a field for anything else, that is one question.
    let other = |key: &str| {
        let names = [format!("{key}__other"), format!("{key}_other")];
        names
            .into_iter()
            .find(|it| properties.get(it).is_some_and(|it| it["type"] == "string") && !needed(it))
    };
    let folded: Vec<String> = properties
        .iter()
        .filter(|(_, it)| matches!(kind(it), Some(Kind::Choice | Kind::Several)))
        .filter_map(|it| other(it.0))
        .collect();
    let mut questions = Vec::new();
    let mut fields = Vec::new();
    let mut shown: Vec<(&String, &Value)> = properties.iter().filter(|it| !folded.contains(it.0)).collect();
    // The tenth would come before the second.
    let number = |key: &str| key.strip_prefix('q').and_then(|it| it.parse::<u32>().ok());
    let counted = shown.iter().all(|it| number(it.0).is_some());
    if counted {
        shown.sort_by_key(|it| number(it.0));
    }
    for (key, field) in shown {
        let kind = kind(field)?;
        let (choices, options) = match kind {
            Kind::Decision => {
                let choice = |label: &str| Choice { label: label.into(), description: String::new() };
                ([YES, "No"].map(choice).into(), Vec::new())
            }
            Kind::Choice => {
                choices(if field["oneOf"].is_array() { &field["oneOf"] } else { &field["enum"] })?
            }
            Kind::Several => {
                let items = &field["items"];
                choices(if items["anyOf"].is_array() { &items["anyOf"] } else { &items["enum"] })?
            }
            _ => Default::default(),
        };
        let filled = |it: &Value| it.as_str().map(str::trim).filter(|it| !it.is_empty()).map(str::to_owned);
        let message = text(&params["message"]);
        let (title, description) = (filled(&field["title"]), filled(&field["description"]));
        let (header, text) = match (title, description) {
            // Numbered ones have the question itself as their title.
            (Some(title), None) if counted => (String::new(), title),
            (title, description) => {
                (title.unwrap_or_else(|| key.clone()), description.unwrap_or_else(|| message.into()))
            }
        };
        questions.push(Question { header, text, multiple: kind == Kind::Several, options: choices });
        let other = matches!(kind, Kind::Choice | Kind::Several).then(|| other(key)).flatten();
        fields.push(Field { key: key.clone(), kind, needed: needed(key), options, other });
    }
    (!fields.is_empty()).then_some((questions, fields))
}

fn kind(field: &Value) -> Option<Kind> {
    Some(match text(&field["type"]) {
        "string" if field["enum"].is_array() || field["oneOf"].is_array() => Kind::Choice,
        "string" => Kind::Text,
        "array" => Kind::Several,
        "number" => Kind::Number,
        "integer" => Kind::Whole,
        "boolean" => Kind::Decision,
        _ => return None,
    })
}

/// Plain values, or such with a title. Two that look the same are shown by their values.
fn choices(entries: &Value) -> Option<(Vec<Choice>, Options)> {
    let mut found = Vec::new();
    for entry in entries.as_array().filter(|it| !it.is_empty())? {
        let value = entry.as_str().or_else(|| entry["const"].as_str())?;
        let label =
            entry["title"].as_str().map(str::trim).filter(|it| !it.is_empty()).unwrap_or(value.trim());
        found.push((label.to_owned(), text(&entry["description"]).to_owned(), value.to_owned()));
    }
    let labels: Vec<String> = found.iter().map(|it| it.0.clone()).collect();
    for (label, _, value) in &mut found {
        if labels.iter().filter(|it| *it == label).count() > 1 || label.is_empty() {
            *label = format!("{value:?}");
        }
    }
    let options = found.iter().map(|(label, _, value)| (label.clone(), value.clone())).collect();
    Some((found.into_iter().map(|(label, description, _)| Choice { label, description }).collect(), options))
}

/// The answers as the form wants them, or nothing if one is missing that it needs.
pub fn reply(fields: &[Field], choices: &[Vec<String>]) -> Option<Value> {
    let mut content = Map::new();
    for (at, field) in fields.iter().enumerate() {
        let said = choices.get(at).into_iter().flatten().map(|it| it.trim()).filter(|it| !it.is_empty());
        let said: Vec<&str> = said.collect();
        let value =
            |label: &str| field.options.iter().find(|(name, _)| name == label).map(|(_, it)| it.clone());
        let first = said.first().copied();
        let answer = match field.kind {
            Kind::Text => (!said.is_empty()).then(|| said.join(", ").into()),
            Kind::Choice => first.and_then(value).map(Value::from),
            Kind::Several => {
                let values: Vec<String> = said.iter().filter_map(|it| value(it)).collect();
                (!values.is_empty()).then(|| json!(values))
            }
            Kind::Number => first.and_then(|it| it.replace(',', ".").parse::<f64>().ok()).map(Value::from),
            Kind::Whole => first.and_then(|it| it.parse::<i64>().ok()).map(Value::from),
            Kind::Decision => first.map(|it| (it == YES).into()),
        };
        if let (Kind::Several, Some(other)) = (field.kind, &field.other) {
            let own: Vec<&str> = said.iter().copied().filter(|it| value(it).is_none()).collect();
            if !own.is_empty() {
                content.insert(other.clone(), own.join("\n").into());
                content.extend(answer.map(|it| (field.key.clone(), it)));
                continue;
            }
        }
        match (answer, &field.other) {
            (Some(answer), _) => drop(content.insert(field.key.clone(), answer)),
            (None, Some(other)) if first.is_some() => {
                drop(content.insert(other.clone(), said.join(", ").into()))
            }
            (None, _) if field.needed => return None,
            (None, _) => {}
        }
    }
    Some(content.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(choices: &[&[&str]]) -> Vec<Vec<String>> {
        choices.iter().map(|it| it.iter().map(|it| (*it).to_owned()).collect()).collect()
    }

    #[test]
    fn a_form_becomes_questions_and_the_answers_a_form() {
        let params = json!({ "message": "Release", "requestedSchema": { "type": "object", "required": ["how"],
            "properties": {
                "how": { "type": "string", "title": "How", "description": "Which way?", "oneOf": [
                    { "const": "a", "title": "The short way", "description": "Fast" }, { "const": "b", "title": "b" }] },
                "often": { "type": "integer" },
                "sure": { "type": "boolean", "title": "Sure?" },
                "what": { "type": "array", "items": { "type": "string", "enum": ["x", "y"] } },
                "who": { "type": "string", "enum": ["me", "you"] },
                "who_other": { "type": "string" },
            } } });
        let (questions, fields) = questions(&params).unwrap();
        let shown: Vec<_> = questions.iter().map(|it| (it.header.as_str(), it.text.as_str())).collect();
        let expected = [
            ("How", "Which way?"),
            ("often", "Release"),
            ("Sure?", "Release"),
            ("what", "Release"),
            ("who", "Release"),
        ];
        assert_eq!(shown, expected);
        assert_eq!((questions[0].options[0].label.as_str(), questions[3].multiple), ("The short way", true));

        let choices = said(&[&["The short way"], &["3"], &["No"], &["x", "y"], &["the others"]]);
        let answer =
            json!({ "how": "a", "often": 3, "sure": false, "what": ["x", "y"], "who_other": "the others" });
        assert_eq!(reply(&fields, &choices), Some(answer));
        let choices = said(&[&["b"], &["often"], &[], &["z"], &["me"]]);
        assert_eq!(reply(&fields, &choices), Some(json!({ "how": "b", "who": "me" })));
        assert_eq!(reply(&fields, &said(&[&["neither"]])), None, "it has to be one of the two");
    }

    #[test]
    fn numbered_questions_keep_their_order_and_take_own_words() {
        let list = |title: &str| {
            json!({ "type": "array", "title": title,
            "items": { "anyOf": [{ "const": "1", "title": "Red" }, { "const": "2", "title": "Blue" }] } })
        };
        let own = json!({ "type": "string", "title": "Other" });
        let params = json!({ "message": "3 questions", "requestedSchema": { "properties": {
            "q1": list("Colours?"), "q1_other": own, "q10": list("Last?"), "q2": list("Next?") } } });
        let (questions, fields) = questions(&params).unwrap();
        let shown: Vec<_> = questions.iter().map(|it| (it.header.as_str(), it.text.as_str())).collect();
        assert_eq!(shown, [("", "Colours?"), ("", "Next?"), ("", "Last?")]);
        let answer = reply(&fields, &said(&[&["Blue", "Green"], &["Red"], &[]]));
        assert_eq!(answer, Some(json!({ "q1": ["2"], "q1_other": "Green", "q2": ["1"] })));
    }

    #[test]
    fn options_that_look_the_same_show_what_they_stand_for() {
        let entries = json!([{ "const": "a", "title": "One" }, { "const": "b", "title": "One" }, "c"]);
        let labels: Vec<_> = choices(&entries).unwrap().0.into_iter().map(|it| it.label).collect();
        assert_eq!(labels, ["\"a\"", "\"b\"", "c"]);
        let odd = json!({ "requestedSchema": { "properties": { "a": { "type": "object" } } } });
        assert_eq!(questions(&odd), None);
    }
}
