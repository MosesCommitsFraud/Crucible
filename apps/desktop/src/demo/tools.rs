//! The page about the MCP servers, with nothing on it and with some of everything.

use crucible_proto::{McpFound, McpSetup, McpSign, McpSource, McpTrouble, ToolLeave};

use super::*;
use crate::mcp::Which;
use crate::mcp::signing::{Signing, Step};

pub const SCENES: &[Scene] = &[
    ("harbor-tools", |app| {
        harbor::seed(app);
        app.page = Some(Page::Mcp);
        app.hear(News::Mcp(Ok(Vec::new())));
        app.hear(News::McpFound(Ok(Vec::new())));
    }),
    ("mcp", |app| some(app)),
    ("mcp-troubles", |app| {
        some(app);
        let thread = app.open.unwrap_or_else(ThreadId::new);
        let trouble = |name: &str, account: &str, signs_in: bool| McpTrouble {
            name: name.into(),
            account: account.into(),
            project: None,
            thread,
            signs_in,
            problem: (!signs_in).then(|| "MCP startup failed: program not found".into()),
            can_go: true,
        };
        let troubles = vec![
            trouble("docs", "codex", false),
            trouble("linear", "claude", true),
            trouble("notes", "codex", false),
        ];
        app.hear(News::McpTroubles(Ok((vec!["Search".into(), "canvas".into()], troubles))));
    }),
    ("mcp-edit", |app| {
        some(app);
        app.edit_mcp(&tracker());
    }),
    ("mcp-new", |app| {
        some(app);
        app.add_mcp();
    }),
    ("mcp-import", |app| {
        some(app);
        let Some(Ok(found)) = &app.set_up.found else { return };
        let search = found[1].clone();
        app.import_mcp(&search);
        app.keep_mcp();
    }),
    ("mcp-remove", |app| {
        some(app);
        app.set_up.removing = Some(tracker());
    }),
    ("tools-allowed", |app| {
        some(app);
        app.folds.leaves = true;
        let project = app.project().expect("the overview has one");
        let leave = |tool: &str| ToolLeave { project, account: "codex".into(), tool: tool.into() };
        app.machine.leaves = vec![leave("start_thread"), leave("send_message")];
    }),
    ("mcp-signs", |app| signs(app)),
    ("mcp-sign-in-wanted", |app| {
        super::conversation(app, TurnState::Finished);
        let last = app.chat.items().last().cloned().expect("something was said");
        let kind = ItemKind::Notice { text: crucible_proto::sign_in_wanted("notes") };
        let notice = Item { id: crucible_proto::ItemId::new(), kind, ..last };
        app.hear(News::from(Update::Event { seq: 4, event: Event::Item(notice) }));
    }),
    ("mcp-sign-in", |app| {
        signs(app);
        let which: Which = ("notes".into(), None);
        app.set_up.signs.open =
            Some(Signing::at(which, "https://login.example.com/authorize?client_id=crucible"));
    }),
    ("mcp-sign-in-failed", |app| {
        signs(app);
        let mut open = Signing::at(("notes".into(), None), "https://login.example.com/authorize");
        open.step = Step::Failed(crucible_proto::Reason::McpOtherAddress.into());
        app.set_up.signs.address = TextEdit::new("https://notes.example.com");
        app.set_up.signs.open = Some(open);
    }),
    ("mcp-client", |app| {
        some(app);
        app.add_mcp();
        if let Some(form) = &mut app.set_up.form {
            (form.http, form.client.own) = (true, true);
            form.name = TextEdit::new("drive");
            form.url = TextEdit::new("https://drive.example.com/mcp");
        }
    }),
    ("mcp-unread", |app| {
        some(app);
        app.hear(News::McpFound(Err(crucible_proto::Reason::Stopping.into())));
    }),
];

/// Servers with every kind of sign-in.
fn signs(app: &mut App) {
    some(app);
    let web = |name: &str| McpSetup {
        name: name.into(),
        url: Some(format!("https://{name}.example.com/mcp")),
        ..McpSetup::default()
    };
    app.hear(News::Mcp(Ok(vec![web("design"), web("notes"), web("search"), web("wiki")])));
    let all = [McpSign::In, McpSign::Out, McpSign::Unreachable, McpSign::Fine];
    let names = ["design", "notes", "search", "wiki"].map(|it| (it.to_owned(), None));
    app.set_up.signs.known = names.into_iter().zip(all).collect();
}

fn tracker() -> Which {
    ("tracker".into(), None)
}

fn some(app: &mut App) {
    overview(app);
    app.page = Some(Page::Mcp);
    app.machine.groups_off = Some(vec!["models".into()]);
    let project = app.project();
    let server = |name: &str, command: &str, args: &[&str]| McpSetup {
        name: name.into(),
        command: command.into(),
        args: args.iter().map(|it| (*it).into()).collect(),
        ..McpSetup::default()
    };
    let web =
        |name: &str, url: &str| McpSetup { name: name.into(), url: Some(url.into()), ..McpSetup::default() };
    let docs = server("docs", "npx", &["-y", "docs-mcp"]);
    let tracker = McpSetup {
        headers: vec![("Authorization".into(), String::new()), ("X-Team".into(), "blue".into())],
        secrets: vec!["Authorization".into()],
        ..web("tracker", "https://mcp.example.com/tracker")
    };
    let db = McpSetup { project, off: true, ..server("db", "db-mcp", &["--read-only"]) };
    app.hear(News::Mcp(Ok(vec![docs.clone(), tracker, db])));

    let from = |agent: &str, project: Option<&str>| McpSource {
        agent: agent.into(),
        file: String::new(),
        project: project.map(Into::into),
        off: false,
    };
    let found = |setup: McpSetup, from: Vec<McpSource>| McpFound {
        setup,
        unsupported: false,
        dropped: Vec::new(),
        from,
    };
    let search = McpSetup {
        env: vec![("API_KEY".into(), String::new()), ("REGION".into(), "${REGION}".into())],
        secrets: vec!["API_KEY".into()],
        ..server("Search", "uvx", &["search-mcp", "--index", "~/notes"])
    };
    app.hear(News::McpFound(Ok(vec![
        found(docs, vec![from("claude", None), from("codex", None)]),
        McpFound {
            dropped: vec!["startup_timeout_sec".into()],
            ..found(search, vec![from("codex", None), from("claude", Some("~/code/crucible"))])
        },
        McpFound {
            unsupported: true,
            ..found(web("events", "https://events.example.com/sse"), vec![from("kiro", None)])
        },
    ])));
}
