//! Tool calls as Crucible shows them, and what may be done without asking.

use std::path::Path;

use crucible_acp::rights::{self, Touched};
use crucible_acp::tools::{text, title};
use crucible_agent::clip;
use crucible_proto::{Mode, Tool, ToolClass, ToolState};
use serde_json::{Value, json};

pub fn new(call: &str, name: &str, input: &Value, workdir: &Path) -> Tool {
    let mut input = input.clone();
    // Pi leaves out such a sign itself.
    if let Some(path) = input["path"].as_str().and_then(|it| it.strip_prefix('@')).map(str::to_owned) {
        input["path"] = path.into();
    }
    let class = match name {
        "bash" | "powershell" => ToolClass::Command,
        "read" | "ls" => ToolClass::Read,
        "grep" | "find" => ToolClass::Search,
        "edit" | "write" => ToolClass::Edit,
        "subagent" => ToolClass::Task,
        _ => ToolClass::Other,
    };
    let shown = match class {
        ToolClass::Task => text(&input["agent"]).to_owned(),
        _ => title(&input, workdir),
    };
    Tool {
        call: call.into(),
        name: name.into(),
        class,
        title: if shown.is_empty() { name.into() } else { shown },
        input,
        output: String::new(),
        diff: None,
        state: ToolState::Running,
        parent: None,
        images: Vec::new(),
    }
}

/// Fills in what came out of it, so far or in the end.
pub fn result(tool: &mut Tool, result: &Value) {
    let said = words(&result["content"]);
    if !said.is_empty() {
        tool.output = clip(said.trim_end());
    }
    if let Some(patch) = result["details"]["patch"].as_str().filter(|it| !it.trim().is_empty()) {
        tool.diff = Some(patch.to_owned());
        // It only says that the edit worked, and the input repeats the change.
        tool.output.clear();
        if let Some(input) = tool.input.as_object_mut() {
            ["edits", "oldText", "newText", "content"].iter().for_each(|key| {
                input.remove(*key);
            });
        }
    }
}

/// The text of a message or a result, which may also be plain.
pub fn words(content: &Value) -> String {
    let parts = content.as_array().into_iter().flatten().filter_map(|it| it["text"].as_str());
    content.as_str().map_or_else(|| parts.collect::<Vec<_>>().join("\n"), str::to_owned)
}

/// Whether one of Pi's own tools may change this file without asking.
pub fn allowed(mode: Mode, name: &str, input: &Value, workdir: &Path) -> bool {
    if !matches!(name, "edit" | "write") {
        return false;
    }
    let path = ["path", "file_path"].iter().find_map(|it| input[*it].as_str()).unwrap_or_default();
    let mut touched = Touched::default();
    touched.add(&json!({ "rawInput": { "path": path } }));
    plain(path) && rights::allowed(mode, ToolClass::Edit, &touched, workdir)
}

/// Whether Pi and the system understand a path as it is written. Pi goes from `~` to the user's own folder, and
/// Windows has names that mean something else.
fn plain(path: &str) -> bool {
    let odd = |it: char| it.is_control() || it.is_whitespace() && it != ' ';
    if path.is_empty() || path.starts_with(['~', '@']) || path.starts_with("file:") || path.contains(odd) {
        return false;
    }
    if cfg!(not(windows)) {
        return true;
    }
    let drive = path.as_bytes().get(1) == Some(&b':');
    let rest = if drive { &path[2..] } else { path };
    let rooted = rest.starts_with(['/', '\\']);
    let parts = rest.split(['/', '\\']).all(|it| {
        let stem = it.split('.').next().unwrap_or_default().trim_end().to_ascii_lowercase();
        let device = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
            || (stem.starts_with("com") || stem.starts_with("lpt")) && stem.chars().count() == 4;
        it == "." || !it.ends_with(['.', ' ']) && !it.contains([':', '<', '>', '"', '|', '?', '*']) && !device
    });
    drive == rooted && parts
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_shown_as_such() {
        let input = json!({ "path": "@src/a.rs", "edits": [{ "oldText": "a", "newText": "b" }] });
        let mut tool = new("c", "edit", &input, Path::new("/work"));
        assert_eq!((tool.class, tool.title.as_str()), (ToolClass::Edit, "src/a.rs"));
        let done =
            json!({ "content": [{ "type": "text", "text": "Edited" }], "details": { "patch": "-a\n+b" } });
        result(&mut tool, &done);
        assert_eq!((tool.diff.as_deref(), tool.output.as_str()), (Some("-a\n+b"), ""));
        assert_eq!(tool.input, json!({ "path": "src/a.rs" }));
    }

    #[test]
    fn only_changes_in_the_folder_go_through() {
        let folder = tempfile::tempdir().unwrap();
        let may = |mode, name: &str, path: &str| allowed(mode, name, &json!({ "path": path }), folder.path());
        assert!(may(Mode::AcceptEdits, "write", "new/a.txt"));
        assert!(may(Mode::AcceptEdits, "edit", folder.path().join("a.txt").to_str().unwrap()));
        assert!(!may(Mode::Supervised, "write", "a.txt") && !may(Mode::AcceptEdits, "bash", "a.txt"));
        for path in ["../a.txt", "~/a.txt", "@a.txt", "file:///a.txt", "", "a\u{a0}b"] {
            assert!(!may(Mode::AcceptEdits, "write", path), "{path}");
        }
        if cfg!(windows) {
            for path in ["C:a.txt", "\\a.txt", "nul.txt", "a.txt:b", "a.", "com1"] {
                assert!(!may(Mode::AcceptEdits, "write", path), "{path}");
            }
        }
    }
}
