//! Keys that were pasted into a message or that an agent asks for, none of them real.

use crucible_proto::{FoundKey, SecretEnd, SecretField, SecretWish, secret_ended};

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
    ("secret-wish", |app| wants(app, hook())),
    ("secret-wish-named", |app| {
        app.secrets.stores = Some(super::providers::two_stores());
        let wish = SecretWish {
            label: "OPENROUTER_API_KEY".into(),
            reason: "The tests call the model once. Create a key at https://openrouter.ai/settings/keys."
                .into(),
            ..SecretWish::default()
        };
        wants(app, wish);
    }),
    ("secret-wish-fields", |app| {
        let field = |name: &str, label: &str| SecretField {
            name: name.into(),
            label: label.into(),
            ..SecretField::default()
        };
        let mail = SecretField {
            plain: true,
            placeholder: Some("name@example.com".into()),
            ..field("email", "Email")
        };
        let code = SecretField { optional: true, ..field("code", "Recovery code") };
        let wish = SecretWish {
            label: "Staging account".into(),
            reason: "To sign in to the staging shop for the checkout test.".into(),
            fields: vec![mail, field("password", "Password"), code],
            ..SecretWish::default()
        };
        wants(app, wish);
    }),
    ("secret-wish-ended", |app| {
        conversation(app, TurnState::Finished);
        let last = app.chat.items().last().cloned().expect("something was said");
        let ended = [
            ("GitHub webhook secret", SecretEnd::Saved),
            ("Staging account", SecretEnd::Declined),
            ("OPENROUTER_API_KEY", SecretEnd::Ended),
        ];
        for (at, (label, how)) in ended.into_iter().enumerate() {
            let kind = ItemKind::Notice { text: secret_ended(label, how) };
            let item = Item { id: ItemId::new(), kind, ..last.clone() };
            app.hear(News::from(Update::Event { seq: 4 + at as u64, event: Event::Item(item) }));
        }
    }),
];

/// What an agent asks for in the tests too.
pub fn hook() -> SecretWish {
    SecretWish {
        label: "GitHub webhook secret".into(),
        reason: "The receiver checks every delivery with it. You find it in the settings of the repository:"
            .into(),
        url: Some("https://github.com/acme/harbor/settings/hooks".into()),
        ..SecretWish::default()
    }
}

fn wants(app: &mut App, wish: SecretWish) {
    conversation(app, TurnState::Waiting);
    request(app, RequestKind::Secret(wish));
}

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
