//! The page about the agents in the states it can be in. The first one has the accounts of the reference pictures.

use crucible_proto::{AccountSetup, AcpForm, AcpListed, Install, Offer, Upkeep, Variable, Way};

use super::*;
use crate::agents::adding::{Draft, Field, What};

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
    ("providers-quotas", |app| {
        two(app);
        app.hear(News::Quotas(None, Ok(super::usage::quotas())));
    }),
    ("providers-quota-adding", |app| {
        two(app);
        app.agents.quotas.adding = Some(Default::default());
    }),
    ("providers-quota-secret", |app| {
        two(app);
        app.secrets.stores = Some(two_stores());
        app.agents.quotas.adding = Some(crate::settings::providers::quotas::Adding::reading(
            "https://quota.harbor.local/v1/quota",
            crucible_proto::SecretReference {
                store: "work".into(),
                path: "op://Private/Gateway/credential".into(),
            },
        ));
    }),
    ("providers-states", |app| {
        two(app);
        states(app);
    }),
    ("generators-none", |app| {
        two(app);
        app.hear(News::Writing(Box::new(writes())));
    }),
    ("generators", generators),
    ("generator-new", |app| {
        generators(app);
        app.generators.form = Some(crate::generators::Form::new());
    }),
    ("generator-refused", |app| {
        generators(app);
        let mut form = crate::generators::Form::new();
        form.known = crucible_proto::KNOWN_GENERATORS.len();
        form.url = TextEdit::new("http://localhost:8080/v1");
        let said = "could not reach localhost:8080. Check the address and your connection";
        form.refuse(Failure::new(crucible_proto::FailureKind::Conflict, said));
        app.generators.form = Some(form);
    }),
    ("generator-edit", |app| {
        generators(app);
        app.edit_generator("openrouter");
    }),
    ("generator-use", |app| {
        generators(app);
        let Some(now) = &mut app.writing else { return };
        now.writing.writer = Some(crucible_proto::Chosen {
            account: "ollama".into(),
            model: "qwen3:8b".into(),
            effort: None,
            extras: Default::default(),
        });
        app.edit_generator("ollama");
        app.generators.form.as_mut().expect("it was just opened").kept = true;
    }),
    ("generator-models", |app| {
        generators(app);
        app.list_generator("openrouter");
    }),
    ("providers-variables", |app| {
        two(app);
        let variable = |name: &str, value: &str, secret| Variable {
            name: name.into(),
            value: value.into(),
            secret,
            from: None,
        };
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
    ("secrets-none", |app| {
        two(app);
        app.page = Some(Page::Secrets);
        app.secrets.stores = Some(Vec::new());
    }),
    ("secrets", |app| {
        stores(app);
        app.page = Some(Page::Secrets);
    }),
    ("secret-new", |app| {
        app.page = Some(Page::Secrets);
        app.secrets.stores = Some(Vec::new());
        app.secrets.form = Some(crate::secrets::Form::default());
    }),
    ("secret-refused", |app| {
        stores(app);
        app.page = Some(Page::Secrets);
        app.secrets.form = Some(crate::secrets::Form { name: TextEdit::new("Work"), ..Default::default() });
        app.keep_secret_store();
    }),
    ("secret-removing", |app| {
        stores(app);
        app.page = Some(Page::Secrets);
        app.secrets.removing = Some("work".into());
    }),
    ("providers-secrets", |app| stores(app)),
    ("generator-secret", |app| {
        generators(app);
        app.secrets.stores = Some(two_stores());
        app.edit_generator("openrouter");
        if let Some(form) = &mut app.generators.form {
            form.store = Some("work".into());
            form.place = TextEdit::new("op://Private/OpenRouter/credential");
        }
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
    ("providers-sessions", |app| {
        two(app);
        let mut boat = Account { id: "boat".into(), name: "Boat".into(), ..app.accounts[0].clone() };
        (boat.provider, boat.own) = (crucible_proto::ACP.into(), true);
        (boat.capabilities.lists, boat.capabilities.forgets) = (true, true);
        app.accounts.push(boat);
        app.list_account("boat");
        let harbor = app.state.projects.values().find(|it| it.name == "harbor").map(|it| it.id);
        let session = |id: &str, title: Option<&str>, here| crucible_proto::AgentSession {
            session: id.into(),
            title: title.map(str::to_owned),
            changed: None,
            here,
        };
        let known = vec![
            session("0b6f1c52-7f0a-4b0e-9c57-1d2f3a4b5c6d", Some("Paint the hull"), true),
            session("4e9a7d10-22c3-4f1b-8a6e-6f7081920a1b", Some("Why does the crane stop?"), false),
            session("9c31e8f4-5b6d-4a7c-b2e1-0c1d2e3f4a5b", None, false),
        ];
        if let Some(harbor) = harbor {
            app.agents.sessions =
                crate::settings::Sessions::shown("boat", harbor, known, Some("more".into()));
        }
    }),
    ("providers-claude", |app| {
        two(app);
        let claude = app.accounts.iter_mut().find(|it| it.id == "claude").expect("it is there");
        let setup =
            AccountSetup { window: "400000".into(), idle: Some(Default::default()), ..Default::default() };
        claude.setup = Some(Box::new(setup));
        app.list_account("claude");
        app.fields_known();
    }),
    ("providers-project", |app| {
        two(app);
        let project = app.state.projects.values().find(|it| it.name == "harbor").map(|it| it.id);
        app.show_scope(project);
        let claude = app.accounts[1].id.clone();
        if let Some(project) = project {
            app.switch_account_in(project, &claude, Some(false));
        }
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
    ("providers-reinstall", |app| {
        two(app);
        states(app);
        broken(app);
        app.agents.care.shown = Some(("codex".into(), true));
    }),
    ("provider-signed-out", |app| {
        super::conversation(app, TurnState::Finished);
        let of = app.thread().map(|it| it.account.clone());
        if let Some(it) = app.accounts.iter_mut().find(|it| Some(&it.id) == of.as_ref()) {
            (it.signed_out, it.problem) = (true, Some(SIGNED_OUT.into()));
        }
    }),
    ("provider-in-trouble", |app| {
        super::conversation(app, TurnState::Failed);
        let of = app.thread().map(|it| it.account.clone());
        if let Some(it) = app.accounts.iter_mut().find(|it| Some(&it.id) == of.as_ref()) {
            it.problem = Some("the program ended before it answered".into());
        }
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
        app.agents.draft = Some(Draft::new(What::Known("codex".into())));
    }),
    ("providers-adding-registry", |app| {
        two(app);
        states(app);
        let mut draft = draft("codex");
        (draft.more, draft.found) = (true, Some(Ok(listed())));
        app.agents.draft = Some(draft);
    }),
    ("providers-adding-local", |app| {
        two(app);
        states(app);
        let mut draft = Draft::new(What::Local);
        (draft.more, draft.words) = (true, ["acp", "--profile=work"].map(TextEdit::new).into());
        app.agents.draft = Some(draft);
    }),
    ("providers-adding-identity", |app| {
        two(app);
        states(app);
        app.agents.draft = Some(draft("codex"));
        app.identify();
    }),
    ("providers-adding-listed", |app| {
        two(app);
        states(app);
        let sail = listed().swap_remove(0);
        app.agents.draft = Some(Draft::new(What::Listed(sail)));
        app.identify();
        *app.draft_field(Field::Id) = TextEdit::new("codex");
        if let Some(draft) = app.new_account() {
            draft.tried = true;
        }
    }),
    ("providers-adding-config", |app| {
        two(app);
        states(app);
        app.agents.draft = Some(draft("codex"));
        app.identify();
        if let Some(draft) = app.new_account() {
            draft.step = 2;
        }
    }),
];

fn draft(provider: &str) -> Draft {
    Draft::new(What::Known(provider.into()))
}

fn listed() -> Vec<AcpListed> {
    let one = |id: &str, name: &str, description: &str, form| AcpListed {
        id: id.into(),
        name: name.into(),
        version: "1.4.2".into(),
        description: description.into(),
        website: Some("https://example.com".into()),
        repository: Some("https://example.com/source".into()),
        form,
        added: id == "rowboat",
    };
    vec![
        one("sail", "Sail", "Writes code in small steps and asks before each of them", AcpForm::Binary),
        one("rowboat", "Rowboat", "An agent for the terminal", AcpForm::Npx),
        one(
            "harbor",
            "Harbor",
            "Looks after a repository and its open issues, and keeps every change small enough to read",
            AcpForm::Uvx,
        ),
        one("lantern", "Lantern", "Finds its way in old code", AcpForm::Npx),
        one("compass", "Compass", "", AcpForm::Binary),
    ]
}

pub fn install(provider: &str, name: &str, version: Option<&str>, newest: Option<&str>) -> Install {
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
        ..Install::default()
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

/// Three services that only write, one of them off.
fn generators(app: &mut App) {
    use crucible_proto::{Generator, GeneratorKind, Model};
    two(app);
    let of = |id: &str, kind, name: &str, url: &str, models: &[(&str, &str)]| Generator {
        id: id.into(),
        kind,
        name: name.into(),
        url: url.into(),
        has_key: true,
        models: models.iter().map(|it| Model::new(it.0, it.1)).collect(),
        ..Generator::default()
    };
    let routed = [
        ("anthropic/claude-haiku-5.5", "Anthropic: Claude Haiku 5.5"),
        ("deepseek/deepseek-v4", "DeepSeek: DeepSeek V4"),
        ("google/gemini-4-flash", "Google: Gemini 4 Flash"),
        ("google/gemma-4-27b", "Google: Gemma 4 27B"),
        ("meta-llama/llama-5-scout", "Meta: Llama 5 Scout"),
        ("mistralai/mistral-small-5", "Mistral: Mistral Small 5"),
        ("moonshotai/kimi-k3", "MoonshotAI: Kimi K3"),
        ("openai/gpt-6-luna", "OpenAI: GPT-6 Luna"),
        ("qwen/qwen4-32b", "Qwen: Qwen4 32B"),
        ("z-ai/glm-6-air", "Z.AI: GLM 6 Air"),
    ];
    let local = [("gemma4:4b", "gemma4:4b"), ("qwen3:8b", "qwen3:8b")];
    let router = of("openrouter", GeneratorKind::OpenAi, "", "https://openrouter.ai/api/v1", &routed);
    let local = of("ollama", GeneratorKind::OpenAi, "Studio", "http://studio.local:11434/v1", &local);
    let claude = of("anthropic", GeneratorKind::Anthropic, "", "https://api.anthropic.com/v1", &[]);
    let generators = vec![router, local, Generator { off: true, ..claude }];
    app.hear(News::Writing(Box::new(crucible_proto::WritingNow { generators, ..writes() })));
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

/// Codex without the part for this system.
fn broken(app: &mut App) {
    let lacks = Install { broken: true, ..install("codex", "Codex", None, None) };
    app.hear(News::Installs(vec![Install { place: Some("/usr/local/bin/codex".into()), ..lacks }]));
    if let Some(it) = app.accounts.iter_mut().find(|it| it.id == "codex") {
        (it.version, it.problem) = (None, Some("Codex does not start".into()));
    }
}

pub fn two_stores() -> Vec<crucible_proto::SecretStore> {
    let store = |id: &str, name: &str, account: &str| crucible_proto::SecretStore {
        id: id.into(),
        name: name.into(),
        account: account.into(),
    };
    vec![store("work", "Work", "example.1password.com"), store("personal", "Personal", "my.1password.com")]
}

/// Codex with variables that are typed, read from a password manager, and about to be.
fn stores(app: &mut App) {
    two(app);
    app.secrets.stores = Some(two_stores());
    let from = crucible_proto::SecretReference {
        store: "work".into(),
        path: "op://Private/OpenAI/credential".into(),
    };
    let named = |name: &str| Variable { name: name.into(), secret: true, ..Variable::default() };
    let key = Variable { from: Some(from.clone()), ..named("OPENAI_API_KEY") };
    let strange = Variable {
        from: Some(crucible_proto::SecretReference { path: "Private/Proxy".into(), ..from }),
        ..named("PROXY_TOKEN")
    };
    let variables = vec![key, named("OTHER_TOKEN"), strange];
    app.accounts[0].setup = Some(Box::new(AccountSetup { variables, ..AccountSetup::default() }));
    app.fields_known();
}
