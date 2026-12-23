//! Tool calls as Crucible shows them.

use std::path::Path;

use crucible_acp::tools::{self, text};
use crucible_proto::{Tool, ToolClass, ToolState};
use serde_json::{Value, json};

/// What Crucible shows in another way.
const ELSEWHERE: [&str; 4] = ["write_todos", "request_user_input", "workflow", "subagent_spawn"];

pub fn hidden(item: &Value) -> bool {
    ELSEWHERE.contains(&text(&item["tool"])) && item["status"] != "failed"
}

/// Work that others do, and that may go on after the turn.
pub fn helper(item: &Value) -> bool {
    matches!(text(&item["kind"]), "subagent" | "workflow")
}

pub fn state(item: &Value) -> ToolState {
    match text(&item["status"]) {
        "inProgress" if item["kind"] == "subagent" && item["controlStatus"] == "resultReady" => {
            ToolState::Done
        }
        "inProgress" => ToolState::Running,
        "completed" => ToolState::Done,
        "cancelled" => ToolState::Cancelled,
        _ => ToolState::Failed,
    }
}

pub fn tool(item: &Value, workdir: &Path) -> Tool {
    let mut tool = if helper(item) { of_helper(item) } else { of_call(item, workdir) };
    tool.call = text(&item["itemId"]).into();
    tool.state = state(item);
    let why = text(&item["failureReason"]);
    if tool.state == ToolState::Failed && !why.is_empty() && !tool.output.contains(why) {
        tool.output = [why, &tool.output].join("\n").trim_end().to_owned();
    }
    tool
}

/// A call as it was made. `name` and `arguments` are also known when it asks for permission.
pub fn call(name: &str, arguments: &str, workdir: &Path) -> Tool {
    let mut input: Value = serde_json::from_str(arguments).unwrap_or_default();
    for (theirs, ours) in [("file_path", "path"), ("filePath", "path"), ("cmd", "command")] {
        if let Some(value) = input[theirs].as_str().map(str::to_owned)
            && let Some(input) = input.as_object_mut()
        {
            input.remove(theirs);
            input.insert(ours.into(), value.into());
        }
    }
    let change = |keys: &[&str]| keys.iter().find_map(|it| input[*it].as_str()).map(str::to_owned);
    let new = change(&["new_string", "new_str", "newStr", "newText", "content"]);
    let old = change(&["old_string", "old_str", "oldStr", "oldText"]);
    let kind = kind(name);
    let mut content = json!([]);
    if let Some(new) = new.filter(|_| kind == "edit" && input["path"].is_string()) {
        content = json!([{ "type": "diff", "path": input["path"], "oldText": old, "newText": new }]);
        for key in
            ["new_string", "new_str", "newStr", "newText", "old_string", "old_str", "oldStr", "oldText"]
        {
            input.as_object_mut().and_then(|it| it.remove(key));
        }
    }
    let mut tool = blank(name);
    let call = json!({ "kind": kind, "rawInput": input, "title": name, "content": content });
    tools::update(&mut tool, &call, workdir);
    tool
}

fn kind(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    let any = |parts: &[&str]| parts.iter().any(|it| name.contains(it));
    // One of an MCP server only sounds like it.
    if name.starts_with("mcp") || name.contains("__") || name.starts_with("subagent") {
        "other"
    } else if any(&["shell", "bash", "exec_command"]) {
        "execute"
    } else if any(&["write", "edit", "patch"]) {
        "edit"
    } else if any(&["web", "browse", "fetch"]) {
        "fetch"
    } else if any(&["grep", "glob", "search", "find"]) {
        "search"
    } else if any(&["read", "list_dir"]) {
        "read"
    } else {
        "other"
    }
}

fn of_call(item: &Value, workdir: &Path) -> Tool {
    let own = item["kind"] == "userShell";
    let name = item["tool"].as_str().unwrap_or(if own { "bash" } else { text(&item["kind"]) });
    let command = item["commandText"].as_str().map(|it| json!({ "command": it }).to_string());
    let mut tool = call(name, command.as_deref().unwrap_or(text(&item["args"])), workdir);
    let said = [&item["visibleOutput"], &item["result"]["summary"], &item["text"], &item["fallbackText"]];
    let said = said.into_iter().find_map(Value::as_str).unwrap_or_default();
    // A command's output comes in a report about it.
    let report: Value = match tool.class {
        ToolClass::Command => serde_json::from_str(said).unwrap_or_default(),
        _ => Value::Null,
    };
    let said = report["output"].as_str().unwrap_or(said);
    if tool.diff.is_none() || state(item) == ToolState::Failed {
        tool.output = crucible_agent::clip(said.trim_end());
    }
    tool
}

fn of_helper(item: &Value) -> Tool {
    let named = |keys: &[&str]| {
        let mut names = keys.iter().map(|it| text(&item[*it]).trim());
        names.find(|it| !it.is_empty()).unwrap_or_default().to_owned()
    };
    let first = |it: String| it.lines().next().unwrap_or_default().to_owned();
    let mut tool = blank(text(&item["kind"]));
    tool.class = ToolClass::Task;
    if item["kind"] == "subagent" {
        tool.title = first(named(&["role", "objective", "fallbackText"]));
        tool.input = json!({ "description": tool.title, "prompt": named(&["objective", "fallbackText"]) });
        let result = &item["result"];
        tool.output =
            crucible_agent::clip(result["text"].as_str().unwrap_or(text(&result["summary"])).trim_end());
    } else {
        tool.title = first(named(&["entryId", "fallbackText"]));
        tool.input = json!({ "description": tool.title });
        let summary = text(&item["finalSummary"]);
        let parts = item["children"].as_array().into_iter().flatten().enumerate().map(part);
        let parts = parts.chain((!summary.is_empty()).then(|| format!("\n{summary}")));
        tool.output = crucible_agent::clip(&parts.collect::<Vec<_>>().join("\n"));
    }
    tool
}

/// One agent of a workflow, as a line.
fn part((at, child): (usize, &Value)) -> String {
    let name = child["label"].as_str().map_or_else(|| format!("Agent {}", at + 1), str::to_owned);
    let failed = child["failureReason"].as_str().or(child["failureKind"].as_str());
    let (mark, how) = match (failed, text(&child["terminal"])) {
        (Some(why), _) => ("x", format!(": {why}")),
        (None, "completed") => ("x", String::new()),
        (None, "") if child["status"] == "scheduled" => (" ", String::new()),
        (None, "") => ("~", String::new()),
        (None, other) => ("x", format!(": {other}")),
    };
    format!("- [{mark}] {name}{how}")
}

fn blank(name: &str) -> Tool {
    Tool {
        call: String::new(),
        name: name.into(),
        class: ToolClass::Other,
        title: String::new(),
        input: Value::Null,
        output: String::new(),
        diff: None,
        state: ToolState::Running,
        parent: None,
        images: Vec::new(),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_command_shows_what_it_said() {
        let report = json!({ "chunk_id": "exec-1-1", "exit_code": 0, "output": "a\nb\n" }).to_string();
        let item = json!({ "itemId": "i", "kind": "toolCall", "tool": "bash", "status": "completed",
            "args": "{\"command\":\"ls\",\"description\":\"Lists\"}", "visibleOutput": report });
        let tool = tool(&item, Path::new("/work"));
        assert_eq!(
            (tool.class, tool.title.as_str(), tool.output.as_str()),
            (ToolClass::Command, "ls", "a\nb")
        );
        assert_eq!(tool.state, ToolState::Done);
    }

    #[test]
    fn an_edit_is_shown_as_a_change() {
        let arguments = json!({ "file_path": "a.rs", "old_string": "a", "new_string": "b" }).to_string();
        let tool = call("edit_file", &arguments, Path::new("/work"));
        assert_eq!((tool.class, tool.title.as_str()), (ToolClass::Edit, "a.rs"));
        assert!(tool.diff.unwrap().contains("-a\n+b"));
        assert_eq!(tool.input, json!({ "path": "a.rs" }));
        // It may still be written.
        assert_eq!(call("edit_file", "{\"file_p", Path::new("/work")).title, "edit_file");
    }

    #[test]
    fn a_failure_says_why() {
        let item = json!({ "itemId": "i", "kind": "toolCall", "tool": "workflow", "status": "failed",
            "failureReason": "no script" });
        assert!(!hidden(&item));
        let tool = tool(&item, Path::new("/work"));
        assert_eq!((tool.output.as_str(), tool.state), ("no script", ToolState::Failed));
    }
}
