//! The page about the agents in the states it can be in. The first one has the accounts of the reference pictures.

use crucible_proto::{AccountSetup, Install, Offer, Upkeep, Variable, Way};

use super::*;

/// One that the agent does not name.
fn own_model(app: &mut App) {
    let model =
        Model { efforts: vec!["low".into(), "max".into()], ..Model::new("gpt-7-preview", "GPT-7 Preview") };
    let account = &mut app.accounts[0];
    account.models.push(Model { custom: true, ..model.clone() });
    account.setup = Some(Box::new(AccountSetup { models: vec![model], ..AccountSetup::default() }));
}

const SIGNED_OUT: &str = "OpenCode is not signed in";

pub const SCENES: &[Scene] = &[
    ("harbor-providers", |app| two(app)),
    ("providers-states", |app| {
        two(app);
        states(app);
    }),
    ("providers-variables", |app| {
        two(app);
        let variable =
            |name: &str, value: &str, secret| Variable { name: name.into(), value: value.into(), secret };
        app.accounts[0].setup = Some(Box::new(AccountSetup {
            program: "~/bin/codex-nightly".into(),
            arguments: "--enable web_search".into(),
            variables: vec![
                variable("OPENAI_BASE_URL", "https://gateway.example.com/v1", false),
                variable("GATEWAY_TOKEN", "", true),
            ],
            ..AccountSetup::default()
        }));
        app.fields_known();
    }),
    ("providers-account", |app| {
        two(app);
        let work = Account {
            id: "codex-1".into(),
            name: "Work".into(),
            own: true,
            email: Some("developer@example.com".into()),
            signs_out: true,
            setup: Some(Box::new(AccountSetup { color: "#2563eb".into(), ..AccountSetup::default() })),
            ..app.accounts[0].clone()
        };
        app.accounts.push(work);
        app.list_account("codex-1");
    }),
    ("providers-color", |app| {
        two(app);
        app.accounts[0].setup =
            Some(Box::new(AccountSetup { color: "#16a34a".into(), ..AccountSetup::default() }));
        let codex = app.accounts[0].id.clone();
        app.toggle_coloring(&codex);
    }),
    ("providers-models", |app| {
        two(app);
        own_model(app);
    }),
    ("providers-model", |app| {
        two(app);
        own_model(app);
        let own = app.accounts[0].models.iter().find(|it| it.custom);
        app.agents.custom.editing = own.map(crate::agents::models::Draft::new);
    }),
    ("providers-update", |app| {
        two(app);
        states(app);
        let codex = app.accounts[0].id.clone();
        app.agents.care.shown = Some((codex, true));
    }),
    ("providers-updating", |app| {
        two(app);
        states(app);
        app.agents.care.installs[0].running = Some("npm http fetch GET 200 @openai/codex".into());
    }),
    ("providers-install", |app| {
        two(app);
        states(app);
        app.agents.listed = Some("opencode".into());
    }),
    ("providers-asking", |app| {
        two(app);
        states(app);
        app.agents.care.asking = Some("codex".into());
    }),
    ("providers-adding", |app| {
        two(app);
        states(app);
        app.agents.choosing = Some("codex".into());
    }),
];

fn install(provider: &str, name: &str, version: Option<&str>, newest: Option<&str>) -> Install {
    let package = if provider == "codex" { "@openai/codex" } else { "opencode-ai" };
    Install {
        provider: provider.into(),
        name: name.into(),
        version: version.map(Into::into),
        newest: newest.map(Into::into),
        outdated: version.is_some() && version != newest,
        place: version.map(|_| format!("/usr/local/bin/{provider}")),
        way: Way::Npm,
        runs: true,
        line: Some(format!("npm install -g {package}@latest")),
        running: None,
        problem: None,
    }
}

/// Two agents that are signed in, as in the pictures.
fn two(app: &mut App) {
    harbor::seed(app);
    app.page = Some(Page::Agents);
    app.accounts.retain(|it| ["codex", "claude"].contains(&it.id.as_str()));
    app.accounts.sort_by_key(|it| it.id != "codex");
    for it in &mut app.accounts {
        let codex = it.id == "codex";
        it.version = Some(if codex { "0.178.0" } else { "2.1.330" }.into());
        it.plan = Some(if codex { "ChatGPT Pro 200 Subscription" } else { "Claude Max Subscription" }.into());
        it.email = codex.then(|| "dev@harbor.local".into());
        it.setup = Some(Default::default());
        if let Some(model) = it.models.first_mut() {
            model.offers = vec![Offer { extra: Extra::Speed, choices: Vec::new() }];
        }
    }
    let records =
        app.accounts.iter().map(|it| Records { account: it.id.clone(), folders: Vec::new(), allowed: None });
    app.spending.here.elsewhere = Some(Elsewhere { records: records.collect(), ..Elsewhere::default() });
    app.hear(News::Upkeep(Upkeep::default(), Some(NOW - 3 * MINUTE)));
    app.hear(News::ModelClasses(Vec::new()));
}

/// One of each: outdated, signed out, off, in trouble, and one that is not there.
fn states(app: &mut App) {
    let other = |id: &str, name: &str, app: &App| Account {
        id: id.into(),
        name: name.into(),
        provider: id.into(),
        plan: None,
        ..app.accounts[1].clone()
    };
    let work = Account {
        name: "Work".into(),
        provider: "codex".into(),
        own: true,
        signed_out: true,
        problem: Some("Codex is not signed in".into()),
        ..other("codex-1", "Work", app)
    };
    let off = Some(Box::new(AccountSetup { off: true, ..AccountSetup::default() }));
    let grok = Account { setup: off, version: Some("0.3.1".into()), ..other("grok", "Grok Build", app) };
    let kiro = Account {
        version: Some("1.24.0".into()),
        problem: Some("the program ended before it answered".into()),
        ..other("kiro", "Kiro", app)
    };
    let missing = Account {
        missing: true,
        version: None,
        signs_in: false,
        problem: Some(SIGNED_OUT.into()),
        models: Vec::new(),
        ..other("opencode", "OpenCode", app)
    };
    app.accounts.extend([work, grok, kiro, missing]);
    let installs = vec![
        install("codex", "Codex", Some("0.178.0"), Some("0.179.2")),
        install("opencode", "OpenCode", None, None),
    ];
    app.hear(News::Installs(installs));
}
