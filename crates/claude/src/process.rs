//! How a `claude` process is started and what is said to it.

use std::path::Path;

use crucible_agent::process::{Dialect, Step};
use crucible_agent::{Prompt, SessionSpec};
use crucible_proto::{Answer, Mode};
use tokio::process::Command;
use uuid::Uuid;

use crate::protocol;
use crate::translate::{INITIALIZE, Translator};

/// What may look at things but change nothing.
const READ_ONLY_TOOLS: &str = "Read,Grep,Glob,WebFetch,WebSearch,AskUserQuestion,TodoWrite";

pub fn arguments(spec: &SessionSpec) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--input-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        // Says when Claude has taken a message.
        "--replay-user-messages",
        // Permission requests arrive as control requests.
        "--permission-prompt-tool",
        "stdio",
        "--thinking-display",
        "summarized",
    ]
    .map(str::to_owned)
    .to_vec();
    let mut add = |flag: &str, value: &str| arguments.extend([flag.to_owned(), value.to_owned()]);
    if let Some(native) = &spec.native {
        add("--resume", native);
    }
    if let Some(model) = &spec.model {
        add("--model", model);
    }
    if let Some(effort) = &spec.effort {
        add("--effort", effort);
    }
    match spec.mode {
        Mode::ReadOnly => {
            add("--tools", READ_ONLY_TOOLS);
            arguments.push("--strict-mcp-config".into());
        }
        Mode::Supervised => add("--permission-mode", "manual"),
        Mode::AcceptEdits => add("--permission-mode", "acceptEdits"),
        Mode::Automatic => add("--permission-mode", "auto"),
        Mode::Full => add("--permission-mode", "bypassPermissions"),
    }
    arguments
}

pub fn command(program: &Path, spec: &SessionSpec) -> Command {
    let mut command = Command::new(program);
    command
        .args(arguments(spec))
        .current_dir(&spec.workdir)
        // Set if the daemon was started from within Claude Code, which would change how it behaves.
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT");
    command
}

fn id() -> String {
    Uuid::now_v7().to_string()
}

impl Dialect for Translator {
    fn start(&mut self) -> Vec<String> {
        vec![protocol::control(INITIALIZE, "initialize")]
    }

    fn send(&mut self, prompt: Prompt) -> Vec<String> {
        vec![Translator::send(self, &id(), &prompt)]
    }

    fn steer(&mut self, prompt: Prompt) -> Vec<String> {
        vec![Translator::steer(self, &id(), &prompt)]
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Vec<String> {
        Translator::answer(self, native, answer).into_iter().collect()
    }

    fn interrupt(&mut self) -> Vec<String> {
        vec![Translator::interrupt(self, &id())]
    }

    fn stop_background(&mut self, task: &str) -> Vec<String> {
        vec![protocol::stop_task(&id(), task)]
    }

    fn read(&mut self, line: &str) -> Step {
        Translator::read(self, line)
    }

    fn busy(&self) -> bool {
        self.background
    }
}
