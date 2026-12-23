//! The page about the MCP servers: setting one up, taking one over from an agent, and what a dialog refuses.

use crucible_proto::{McpSetup, McpSign, McpState, Reason, Reply};
use rune::TextEdit;

use super::{Window, scene, texts, with_daemon};
use crate::app::App;
use crate::mcp::signing::Step;
use crate::settings::Page;

const TALL: (f32, f32) = (1100.0, 1400.0);

fn servers(window: &Window) -> &[McpSetup] {
    window.rt.state.set_up.list.as_deref().unwrap()
}

fn fill(window: &mut Window, change: impl FnOnce(&mut crate::mcp::Form)) {
    window.rt.update(|app: &mut App, _| change(app.set_up.form.as_mut().unwrap()));
    window.settle();
}

#[test]
fn an_mcp_server_is_set_up_switched_off_and_removed() {
    let texts = texts();
    let mut window = Window::sized(TALL, |app| *app = scene("mcp"));
    window.settle();
    assert!(window.shows("npx -y docs-mcp") && window.shows(texts.mcp_off));
    window.click("/servers/head/top/add");
    window.settle();
    window.click("/buttons/act");
    window.settle();
    assert!(window.shows(texts.mcp_name_wrong), "an empty dialog says what is missing");
    fill(&mut window, |form| form.name = TextEdit::new("docs"));
    assert!(window.shows(texts.mcp_name_taken));
    fill(&mut window, |form| {
        form.name = TextEdit::new("search");
        form.command = TextEdit::new("search-mcp");
        form.args = TextEdit::new("--index\nC:/my index\n");
    });
    window.click("/values/head/more");
    window.settle();
    window.click("/buttons/act");
    window.settle();
    assert!(window.shows(texts.mcp_row_name));
    fill(&mut window, |form| {
        (form.rows[0].name, form.rows[0].value) = (TextEdit::new("KEY"), TextEdit::new("v"));
    });
    window.click("/buttons/act");
    window.settle();
    assert!(window.rt.state.set_up.form.is_none());
    let added = servers(&window).last().unwrap().clone();
    assert_eq!((added.name.as_str(), added.command.as_str()), ("search", "search-mcp"));
    assert_eq!(added.args, ["--index", "C:/my index"]);
    assert_eq!((added.secrets, added.project), (vec!["KEY".to_owned()], None));

    window.click("/servers/rows/search/control/switch");
    window.settle();
    assert!(servers(&window).last().unwrap().off);
    window.rt.update(|app, _| app.set_up.removing = Some(("docs".into(), None)));
    window.settle();
    window.click("/buttons/act");
    window.settle();
    let names: Vec<_> = servers(&window).iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["tracker", "db", "search"]);
}

#[test]
fn a_server_of_an_agent_is_taken_over_with_its_secret_typed_anew() {
    let texts = texts();
    let mut window = Window::sized(TALL, |app| *app = scene("mcp"));
    window.settle();
    // What is there already comes last, and what no other agent could use has no button.
    let takes = window.rt.elements().iter().filter(|it| !it.exiting && it.path.ends_with("/take")).count();
    assert_eq!(takes, 1);
    window.click("/take");
    window.settle();
    assert!(window.shows(&texts.mcp_dropped.replacen("{}", "startup_timeout_sec", 1)));
    window.click("/buttons/act");
    window.settle();
    assert!(window.shows(texts.mcp_row_value));
    fill(&mut window, |form| form.rows[0].value = TextEdit::new("k"));
    window.click("/buttons/act");
    window.settle();
    let added = servers(&window).last().unwrap();
    assert_eq!((added.name.as_str(), added.args.len()), ("search", 3));
    let takes = window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with("/take"));
    assert!(!takes, "it is known again");
}

#[test]
fn the_daemon_keeps_the_secret_of_a_server() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        // Without the page, which would read what the agents of this computer have.
        window.rt.update(|app, _| app.look_at_mcp());
        window.until(|app| app.set_up.list.is_some());
        window.rt.update(|app, _| app.add_mcp());
        window.settle();
        fill(&mut window, |form| {
            form.http = true;
            form.name = TextEdit::new("web");
            form.url = TextEdit::new("https://mcp.example.com");
            form.rows = vec![crate::agents::care::Row {
                name: TextEdit::new("Authorization"),
                value: TextEdit::new("Bearer s3cret"),
                secret: true,
                ..Default::default()
            }];
        });
        window.rt.update(|app, _| app.keep_mcp());
        window.until(|app| app.set_up.form.is_none());
        let web = servers(&window)[0].clone();
        assert_eq!(web.headers, [("Authorization".to_owned(), String::new())]);
        window.until_shown(&texts().server_added.replacen("{}", "web", 1));
        // Changed without typing it again, it stays.
        window.rt.update(|app, _| app.edit_mcp(&("web".into(), None)));
        fill(&mut window, |form| form.url = TextEdit::new("https://mcp.example.com/v2"));
        window.rt.update(|app, _| app.keep_mcp());
        window.until(|app| app.set_up.form.is_none());
        assert_eq!(servers(&window)[0].url.as_deref(), Some("https://mcp.example.com/v2"));
        let kept = std::fs::read_to_string(profile.data().join("mcp-servers.json")).unwrap();
        assert!(kept.contains("Bearer s3cret"));
        window.until_shown(&texts().server_saved.replacen("{}", "web", 1));
        window.rt.update(|app, _| {
            app.set_up.removing = Some(("web".into(), None));
            app.remove_mcp();
        });
        window.until_shown(&texts().server_removed.replacen("{}", "web", 1));
        assert!(window.rt.state.page != Some(Page::Mcp));
    });
}

#[test]
fn a_server_that_does_not_start_is_kept_from_the_agents_and_let_in_again() {
    let texts = texts();
    let mut window = Window::sized(TALL, |app| *app = scene("mcp-troubles"));
    window.settle();
    assert!(window.shows(texts.mcp_troubles));
    assert!(window.shows(&texts.server_did_not_start.replacen("{}", "Codex", 1)));
    assert!(window.shows(&texts.server_wants_you.replacen("{}", "Claude Code", 1)));
    // One of the agent's own is only left out, its settings stay.
    window.click("/trouble-2/act/remove");
    window.settle();
    assert!(window.shows(texts.server_bar_why));
    window.click("/buttons/cancel");
    window.settle();
    assert!(!window.shows(texts.server_bar_why));
    // One set up in Crucible goes there.
    window.click("/trouble-0/act/remove");
    window.settle();
    assert!(window.shows(texts.mcp_remove_why));
    window.click("/buttons/act");
    window.settle();
    assert!(servers(&window).iter().all(|it| it.name != "docs"));
    assert!(window.shows(texts.server_barred_from.split("{}").next().unwrap().trim_end()));
    assert!(window.shows(texts.server_barred));
}

#[test]
fn the_daemon_keeps_a_server_from_all_agents() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| {
            app.look_at_mcp();
            app.bar_server("notes", true);
        });
        window.until(|app| app.is_barred("notes"));
        window.until_shown(&texts().server_removed.replacen("{}", "notes", 1));
        window.rt.update(|app, _| app.bar_server("notes", false));
        window.until(|app| !app.is_barred("notes"));
    });
}

#[test]
fn a_tool_allowed_for_good_is_asked_about_again() {
    let mut window = Window::sized(TALL, |app| *app = scene("tools-allowed"));
    window.settle();
    let left =
        |window: &Window| window.rt.state.machine.leaves.iter().map(|it| it.tool.clone()).collect::<Vec<_>>();
    assert_eq!(left(&window), ["start_thread", "send_message"]);
    window.click("/leave-0/revoke");
    window.settle();
    assert_eq!(left(&window), ["send_message"]);
    window.click("/all/reset");
    window.settle();
    assert!(left(&window).is_empty() && !window.shows("send_message"));
}

#[test]
fn a_project_shows_only_the_tools_allowed_in_it() {
    let mut window = Window::sized(TALL, |app| *app = scene("tools-allowed"));
    window.rt.update(|app, _| app.machine.leaves[1].project = crucible_proto::ProjectId::new());
    window.rt.update(|app, _| app.scope = app.project());
    window.settle();
    assert!(window.shows("start_thread") && !window.shows("send_message"));
}

#[test]
fn a_server_says_how_the_user_stands_with_it() {
    let texts = texts();
    let mut window = Window::sized(TALL, |app| *app = scene("mcp-signs"));
    window.settle();
    let has = |window: &Window, end: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
    };
    assert!(has(&window, "/design/control/sign-out") && has(&window, "/notes/control/sign-in"));
    assert!(has(&window, "/search/control/check") && window.shows(texts.mcp_unreachable));
    assert!(!has(&window, "/wiki/control/sign-in") && !has(&window, "/wiki/control/sign-out"));
}

#[test]
fn a_client_of_ones_own_needs_an_id_and_real_addresses() {
    let texts = texts();
    let mut window = Window::sized(TALL, |app| *app = scene("mcp-client"));
    window.settle();
    window.click("/buttons/act");
    window.settle();
    assert!(window.shows(texts.mcp_client_missing));
    fill(&mut window, |form| {
        form.client.id = TextEdit::new("crucible-1");
        form.client.secret = TextEdit::new("hush");
        form.client.issuer = TextEdit::new("login.example.com");
    });
    assert!(window.shows(texts.mcp_url_wrong));
    fill(&mut window, |form| form.client.issuer = TextEdit::new("https://login.example.com"));
    window.click("/buttons/act");
    window.settle();
    let kept = servers(&window).last().unwrap().client.clone().unwrap();
    assert_eq!((kept.id.as_str(), kept.issuer.as_str()), ("crucible-1", "https://login.example.com"));
    assert!(kept.kept && kept.secret.is_empty(), "the window does not keep what is secret");
}

#[test]
fn an_answer_for_a_dialog_that_is_gone_changes_nothing() {
    let mut app = scene("mcp-sign-in");
    let which = app.set_up.signs.open.as_ref().unwrap().which.clone();
    app.mcp_signs_said(99, Ok(Reply::McpPage { url: "https://other.example.com".into() }));
    let open = app.set_up.signs.open.as_ref().unwrap();
    assert_ne!(open.page.as_deref(), Some("https://other.example.com"));
    let number = 0;
    app.mcp_signs_said(number, Err(Reason::McpAgain.into()));
    let open = app.set_up.signs.open.as_ref().unwrap();
    assert!(matches!(open.step, Step::Failed(_)) && open.page.is_some(), "the address can be typed anew");
    let states = vec![McpState { name: which.0.clone(), project: which.1, sign: McpSign::In }];
    app.mcp_signs_said(number, Ok(Reply::McpStates { states }));
    assert!(app.set_up.signs.open.is_none());
    assert_eq!(app.set_up.signs.known.get(&which), Some(&McpSign::In));
}

#[test]
fn a_server_that_wants_a_sign_in_gets_it_from_the_conversation() {
    let mut window = Window::new(|app| *app = scene("mcp-sign-in-wanted"));
    window.settle();
    assert!(window.shows(&texts().server_wants_sign_in.replacen("{}", "notes", 1)));
    window.click("/sign-in");
    // One that is not set up in Crucible belongs to the agent, whose program signs in.
    assert!(window.rt.state.set_up.signs.wanted.is_some() && window.rt.state.agents.signing.is_none());
    window.rt.update(|app, _| app.mcp_known(Ok(Vec::new())));
    window.settle();
    assert!(window.rt.state.set_up.signs.wanted.is_none());
    let signing = window.rt.state.agents.signing.as_ref().and_then(|it| it.server.clone());
    assert_eq!(signing.as_deref(), Some("notes"));
    window.rt.update(|app, _| app.agents.signing = None);
    window.settle();
    window.click("/sign-in");
    let notes = McpSetup {
        name: "notes".into(),
        url: Some("https://notes.example.com/mcp".into()),
        ..McpSetup::default()
    };
    window.rt.update(|app, _| app.mcp_known(Ok(vec![notes])));
    assert!(window.rt.state.agents.signing.is_none(), "Crucible does that itself");
}
