//! One question to Claude Code apart from every session: without hooks and MCP servers, without tools that could
//! change something, and without leaving a conversation behind.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, Result, bail};
use crucible_agent::Environment;
use crucible_agent::question::{Question, Said, run};
use serde_json::{Map, Value, json};
use tempfile::NamedTempFile;
use tokio::process::Command;

use crate::protocol;

/// Versions before 2.0.63 do not know it and keep the conversation.
const KEEPS_NOTHING: &str = "--no-session-persistence";
/// All it may use to study a folder. Whatever is not in the second one is refused, and the third wins over that: Git
/// could write its output anywhere.
const TOOLS: &str = "Read,Grep,Glob,Bash";
const ALLOWED: &str = "Read,Grep,Glob,Bash(git diff:*),Bash(git log:*),Bash(git show:*)";
const DENIED: &str = "Bash(git * --output*),Bash(git * -o *)";
const NO_HOOKS: &str = r#"{"disableAllHooks":true}"#;
/// What its own diagnosis begins with, which says nothing about the cause.
const DIAGNOSIS: &str = "[ede_diagnostic]";

/// How it is asked. Not every version and model takes everything.
#[derive(Clone, Copy)]
struct Way {
    keeps_nothing: bool,
    /// Images only come in with messages of JSON.
    images: bool,
    /// The administrator chose the MCP servers. It then has no others, and refuses to be told so.
    managed: bool,
}

/// `home` is the folder with the user's settings.
pub async fn answer(
    program: &Path,
    environment: &Environment,
    home: Option<&Path>,
    question: &Question,
) -> Result<Value> {
    // They may hold secrets, which everybody could read among the arguments.
    let file = if question.purpose.studies() {
        let mut file = NamedTempFile::new().context("the settings cannot be written")?;
        file.write_all(own_settings(home).to_string().as_bytes())?;
        Some(file.into_temp_path())
    } else {
        None
    };
    let settings = file.as_ref().map_or(NO_HOOKS.into(), |it| it.to_string_lossy());
    let mut way =
        Way { keeps_nothing: true, images: !question.prompt.images.is_empty(), managed: managed().is_file() };
    loop {
        let mut command = Command::new(program);
        command
            .args(arguments(question, way, &settings))
            .current_dir(&question.folder)
            .envs(environment.clone());
        command.env_remove("CLAUDECODE").env_remove("CLAUDE_CODE_ENTRYPOINT");
        let said = run(command, "Claude Code", &input(question, way)).await?;
        if !said.worked
            && way.keeps_nothing
            && said.errors.contains(&format!("unknown option '{KEEPS_NOTHING}'"))
        {
            way.keeps_nothing = false;
        } else if !said.worked && way.images {
            // A model behind another address may not take them.
            way.images = false;
        } else {
            return read(&said);
        }
    }
}

/// The user's own settings, which say how to reach the model. Of their rules only those stay that forbid something:
/// the others would allow more than there is to do. The folder it studies may come from anybody, so none are read there.
fn own_settings(home: Option<&Path>) -> Value {
    let read = home.and_then(|it| std::fs::read(it.join("settings.json")).ok());
    let read: Option<Map<String, Value>> = read.and_then(|it| serde_json::from_slice(&it).ok());
    let mut settings = read.unwrap_or_default();
    let denied = settings.remove("permissions").and_then(|mut it| it.get_mut("deny").map(Value::take));
    if let Some(denied) = denied.filter(Value::is_array) {
        settings.insert("permissions".into(), json!({ "deny": denied }));
    }
    settings.insert("disableAllHooks".into(), true.into());
    settings.into()
}

fn managed() -> &'static Path {
    Path::new(if cfg!(windows) {
        r"C:\Program Files\ClaudeCode\managed-mcp.json"
    } else if cfg!(target_os = "macos") {
        "/Library/Application Support/ClaudeCode/managed-mcp.json"
    } else {
        "/etc/claude-code/managed-mcp.json"
    })
}

fn arguments(question: &Question, way: Way, settings: &str) -> Vec<String> {
    let mut arguments = vec!["-p".to_owned()];
    let mut add = |more: &[&str]| arguments.extend(more.iter().map(|it| (*it).to_owned()));
    if way.images {
        add(&["--input-format", "stream-json", "--output-format", "stream-json", "--verbose"]);
    } else {
        add(&["--output-format", "json"]);
    }
    add(&["--json-schema", &question.shape.to_string(), "--model", &question.model]);
    if let Some(effort) = &question.effort {
        add(&["--effort", effort]);
    }
    add(&["--settings", settings]);
    if question.purpose.studies() {
        add(&["--tools", TOOLS, "--allowedTools", ALLOWED, "--disallowedTools", DENIED]);
        add(&["--setting-sources", ""]);
    } else {
        add(&["--tools", ""]);
    }
    add(&["--disable-slash-commands"]);
    if way.keeps_nothing {
        add(&[KEEPS_NOTHING]);
    }
    if !way.managed {
        add(&["--strict-mcp-config"]);
    }
    add(&["--permission-mode", "dontAsk"]);
    arguments
}

fn input(question: &Question, way: Way) -> String {
    if !way.images {
        return question.prompt.text.clone();
    }
    protocol::user(&uuid::Uuid::now_v7().to_string(), &question.prompt, false)
}

/// Its answer is one object, a list of all messages, or a line for each of them.
fn read(said: &Said) -> Result<Value> {
    let whole = serde_json::from_str(&said.output);
    let messages = match whole {
        Ok(Value::Array(messages)) => messages,
        Ok(message) => vec![message],
        Err(_) => said.output.lines().filter_map(|it| serde_json::from_str(it).ok()).collect(),
    };
    // It says on its output what went wrong. The errors may hold no more than a notice.
    let wrong = messages.iter().rev().find_map(problem);
    if !said.worked || wrong.is_some() {
        let told = said.errors.trim();
        bail!(
            "{}",
            wrong.as_deref().unwrap_or(if told.is_empty() { "Claude Code gave no answer" } else { told })
        );
    }
    let answer =
        messages.into_iter().rev().find_map(|mut it| it.get_mut("structured_output").map(Value::take));
    answer.filter(|it| !it.is_null()).context("Claude Code gave no answer")
}

fn problem(message: &Value) -> Option<String> {
    if message["is_error"] != true {
        return None;
    }
    let errors = message["errors"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let errors = errors.filter(|it| !it.starts_with(DIAGNOSIS)).collect::<Vec<_>>().join("\n");
    let said = message["result"].as_str().unwrap_or(&errors).trim();
    Some(if said.is_empty() { "Claude Code gave no answer" } else { said }.to_owned())
}

#[cfg(test)]
mod tests {
    use crucible_agent::prompt::Image;
    use crucible_agent::question::Purpose;
    use crucible_proto::Blob;

    use super::*;

    fn question() -> Question {
        Question {
            purpose: Purpose::Title,
            prompt: "Name this".into(),
            shape: json!({ "type": "object" }),
            folder: "/none".into(),
            model: "haiku".into(),
            effort: None,
        }
    }

    const WAY: Way = Way { keeps_nothing: true, images: false, managed: false };

    #[test]
    fn it_gets_no_tools_and_keeps_nothing() {
        assert_eq!(
            arguments(&question(), WAY, NO_HOOKS),
            [
                "-p",
                "--output-format",
                "json",
                "--json-schema",
                r#"{"type":"object"}"#,
                "--model",
                "haiku",
                "--settings",
                r#"{"disableAllHooks":true}"#,
                "--tools",
                "",
                "--disable-slash-commands",
                "--no-session-persistence",
                "--strict-mcp-config",
                "--permission-mode",
                "dontAsk",
            ]
        );
        assert_eq!(input(&question(), WAY), "Name this");
        let told = Question { effort: Some("low".into()), ..question() };
        let told = arguments(&told, Way { keeps_nothing: false, managed: true, ..WAY }, NO_HOOKS);
        assert!(told.windows(2).any(|it| it == ["--effort", "low"]));
        assert!(!told.iter().any(|it| it == KEEPS_NOTHING || it == "--strict-mcp-config"));
    }

    #[test]
    fn it_only_reads_what_it_studies() {
        let question = Question { purpose: Purpose::Guide, ..question() };
        let told = arguments(&question, WAY, "/own.json");
        let has = |it: [&str; 2]| told.windows(2).any(|two| two == it);
        assert!(has(["--settings", "/own.json"]) && has(["--setting-sources", ""]));
        assert!(has(["--tools", TOOLS]) && has(["--allowedTools", ALLOWED]));
        assert!(has(["--disallowedTools", DENIED]) && has(["--permission-mode", "dontAsk"]));

        let home = tempfile::tempdir().unwrap();
        assert_eq!(own_settings(Some(home.path())), json!({ "disableAllHooks": true }));
        let settings = json!({
            "env": { "ANTHROPIC_BASE_URL": "https://a.example" },
            "permissions": { "allow": ["Write"], "defaultMode": "bypassPermissions", "deny": ["Read(.env)"] },
        });
        std::fs::write(home.path().join("settings.json"), settings.to_string()).unwrap();
        let own = own_settings(Some(home.path()));
        assert_eq!(own["permissions"], json!({ "deny": ["Read(.env)"] }));
        assert_eq!(own["env"], settings["env"]);
    }

    #[test]
    fn images_come_as_a_message() {
        let mut question = question();
        question.prompt.images =
            vec![Image { path: "/i".into(), media: "image/png", data: Blob(vec![1, 2, 3]) }];
        let way = Way { images: true, ..WAY };
        assert!(
            arguments(&question, way, NO_HOOKS).windows(2).any(|it| it == ["--input-format", "stream-json"])
        );
        let input: Value = serde_json::from_str(&input(&question, way)).unwrap();
        let content = &input["message"]["content"];
        assert_eq!((&input["type"], &content[1]["text"]), (&json!("user"), &json!("Name this")));
        assert_eq!(content[0]["source"]["media_type"], "image/png");
    }

    #[test]
    fn the_answer_is_found_in_every_form() {
        let said = |output: &str, worked| Said { output: output.into(), errors: "a notice".into(), worked };
        let result = r#"{"type":"result","is_error":false,"structured_output":{"title":"A"}}"#;
        let list = format!(r#"[{{"type":"system"}},{result}]"#);
        let lines = format!("{{\"type\":\"system\"}}\n{result}\n");
        for output in [result, &list, &lines] {
            assert_eq!(read(&said(output, true)).unwrap(), json!({ "title": "A" }));
        }
        let error = |output: &str, worked| read(&said(output, worked)).unwrap_err().to_string();
        let limit = r#"{"type":"result","is_error":true,"result":"You've hit your limit"}"#;
        assert_eq!(error(limit, false), "You've hit your limit");
        let errors = r#"{"is_error":true,"errors":["[ede_diagnostic] x","No shape"]}"#;
        assert_eq!(error(errors, true), "No shape");
        assert_eq!(error("", false), "a notice");
        assert_eq!(error(r#"{"type":"result","result":"words"}"#, true), "Claude Code gave no answer");
    }
}
