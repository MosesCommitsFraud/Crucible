//! What is only there with its end so far, an open step or the conversation itself, and a script with what it did.

use crucible_proto::*;

use super::Scene;
use crate::app::App;
use crate::link::News;

pub const SCENES: &[Scene] = &[
    ("earlier-coming", |app| _ = end(app)),
    ("earlier-failed", |app| {
        let thread = end(app);
        app.chat.wants_earlier();
        let failure = Failure::new(FailureKind::Internal, "disk I/O error");
        app.hear(News::Earlier(thread, 9, Err(failure)));
    }),
    ("output-coming", |app| _ = short(app)),
    ("output-failed", |app| {
        let (thread, item) = short(app);
        app.hear(News::Output(thread, item, Err(Failure::new(FailureKind::Internal, "disk I/O error"))));
    }),
    ("script", |app| script(app, ToolState::Done)),
    ("script-failed", |app| script(app, ToolState::Failed)),
    ("script-running", |app| script(app, ToolState::Running)),
];

/// A script with its calls right after it, in a turn that goes on.
fn script(app: &mut App, state: ToolState) {
    super::conversation(app, TurnState::Running);
    let thread = app.open.expect("it is shown");
    let (turns, mut items) = (app.chat.turns().to_vec(), app.chat.items().to_vec());
    let code = "// Find every caller of the old name and rename it\nconst found = [];\nfor await (const file of new Bun.Glob(\"src/**/*.rs\").scan(\".\")) {\n  const { content } = await tools.read({ path: file });\n  if (content.includes(\"flush_all\")) found.push(file);\n}\nfor (const path of found) {\n  await tools.edit({ path, oldString: \"flush_all\", newString: \"flush\", replaceAll: true });\n}\nconst tested = await tools.shell({ command: \"cargo test log\" });\nreturn { found, exitCode: tested.exitCode };";
    let result = match state {
        ToolState::Done => "{\"found\":[\"src/log/writer.rs\"],\"exitCode\":0}",
        ToolState::Failed => "Error: cargo is not there\n    at <program>:10:28",
        _ => "",
    };
    items.retain(|it| !matches!(&it.kind, ItemKind::Tool(it) if it.class != ToolClass::Edit));
    let is_edit = |it: &Item| matches!(it.kind, ItemKind::Tool(_));
    let at = items.iter().position(is_edit).expect("something was changed");
    let turn = items[0].turn;
    let tool = |name: &str, class, title: &str, output: &str, state| Item {
        id: ItemId::new(),
        thread,
        turn,
        started: None,
        ended: None,
        kind: ItemKind::Tool(Tool {
            call: title.into(),
            name: name.into(),
            class,
            title: title.into(),
            input: if name == "execute" { serde_json::json!({ "code": code }) } else { Default::default() },
            output: output.into(),
            diff: None,
            state,
            parent: None,
            images: Vec::new(),
        }),
    };
    let title = "Find every caller of the old name and rename it";
    let calls = [
        tool("execute", ToolClass::Other, title, result, state),
        tool("glob", ToolClass::Search, "src/**/*.rs", "", ToolState::Done),
        tool("read", ToolClass::Read, "src/log/writer.rs", "", ToolState::Done),
        tool("shell", ToolClass::Command, "cargo test log", "test log::keeps_last_lines ... ok", state),
    ];
    items.splice(at..at, calls);
    app.chat.show(thread, Conversation { seq: 1, turns, items, ..Conversation::default() });
    app.chat.open_all();
}

fn end(app: &mut App) -> ThreadId {
    super::conversation(app, TurnState::Finished);
    let thread = app.open.expect("it is shown");
    let (turns, items) = (app.chat.turns().to_vec(), app.chat.items().to_vec());
    let end = Conversation { seq: 1, turns, items, earlier: Some(9), ..Conversation::default() };
    app.chat.show(thread, end);
    thread
}

fn short(app: &mut App) -> (ThreadId, ItemId) {
    super::conversation(app, TurnState::Finished);
    let thread = app.open.expect("it is shown");
    let (turns, mut items) = (app.chat.turns().to_vec(), app.chat.items().to_vec());
    let (item, tool) = items
        .iter_mut()
        .find_map(|it| match &mut it.kind {
            ItemKind::Tool(tool) if tool.class == ToolClass::Command => Some((it.id, tool)),
            _ => None,
        })
        .expect("something ran");
    let line = |at: u32| {
        format!("test log::writer::rotation::keeps_the_last_lines_when_the_disk_is_full::case_{at} ... ok\n")
    };
    tool.output = (592..600).map(line).collect::<String>() + "\ntest result: ok. 600 passed; 0 failed";
    let left_out = [(item, 21_000)].into();
    app.chat.show(thread, Conversation { seq: 1, turns, items, left_out, ..Conversation::default() });
    app.chat.open_all();
    (thread, item)
}
