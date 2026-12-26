//! An open step of which only the end is there so far.

use crucible_proto::*;

use super::Scene;
use crate::app::App;
use crate::link::News;

pub const SCENES: &[Scene] = &[
    ("output-coming", |app| _ = short(app)),
    ("output-failed", |app| {
        let (thread, item) = short(app);
        app.hear(News::Output(thread, item, Err(Failure::new(FailureKind::Internal, "disk I/O error"))));
    }),
];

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
    app.chat.show(thread, Conversation { seq: 1, turns, items, left_out });
    app.chat.open_all();
    (thread, item)
}
