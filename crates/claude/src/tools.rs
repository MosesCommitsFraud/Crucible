//! Claude Code's tools as Crucible shows them.

use std::path::Path;

use crucible_agent::{clip, inside};
use crucible_proto::ToolClass;
use serde_json::{Value, json};

pub fn class(name: &str) -> ToolClass {
    match name {
        "Read" | "LS" | "NotebookRead" => ToolClass::Read,
        "Grep" | "Glob" | "ToolSearch" => ToolClass::Search,
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => ToolClass::Edit,
        "Bash" | "PowerShell" => ToolClass::Command,
        "WebFetch" | "WebSearch" => ToolClass::Web,
        "Agent" | "Task" => ToolClass::Task,
        "TodoWrite" | "TaskCreate" | "TaskUpdate" => ToolClass::Todo,
        _ => ToolClass::Other,
    }
}

/// `mcp__server__tool` reads better as `server: tool`.
pub fn name(claude: &str) -> String {
    match claude.strip_prefix("mcp__").and_then(|rest| rest.split_once("__")) {
        Some((server, tool)) => format!("{server}: {tool}"),
        None => claude.into(),
    }
}

/// The rules that let this call through for the rest of the session, after what Claude `suggests`.
pub fn rules(claude: &str, suggests: &Value) -> Value {
    // The mode stays the one that Crucible shows.
    let kept = suggests.as_array().into_iter().flatten().filter(|it| it["type"] != "setMode");
    let kept = kept.cloned().map(|mut it| {
        it["destination"] = "session".into();
        it
    });
    let kept: Vec<Value> = kept.collect();
    if !kept.is_empty() {
        return kept.into();
    }
    let rule = json!({ "toolName": claude });
    json!([{ "type": "addRules", "rules": [rule], "behavior": "allow", "destination": "session" }])
}

/// One line that says what the call is about.
pub fn title(input: &Value, workdir: &Path) -> String {
    for key in ["file_path", "notebook_path", "path"] {
        if let Some(path) = input[key].as_str() {
            let shown = inside(path, workdir);
            return match input["pattern"].as_str() {
                Some(pattern) => format!("{pattern} in {shown}"),
                None => shown,
            };
        }
    }
    let question = input["questions"][0]["question"].as_str();
    ["command", "pattern", "url", "query", "description", "subject", "skill"]
        .iter()
        .find_map(|key| input[*key].as_str())
        .or(question)
        .and_then(|text| text.lines().find(|line| !line.trim().is_empty()))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// The text of a result: a string, or a list of blocks.
pub fn output(content: &Value) -> String {
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => {
            blocks.iter().filter_map(|it| it["text"].as_str()).collect::<Vec<_>>().join("\n")
        }
        _ => String::new(),
    };
    let text = text.trim().trim_start_matches("<tool_use_error>").trim_end_matches("</tool_use_error>");
    clip(text)
}

/// The task and the file that the result of a command names which goes on in the background.
pub fn file(result: &str) -> Option<(&str, &str)> {
    const ENDS: &str = ".output";
    let rest = result.split_once("Output is being written to: ")?.1.lines().next()?;
    let file = &rest[..rest.find(ENDS)? + ENDS.len()];
    let (folder, name) = file.rsplit_once(['/', '\\'])?;
    let in_tasks = folder.ends_with("tasks") && Path::new(file).is_absolute();
    in_tasks.then_some((name.strip_suffix(ENDS)?, file))
}

/// The change as a unified diff, from the structured part of an edit's result.
pub fn diff(result: &Value, path: &str) -> Option<String> {
    if result["type"] == "create" {
        let content = result["content"].as_str()?;
        let lines: Vec<&str> = content.lines().collect();
        let mut diff = format!("--- /dev/null\n+++ {path}\n@@ -0,0 +1,{} @@\n", lines.len());
        lines.iter().for_each(|line| diff.extend(["+", line, "\n"]));
        return Some(diff);
    }
    let hunks = result["structuredPatch"].as_array().filter(|it| !it.is_empty())?;
    let mut diff = format!("--- {path}\n+++ {path}\n");
    for hunk in hunks {
        let number = |key: &str| hunk[key].as_u64().unwrap_or(0);
        let (old, new) = (number("oldStart"), number("newStart"));
        diff.push_str(&format!("@@ -{old},{} +{new},{} @@\n", number("oldLines"), number("newLines")));
        for line in hunk["lines"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            diff.extend([line, "\n"]);
        }
    }
    Some(diff)
}
