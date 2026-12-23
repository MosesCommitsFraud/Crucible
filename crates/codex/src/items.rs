//! Codex's items as Crucible shows them.

use std::path::Path;

use crucible_agent::{clip, inside};
use crucible_proto::{Attachment, ItemKind, Tool, ToolClass, ToolState};
use serde_json::{Value, json};

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// What an item is for the user. Most are one entry, a change of several files is one for each, and some
/// are nobody's business.
pub fn kinds(item: &Value, workdir: &Path, done: bool) -> Vec<ItemKind> {
    let tool = |name: &str, class, title: String| tool(item, name, class, title);
    match text(&item["type"]) {
        "agentMessage" | "plan" => vec![ItemKind::Text { text: text(&item["text"]).into() }],
        "reasoning" => {
            let parts = |key: &str| {
                let parts = item[key].as_array().into_iter().flatten().filter_map(Value::as_str);
                parts.collect::<Vec<_>>().join("\n\n")
            };
            let thought =
                Some(parts("summary")).filter(|it| !it.is_empty()).unwrap_or_else(|| parts("content"));
            if thought.is_empty() { Vec::new() } else { vec![ItemKind::Thinking { text: thought, done }] }
        }
        "commandExecution" => {
            let (class, title) = command(item, workdir);
            let mut tool = tool("Shell", class, title);
            tool.input = json!({ "command": shell(text(&item["command"])) });
            tool.output = clip(text(&item["aggregatedOutput"]).trim_end());
            vec![ItemKind::Tool(tool)]
        }
        "fileChange" => {
            let changes = item["changes"].as_array().into_iter().flatten();
            changes
                .map(|change| {
                    let path = inside(text(&change["path"]), workdir);
                    let mut tool = tool("Edit", ToolClass::Edit, path.clone());
                    tool.diff = Some(diff(change, &path));
                    ItemKind::Tool(tool)
                })
                .collect()
        }
        "mcpToolCall" => {
            let name = format!("{}: {}", text(&item["server"]), text(&item["tool"]));
            let mut tool = tool(&name, ToolClass::Other, argument(&item["arguments"]));
            tool.input = item["arguments"].clone();
            let blocks = item["result"]["content"].as_array().into_iter().flatten();
            let said: Vec<_> = blocks.filter_map(|it| it["text"].as_str()).collect();
            let error = text(&item["error"]["message"]);
            tool.output = clip(if said.is_empty() { error.to_owned() } else { said.join("\n") }.trim());
            vec![ItemKind::Tool(tool)]
        }
        "dynamicToolCall" => {
            vec![ItemKind::Tool(tool(text(&item["tool"]), ToolClass::Other, argument(&item["arguments"])))]
        }
        "webSearch" => {
            let action = &item["action"];
            let title = [&item["query"], &action["query"], &action["url"]]
                .map(text)
                .into_iter()
                .find(|it| !it.is_empty());
            vec![ItemKind::Tool(tool("Web search", ToolClass::Web, title.unwrap_or_default().into()))]
        }
        // Waiting for agents and closing them says nothing new.
        "collabAgentToolCall" if item["tool"] == "spawnAgent" => {
            let task = text(&item["prompt"]).lines().next().unwrap_or_default();
            let input = json!({ "prompt": item["prompt"], "model": item["model"] });
            vec![ItemKind::Tool(Tool { input, ..tool("Agent", ToolClass::Task, task.into()) })]
        }
        "imageView" => {
            let path = text(&item["path"]);
            let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
            let image = Attachment { name: name.into(), path: path.into(), image: true };
            let tool = tool("Image", ToolClass::Read, inside(path, workdir));
            vec![ItemKind::Tool(Tool { images: vec![image], ..tool })]
        }
        "contextCompaction" if done => {
            vec![ItemKind::Notice { text: crucible_proto::COMPACTED.into() }]
        }
        _ => Vec::new(),
    }
}

/// The steps Codex plans to take, as one entry that changes.
pub fn plan(params: &Value) -> ItemKind {
    let steps = || params["plan"].as_array().into_iter().flatten();
    let state = |step: &Value| text(&step["status"]).to_owned();
    let lines = steps().map(|step| {
        let mark = match state(step).as_str() {
            "completed" => "x",
            "inProgress" => "~",
            _ => " ",
        };
        format!("- [{mark}] {}", text(&step["step"]))
    });
    let current = steps().find(|step| state(step) == "inProgress").map(|step| text(&step["step"]).to_owned());
    ItemKind::Tool(Tool {
        call: "plan".into(),
        name: "Plan".into(),
        class: ToolClass::Todo,
        title: current.unwrap_or_default(),
        input: Value::Null,
        output: lines.collect::<Vec<_>>().join("\n"),
        diff: None,
        state: ToolState::Done,
        parent: None,
        images: Vec::new(),
    })
}

fn tool(item: &Value, name: &str, class: ToolClass, title: String) -> Tool {
    let state = match text(&item["status"]) {
        "inProgress" => ToolState::Running,
        "failed" => ToolState::Failed,
        "declined" | "interrupted" => ToolState::Cancelled,
        _ => ToolState::Done,
    };
    Tool {
        call: text(&item["id"]).into(),
        name: name.into(),
        class,
        title,
        input: Value::Null,
        output: String::new(),
        diff: None,
        state,
        parent: None,
        images: Vec::new(),
    }
}

/// Codex says what it takes a command to do. Only if all of it just looks around, the command does.
fn command(item: &Value, workdir: &Path) -> (ToolClass, String) {
    let actions = item["commandActions"].as_array().map(Vec::as_slice).unwrap_or_default();
    let all =
        |kinds: &[&str]| !actions.is_empty() && actions.iter().all(|it| kinds.contains(&text(&it["type"])));
    let join = |shown: &dyn Fn(&Value) -> String| actions.iter().map(shown).collect::<Vec<_>>().join(", ");
    if all(&["read"]) {
        return (ToolClass::Read, join(&|it| inside(text(&it["path"]), workdir)));
    }
    if all(&["search", "listFiles"]) {
        let title = join(&|it| match (text(&it["query"]), text(&it["path"])) {
            ("", "") => text(&it["command"]).to_owned(),
            ("", path) => inside(path, workdir),
            (query, "") => query.to_owned(),
            (query, path) => format!("{query} in {}", inside(path, workdir)),
        });
        return (ToolClass::Search, title);
    }
    (ToolClass::Command, shell(text(&item["command"])))
}

/// Codex runs everything through a shell; what the shell is told is the command.
pub fn shell(command: &str) -> String {
    let told = command
        .split_once(" -lc ")
        .or_else(|| command.split_once(" -c "))
        .filter(|(shell, _)| !shell.contains(' '));
    let Some((_, told)) = told else { return command.to_owned() };
    let unquoted =
        [('\'', r"'\''", "'"), ('"', r#"\""#, "\"")].into_iter().find_map(|(quote, escaped, plain)| {
            let inner = told.strip_prefix(quote)?.strip_suffix(quote)?;
            Some(inner.replace(escaped, plain))
        });
    unquoted.unwrap_or_else(|| told.to_owned())
}

/// The change as a unified diff. Codex leaves out the header, and gives only the text of a new or deleted
/// file.
fn diff(change: &Value, path: &str) -> String {
    let body = text(&change["diff"]);
    let whole = |mark: char| {
        let mut diff: String = body.lines().map(|line| format!("{mark}{line}\n")).collect();
        let lines = body.lines().count();
        let hunk =
            if mark == '+' { format!("@@ -0,0 +1,{lines} @@\n") } else { format!("@@ -1,{lines} +0,0 @@\n") };
        diff.insert_str(0, &hunk);
        diff
    };
    match text(&change["kind"]["type"]) {
        "add" => format!("--- /dev/null\n+++ {path}\n{}", whole('+')),
        "delete" => format!("--- {path}\n+++ /dev/null\n{}", whole('-')),
        _ => {
            let body = body.split("\n\nMoved to: ").next().unwrap_or_default().trim_end_matches('\n');
            let target = change["kind"]["move_path"].as_str().unwrap_or(path);
            let header =
                if body.starts_with("---") { String::new() } else { format!("--- {path}\n+++ {target}\n") };
            format!("{header}{body}\n")
        }
    }
}

/// The argument that says most about a call.
fn argument(arguments: &Value) -> String {
    let keys = ["path", "file_path", "query", "url", "command", "name", "title"];
    let found = keys.iter().find_map(|key| arguments[*key].as_str());
    found.and_then(|it| it.lines().next()).unwrap_or_default().to_owned()
}
