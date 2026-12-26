//! Tool calls as Crucible shows them.

use std::path::Path;

use crucible_agent::{clip, inside};
use crucible_proto::{Tool, ToolClass, ToolState};
use serde_json::Value;

use crate::rights::local;

pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// Fills in what an update of a call says. Updates only name what changed.
pub fn update(tool: &mut Tool, call: &Value, workdir: &Path) {
    if let Some(kind) = call["kind"].as_str() {
        tool.class = class(kind);
    }
    if call["rawInput"].as_object().is_some_and(|it| !it.is_empty()) {
        tool.input = call["rawInput"].clone();
        if !tool.input["subagent_type"].is_null() {
            tool.class = ToolClass::Task;
        }
    }
    let named = text(&call["title"]);
    if tool.name.is_empty() {
        tool.name = call["name"].as_str().unwrap_or(named).into();
    }
    let title = title(&tool.input, workdir);
    if !title.is_empty() {
        tool.title = title;
    } else if !named.is_empty() {
        tool.title = named.to_owned();
    }
    match text(&call["status"]) {
        "pending" | "in_progress" => tool.state = ToolState::Running,
        "completed" => tool.state = ToolState::Done,
        "failed" => tool.state = ToolState::Failed,
        _ => {}
    }
    let blocks = || call["content"].as_array().into_iter().flatten();
    let said: Vec<_> = blocks().filter_map(|it| it["content"]["text"].as_str()).collect();
    if !said.is_empty() {
        tool.output = clip(said.join("\n").trim_end());
    }
    let written = call["rawOutput"]["metadata"]["diff"].as_str().filter(|it| !it.trim().is_empty());
    let diff = written.map(str::to_owned).or_else(|| {
        let diffs: String = blocks().filter(|it| it["type"] == "diff").map(|it| diff(it, workdir)).collect();
        (!diffs.is_empty()).then_some(diffs)
    });
    if tool.class == ToolClass::Edit
        && let Some(diff) = diff
    {
        tool.diff = Some(diff);
        // It only says that the edit worked, and the input repeats the change.
        tool.output.clear();
        if let Some(input) = tool.input.as_object_mut() {
            ["content", "text", "oldString", "newString", "patchText"].iter().for_each(|key| {
                input.remove(*key);
            });
        }
    }
}

fn class(kind: &str) -> ToolClass {
    match kind {
        "read" => ToolClass::Read,
        "search" => ToolClass::Search,
        "edit" | "delete" | "move" => ToolClass::Edit,
        "execute" => ToolClass::Command,
        "fetch" => ToolClass::Web,
        _ => ToolClass::Other,
    }
}

/// One line that says what the call is about.
pub fn title(input: &Value, workdir: &Path) -> String {
    let path = ["filePath", "path"].iter().find_map(|key| input[*key].as_str()).map(|it| inside(it, workdir));
    let line =
        ["command", "pattern", "query", "url", "description"].iter().find_map(|key| input[*key].as_str());
    let line =
        line.and_then(|it| it.lines().find(|line| !line.trim().is_empty())).map(|it| it.trim().to_owned());
    match (line, path) {
        (Some(line), Some(path)) if !input["pattern"].is_null() => format!("{line} in {path}"),
        (_, Some(path)) => path,
        (line, None) => line.unwrap_or_default(),
    }
}

/// A unified diff of an old and a new text, as one hunk between the lines both share at either end.
fn diff(change: &Value, workdir: &Path) -> String {
    let path = inside(local(text(&change["path"])), workdir);
    let (old, new) = (change["oldText"].as_str(), text(&change["newText"]));
    let before: Vec<&str> = old.unwrap_or_default().lines().collect();
    let after: Vec<&str> = new.lines().collect();
    let start = before.iter().zip(&after).take_while(|(a, b)| a == b).count();
    let end =
        before[start..].iter().rev().zip(after[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (removed, added) = (&before[start..before.len() - end], &after[start..after.len() - end]);
    let place = |lines: &[&str]| format!("{},{}", start + usize::from(!lines.is_empty()), lines.len());
    let from = if old.is_some() { &path } else { "/dev/null" };
    let mut diff = format!("--- {from}\n+++ {path}\n@@ -{} +{} @@\n", place(removed), place(added));
    removed.iter().for_each(|line| diff.extend(["-", line, "\n"]));
    added.iter().for_each(|line| diff.extend(["+", line, "\n"]));
    diff
}
