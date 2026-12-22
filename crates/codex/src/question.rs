//! One question to Codex apart from every session: without tools that act, hooks, plugins and MCP servers, and
//! without leaving a conversation behind.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use crucible_agent::Environment;
use crucible_agent::question::{Purpose, Question, object, run};
use serde_json::Value;
use tokio::process::Command;

const NAME: &str = "Codex";
/// None of these has any business here.
const PLAIN: [&str; 6] = [
    "--config",
    "features.connectors=false",
    "--config",
    "features.plugins=false",
    "--config",
    "features.apps=false",
];
/// Hooks have had two names.
const NO_HOOKS: [&str; 4] = ["--config", "features.codex_hooks=false", "--config", "features.hooks=false"];
/// How long it may take to say which servers it has.
const PATIENCE: Duration = Duration::from_secs(10);
/// The first version that can say what a thread is for. Others would count these as the user's own.
const SAYS_SOURCE: (u32, u32) = (0, 150);

/// Files for one question. They are gone once it is answered.
struct Files {
    shape: PathBuf,
    answer: PathBuf,
}

impl Files {
    fn new(folder: &Path) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let file = |kind: &str| folder.join(format!("{kind}-{}-{next}.json", std::process::id()));
        Self { shape: file("shape"), answer: file("answer") }
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.shape);
        let _ = std::fs::remove_file(&self.answer);
    }
}

pub async fn answer(
    program: &Path,
    environment: &Environment,
    version: &str,
    question: &Question,
) -> Result<Value> {
    let command = |arguments: Vec<String>| {
        let mut command = Command::new(program);
        command.args(arguments).current_dir(&question.folder).envs(environment.clone());
        command
    };
    let list = PLAIN.iter().copied().chain(["mcp", "list", "--json"]).map(str::to_owned).collect();
    // One that cannot say it has none to switch off, or is about to fail anyway.
    let listed = tokio::time::timeout(PATIENCE, run(command(list), NAME, "")).await;
    let servers = listed.ok().and_then(Result::ok).map(|it| servers(&it.output)).unwrap_or_default();
    // What it studies stays as it is.
    let around = question.folder.parent().filter(|_| question.purpose.studies());
    let files = Files::new(around.unwrap_or(&question.folder));
    std::fs::write(&files.shape, question.shape.to_string()).context("the shape cannot be written")?;
    let said =
        run(command(arguments(question, version, &servers, &files)), NAME, &question.prompt.text).await?;
    if !said.worked {
        let told = [&said.errors, &said.output].map(|it| it.trim()).into_iter().find(|it| !it.is_empty());
        bail!("{}", told.unwrap_or("Codex gave no answer"));
    }
    object(&std::fs::read_to_string(&files.answer).context("Codex gave no answer")?)
}

/// The MCP servers that are switched on.
fn servers(listed: &str) -> Vec<String> {
    let listed: Value = serde_json::from_str(listed).unwrap_or_default();
    let on = listed.as_array().into_iter().flatten().filter(|it| it["enabled"] != false);
    on.filter_map(|it| it["name"].as_str()).map(str::to_owned).collect()
}

fn says_source(version: &str) -> bool {
    let mut parts = version.split('.').map(|it| it.parse::<u32>().unwrap_or(0));
    (parts.next().unwrap_or(0), parts.next().unwrap_or(0)) >= SAYS_SOURCE
}

fn arguments(question: &Question, version: &str, servers: &[String], files: &Files) -> Vec<String> {
    let mut arguments = vec!["exec".to_owned()];
    let mut add = |more: &[&str]| arguments.extend(more.iter().map(|it| (*it).to_owned()));
    // It takes as many as follow, so another flag has to come after them.
    for image in &question.prompt.images {
        add(&["--image", &image.path]);
    }
    if !servers.is_empty() {
        let off = servers.iter().map(|it| format!("{}={{enabled=false}}", toml::Value::from(it.as_str())));
        add(&["--config", &format!("mcp_servers={{{}}}", off.collect::<Vec<_>>().join(","))]);
    }
    add(&PLAIN);
    // Tables are laid over each other in some versions and replaced in others. A name with a dot has no path.
    for server in servers.iter().filter(|it| !it.contains(['.', '='])) {
        add(&["--config", &format!("mcp_servers.{server}.enabled=false")]);
    }
    add(&["--ephemeral"]);
    if says_source(version) {
        add(&["--thread-source", source(question.purpose)]);
    }
    let effort = question.effort.as_deref().unwrap_or("low");
    add(&["--skip-git-repo-check", "-s", "read-only", "--model", &question.model]);
    add(&["--config", &format!("model_reasoning_effort=\"{effort}\"")]);
    add(&NO_HOOKS);
    add(&["--output-schema", &files.shape.to_string_lossy()]);
    add(&["--output-last-message", &files.answer.to_string_lossy(), "-"]);
    arguments
}

fn source(purpose: Purpose) -> &'static str {
    match purpose {
        Purpose::Title => "thread_title",
        Purpose::Branch => "branch_name",
        Purpose::Commit => "commit_message",
        Purpose::Pull => "pr_content",
        Purpose::Guide => "review_guide",
    }
}

#[cfg(test)]
mod tests {
    use crucible_agent::prompt::Image;
    use crucible_proto::Blob;
    use serde_json::json;

    use super::*;

    fn question() -> Question {
        Question {
            purpose: Purpose::Commit,
            prompt: "Name this".into(),
            shape: json!({ "type": "object" }),
            folder: "/none".into(),
            model: "mini".into(),
            effort: None,
        }
    }

    fn files() -> Files {
        Files { shape: "/none/shape".into(), answer: "/none/answer".into() }
    }

    #[test]
    fn it_can_change_nothing_and_keeps_nothing() {
        assert_eq!(
            arguments(&question(), "0.179.0", &[], &files()),
            [
                "exec",
                "--config",
                "features.connectors=false",
                "--config",
                "features.plugins=false",
                "--config",
                "features.apps=false",
                "--ephemeral",
                "--thread-source",
                "commit_message",
                "--skip-git-repo-check",
                "-s",
                "read-only",
                "--model",
                "mini",
                "--config",
                "model_reasoning_effort=\"low\"",
                "--config",
                "features.codex_hooks=false",
                "--config",
                "features.hooks=false",
                "--output-schema",
                "/none/shape",
                "--output-last-message",
                "/none/answer",
                "-",
            ]
        );
        let older = arguments(&question(), "0.149.3", &[], &files());
        assert!(!older.iter().any(|it| it == "--thread-source"));
    }

    #[test]
    fn servers_are_switched_off_and_images_come_first() {
        let mut question = Question { effort: Some("high".into()), ..question() };
        question.prompt.images =
            vec![Image { path: "/i.png".into(), media: "image/png", data: Blob(vec![]) }];
        let names =
            servers(r#"[{"name":"docs","enabled":true},{"name":"a.b"},{"name":"old","enabled":false}]"#);
        assert_eq!(names, ["docs", "a.b"]);
        let told = arguments(&question, "1.0.0", &names, &files());
        assert_eq!(told[1..4], ["--image", "/i.png", "--config"]);
        assert_eq!(told[4], r#"mcp_servers={"docs"={enabled=false},"a.b"={enabled=false}}"#);
        assert!(told.iter().any(|it| it == "mcp_servers.docs.enabled=false"));
        assert!(!told.iter().any(|it| it.starts_with("mcp_servers.a.b")));
        assert!(told.iter().any(|it| it == "model_reasoning_effort=\"high\""));
        assert!(servers("not JSON").is_empty());
    }
}
