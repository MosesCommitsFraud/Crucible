//! Keys that were pasted into a message, none of them real.

use crucible_proto::FoundKey;

use super::*;

pub const SCENES: &[Scene] = &[
    ("pasted-key", |app| waits(app, &["OPENROUTER_API_KEY"])),
    ("pasted-keys", |app| waits(app, &["OPENROUTER_API_KEY", "GITHUB_TOKEN", "GITHUB_TOKEN"])),
    ("pasted-key-details", |app| {
        waits(app, &["OPENROUTER_API_KEY"]);
        app.open_key(1);
    }),
    ("pasted-key-twice", |app| {
        waits(app, &["GITHUB_TOKEN", "GITHUB_TOKEN"]);
        app.open_key(2);
    }),
    ("kept-key", |app| {
        conversation(app, TurnState::Finished);
        app.rewrite(format!("Deploy it with {} please", kept()));
    }),
    ("kept-key-sent", |app| {
        conversation(app, TurnState::Finished);
        let last = app.chat.items().last().cloned().expect("something was said");
        let text = format!("Deploy it with {} please", kept());
        let kind = ItemKind::User { text, attachments: Vec::new() };
        app.hear(News::from(Update::Event {
            seq: 4,
            event: Event::Item(Item { id: ItemId::new(), kind, ..last }),
        }));
    }),
    ("add-key", |app| {
        conversation(app, TurnState::Finished);
        app.pasted.adding = Some(Default::default());
    }),
];

fn waits(app: &mut App, names: &[&str]) {
    conversation(app, TurnState::Finished);
    for name in names {
        let value = format!("made-up-{}", name.to_lowercase());
        app.pasted.put(app.open, FoundKey { name: (*name).into(), line: value.clone(), value });
    }
}

fn kept() -> String {
    let file = format!("/srv/crucible/secrets/files/{}", "0f".repeat(16));
    crucible_proto::KeptKey { name: "OPENROUTER_API_KEY".into(), file }.written()
}
