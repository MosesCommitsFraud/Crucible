//! The agent's list of things to do. Claude Code either writes the whole list or changes one entry of it.

use crucible_proto::Tool;
use serde_json::Value;

#[derive(Default)]
pub struct Todos(Vec<Todo>);

struct Todo {
    id: String,
    text: String,
    state: String,
}

impl Todos {
    /// The whole list after a successful call, one `- [x] text` for each entry. `None` if part of it is
    /// unknown, because it was made before this process started.
    pub fn after(&mut self, tool: &Tool) -> Option<String> {
        let said = |key: &str| tool.input[key].as_str().map(str::to_owned);
        match tool.name.as_str() {
            "TodoWrite" => {
                let text = |it: &Value, key: &str| it[key].as_str().unwrap_or_default().to_owned();
                let todos = tool.input["todos"].as_array()?.iter();
                self.0 = todos
                    .map(|it| Todo {
                        id: String::new(),
                        text: text(it, "content"),
                        state: text(it, "status"),
                    })
                    .collect();
            }
            "TaskCreate" => {
                // "Task #3 created successfully: ..."
                let id = tool.output.strip_prefix("Task #")?.split_whitespace().next()?.to_owned();
                self.0.push(Todo { id, text: said("subject")?, state: "pending".into() });
            }
            "TaskUpdate" => {
                let id = said("taskId")?;
                let place = self.0.iter().position(|it| it.id == id)?;
                if said("status").as_deref() == Some("deleted") {
                    self.0.remove(place);
                } else {
                    let todo = &mut self.0[place];
                    todo.text = said("subject").unwrap_or(std::mem::take(&mut todo.text));
                    todo.state = said("status").unwrap_or(std::mem::take(&mut todo.state));
                }
            }
            _ => return None,
        }
        let lines = self.0.iter().map(|it| {
            let mark = match it.state.as_str() {
                "completed" => "x",
                "in_progress" => "~",
                _ => " ",
            };
            format!("- [{mark}] {}", it.text)
        });
        Some(lines.collect::<Vec<_>>().join("\n"))
    }
}
