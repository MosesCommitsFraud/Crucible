//! One question to Claude Code apart from every session: without tools, hooks and MCP servers, and without leaving a
//! conversation behind.

use std::path::Path;

use anyhow::{Context, Result, bail};
use crucible_agent::Environment;
use crucible_agent::question::{Question, Said, run};
use serde_json::Value;
use tokio::process::Command;

use crate::protocol;

/// Versions before 2.0.63 do not know it and keep the conversation.
const KEEPS_NOTHING: &str = "--no-session-persistence";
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

pub async fn answer(program: &Path, environment: &Environment, question: &Question) -> Result<Value> {
    let mut way =
        Way { keeps_nothing: true, images: !question.prompt.images.is_empty(), managed: managed().is_file() };
    loop {
        let mut command = Command::new(program);
        command.args(arguments(question, way)).current_dir(&question.folder).envs(environment.clone());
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

fn managed() -> &'static Path {
    Path::new(if cfg!(windows) {
        r"C:\Program Files\ClaudeCode\managed-mcp.json"
    } else if cfg!(target_os = "macos") {
        "/Library/Application Support/ClaudeCode/managed-mcp.json"
    } else {
        "/etc/claude-code/managed-mcp.json"
    })
}

fn arguments(question: &Question, way: Way) -> Vec<String> {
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
    add(&["--settings", r#"{"disableAllHooks":true}"#, "--tools", "", "--disable-slash-commands"]);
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
    use serde_json::json;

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
            arguments(&question(), WAY),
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
        let told = arguments(&told, Way { keeps_nothing: false, managed: true, ..WAY });
        assert!(told.windows(2).any(|it| it == ["--effort", "low"]));
        assert!(!told.iter().any(|it| it == KEEPS_NOTHING || it == "--strict-mcp-config"));
    }

    #[test]
    fn images_come_as_a_message() {
        let mut question = question();
        question.prompt.images =
            vec![Image { path: "/i".into(), media: "image/png", data: Blob(vec![1, 2, 3]) }];
        let way = Way { images: true, ..WAY };
        assert!(arguments(&question, way).windows(2).any(|it| it == ["--input-format", "stream-json"]));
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
