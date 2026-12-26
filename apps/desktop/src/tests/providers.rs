//! The page about the agents: which are listed, how one is set up, and what is asked before a program is changed.

use crucible_client::Profile;
use crucible_proto::{AccountSetup, Variable};
use rune::{Key, TextEdit};

use super::{Window, scene, texts, with_daemon};
use crate::agents::adding::{Field, What};
use crate::agents::care::Part;
use crate::link::Link;
use crate::settings::Page;

/// Where the details of an account stand beside the list.
const WIDE: (f32, f32) = (1700.0, 900.0);

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

#[test]
fn an_update_is_only_run_once_the_user_saw_its_command() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("providers-states"));
    window.settle();
    window.click("/all/codex/left/about/named/update-codex-true-trigger/update");
    window.settle();
    let running = |window: &Window| window.rt.state.installing();
    assert!(window.shows(&texts.update_brings.replacen("{}", "v0.179.2", 1)));
    window.rt.update(|app, _| app.agents.care.asking = Some("codex".into()));
    window.settle();
    assert!(window.shows("npm install -g @openai/codex@latest") && !running(&window));
    window.click("/buttons/cancel");
    window.settle();
    assert!(!running(&window) && !there(&window, "/buttons/act"));
    window.rt.update(|app, _| app.agents.care.asking = Some("codex".into()));
    window.settle();
    window.click("/buttons/act");
    window.settle();
    assert!(running(&window) && window.shows(texts.is_updating));
}

#[test]
fn an_agent_that_is_missing_is_found_where_one_is_added() {
    let texts = texts();
    let mut window = Window::sized(WIDE, |app| *app = scene("providers-states"));
    window.settle();
    assert!(there(&window, "/all/kiro") && !there(&window, "/all/opencode"));
    window.click("/head/named/add");
    window.settle();
    window.click("/agent-opencode");
    window.settle();
    assert!(window.shows(texts.program_missing_detail));
    // Without a daemon the button waits, so the page is shown as it would.
    window.rt.update(|app, _| {
        app.agents.draft = None;
        app.list_account("opencode");
    });
    window.settle();
    assert!(there(&window, "/all/opencode") && window.shows(texts.install));
}

#[test]
fn an_account_is_named_set_up_and_switched_off() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| {
            app.show_page(Page::Agents);
            app.agents.step = true;
        });
        window.until(|app| app.agents.care.upkeep.is_some());
        window.settle();
        let write = |window: &mut Window, field: &str, words: &str| {
            window.click(field);
            window.settle();
            window.command('a');
            window.press(Key::Text(words.into()));
            window.press(Key::Enter);
        };
        let setup = |app: &crate::app::App| app.accounts[0].setup.as_deref().cloned().unwrap_or_default();
        write(&mut window, "/account-name", "Mine");
        window.until(|app| app.accounts[0].name == "Mine");
        window.settle();
        write(&mut window, "/account-arguments", "--quick");
        window.until(|app| setup(app).arguments == "--quick");
        // Only one of them can say when it sums up its conversations.
        assert!(!window.shows(super::texts().window));

        window.settle();
        window.click("/about/more");
        window.settle();
        write(&mut window, "/account-variable(0)", "API_KEY");
        write(&mut window, "/account-value(0)", "s3cret");
        // What the daemon tells of it is that it is there.
        let kept = Variable { name: "API_KEY".into(), value: String::new(), secret: true, from: None };
        window.until(|app| setup(app).variables == [kept.clone()]);
        window.settle();
        let said =
            window.rt.elements().iter().any(|it| it.text.as_deref().is_some_and(|it| it.contains("s3cret")));
        assert!(!said, "it is not shown again");

        window.rt.update(|app, _| app.agents.step = false);
        window.settle();
        window.click("/scripted/used/on");
        window.until(|app| app.accounts[0].off());
        window.settle();
        window.until_shown(texts().account_off);
        window.rt.update(|app, _| app.agents.step = true);
        window.settle();
        window.click("/tail/reset");
        // Whether it is on is not put back with the rest.
        window.until(|app| setup(app) == AccountSetup { off: true, ..AccountSetup::default() });
        window.until(|app| app.accounts[0].name != "Mine");
    });
}

#[test]
fn the_keyboard_brings_what_it_comes_to_into_sight() {
    let mut window = Window::sized(WIDE, |app| *app = scene("harbor-providers"));
    window.settle();
    let focused = |window: &Window| window.rt.elements().into_iter().find(|it| it.focused);
    for _ in 0..80 {
        window.press(Key::Tab);
        window.settle();
        let Some(it) = focused(&window).filter(|it| it.path.contains("/both/detail/")) else { continue };
        assert!(it.visible[3] > 0.0, "{} at {:?} is out of sight", it.path, it.rect);
        if it.path.contains("/models/") && it.path.ends_with("/choice") {
            return;
        }
    }
    panic!("the keyboard never came to the models");
}

#[test]
fn a_model_that_is_switched_off_keeps_its_place_until_the_list_is_opened_again() {
    let mut window = Window::sized(WIDE, |app| *app = scene("harbor-providers"));
    window.settle();
    let models = window.rt.state.accounts[0].models.clone();
    let top = |window: &Window, at: usize| {
        let end = format!("/list/model-codex-{}", models[at].id);
        assert!(
            there(window, &end),
            "{:#?}",
            window
                .rt
                .elements()
                .iter()
                .filter(|it| it.path.contains("/model-codex"))
                .map(|it| it.path.clone())
                .collect::<Vec<_>>()
        );
        window.rect("a model", |it| it.path.ends_with(&end))[1]
    };
    window.click(&format!("/model-codex-{}/choice", models[0].id));
    window.settle();
    assert!(crate::agents::models::is_hidden(&window.rt.state, &window.rt.state.accounts[0], &models[0]));
    assert!(top(&window, 0) < top(&window, 1));
    window.rt.update(|app, _| app.list_account("codex"));
    window.settle();
    assert!(top(&window, 0) > top(&window, 1), "it stands with the hidden ones now");
}

#[test]
fn an_account_gets_a_color_that_tells_it_from_the_others() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| {
            app.show_page(Page::Agents);
            app.agents.step = true;
        });
        window.until(|app| app.agents.care.upkeep.is_some());
        window.settle();
        let color = |app: &crate::app::App| app.accounts[0].setup.as_deref().unwrap().color.clone();
        window.click("/accent-picker-trigger");
        window.settle();
        window.click("/parts/hex");
        window.command('a');
        window.press(Key::Text("#16A34".into()));
        window.settle();
        assert_eq!(color(&window.rt.state), "", "that is no color yet");
        window.press(Key::Text("A".into()));
        window.until(|app| color(app) == "#16a34a");
        window.settle();
        // It stays with what is typed elsewhere.
        window.press(Key::Escape);
        window.settle();
        window.click("/account-arguments");
        window.press(Key::Text("--quick".into()));
        window.press(Key::Enter);
        window.until(|app| app.accounts[0].setup.as_deref().is_some_and(|it| it.arguments == "--quick"));
        assert_eq!(color(&window.rt.state), "#16a34a");
        window.settle();
        window.rt.update(|app, _| app.agents.step = false);
        window.settle();
        assert!(there(&window, "/scripted/left/sign/agent/corner/letters"));
        window.rt.update(|app, _| app.agents.step = true);
        window.settle();
        window.click("/accent-picker-trigger");
        window.settle();
        window.click("/below/clear");
        window.until(|app| color(app).is_empty());
        // What the daemon said to the change before may still come in between.
        window.wait("the letters to go", |window| !there(window, "/corner/letters"));
    });
}

#[test]
fn whose_login_it_is_is_only_read_after_a_press_and_signing_out_is_asked_first() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("providers-account"));
    window.settle();
    let email = "developer@example.com";
    assert!(!window.shows(email) && window.shows(texts.signed_in_as));
    window.click("/status/said/account");
    window.settle();
    assert!(window.shows(email));
    // Another look at the page begins with the veil again.
    window.rt.update(|app, _| {
        app.list_account("codex-1");
        app.agents.leaving = Some("codex-1".into());
    });
    window.settle();
    assert!(!window.shows(email));
    assert!(
        window.shows(&texts.sign_out_of.replacen("{}", "Work", 1)) && window.shows(texts.sign_out_detail)
    );
    window.click("/buttons/cancel");
    window.settle();
    assert!(window.rt.state.agents.leaving.is_none());
}

#[test]
fn programs_are_only_updated_by_themselves_once_the_user_wants_that() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.show_page(Page::Agents));
        window.until(|app| app.agents.care.upkeep.is_some());
        window.settle();
        let on = |app: &crate::app::App| app.agents.care.upkeep.is_some_and(|it| it.installs);
        assert!(!on(&window.rt.state));
        window.click("/upkeep/rows/installs/choice");
        // The daemon keeps it.
        window.rt.update(|app, _| {
            app.agents.care.upkeep = None;
            app.ask_care(false);
        });
        window.until(on);
    });
}

#[test]
fn a_model_the_agent_does_not_name_can_be_added_changed_and_removed() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| {
            app.show_page(Page::Agents);
            app.agents.step = true;
        });
        window.until(|app| app.agents.care.upkeep.is_some());
        window.settle();
        let own = |app: &crate::app::App| app.accounts[0].models.iter().find(|it| it.custom).cloned();
        window.click("/adds/add-custom");
        window.settle();
        window.press(Key::Enter);
        window.settle();
        assert!(window.shows(crate::tests::texts().custom_nothing));
        window.press(Key::Text("my-model".into()));
        window.press(Key::Enter);
        // The daemon offers it with the others.
        window.until(|app| own(app).is_some());
        window.settle();
        let account = window.rt.state.accounts[0].id.clone();
        let line = format!("/model-{account}-my-model/acts");
        window.click(&format!("{line}/model-edit"));
        window.settle();
        window.press(Key::Text("Mine".into()));
        window.press(Key::Enter);
        window.until(|app| own(app).is_some_and(|it| it.name == "Mine" && it.id == "my-model"));
        window.settle();
        window.click(&format!("{line}/model-remove"));
        window.until(|app| own(app).is_none());
    });
}

#[test]
fn models_change_places_and_what_was_kept_in_the_window_goes_to_the_daemon() {
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        let account = window.rt.state.accounts[0].id.clone();
        window.rt.update(|app, _| {
            app.starred.insert((account.clone(), "one".into()));
            app.show_page(Page::Agents);
            app.agents.step = true;
            app.check_accounts();
        });
        window.until(|app| app.agents.care.upkeep.is_some() && app.starred.is_empty());
        let setup = |app: &crate::app::App| app.accounts[0].setup.as_deref().unwrap().clone();
        assert_eq!(setup(&window.rt.state).starred, ["one"]);
        window.rt.update(|app, _| app.star(None, &account, "one"));
        for id in ["one", "two"] {
            window.rt.update(|app, tx| {
                app.start_custom(tx);
                *app.custom_field() = rune::TextEdit::new(id);
                app.add_custom();
            });
            window.until(|app| app.accounts[0].models.iter().any(|it| it.id == id));
        }
        window.settle();
        let line = |id: &str| format!("/model-{account}-{id}");
        let top = |window: &Window, id: &str| window.rect("a model", |it| it.path.ends_with(&line(id)))[1];
        assert!(top(&window, "one") < top(&window, "two"));
        window.click(&format!("{}/acts/model-down", line("one")));
        window.settle();
        assert!(top(&window, "one") > top(&window, "two"));
        // It stays like that when the daemon tells of its accounts again.
        window.rt.update(|app, _| app.check_accounts());
        window.until(|app| !app.agents.checking);
        assert_eq!(setup(&window.rt.state).order, ["two", "one"]);
    });
}

#[test]
fn an_account_can_be_off_in_one_project_only() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::connected(profile);
        let root = folder.path().to_owned();
        window.rt.update(|app, _| app.add_project(&root));
        window.until(|app| !app.state.projects.is_empty());
        let project = *window.rt.state.state.projects.keys().next().unwrap();
        window.rt.update(|app, _| {
            app.show_page(Page::Agents);
            app.show_scope(Some(project));
        });
        window.settle();
        let account = window.rt.state.accounts[0].id.clone();
        window.click(&format!("/{account}/used/on"));
        let off = |app: &crate::app::App, project| app.accounts[0].off_in(project);
        assert!(off(&window.rt.state, Some(project)) && !off(&window.rt.state, None));
        // The daemon keeps it, and the way back is beside the switch.
        window.rt.update(|app, _| app.check_accounts());
        window.until(|app| !app.agents.checking);
        assert!(off(&window.rt.state, Some(project)));
        window.settle();
        window.click("/used/signs/reset");
        assert!(!off(&window.rt.state, Some(project)));
        assert!(window.rt.state.accounts[0].setup.as_deref().unwrap().projects.is_empty());
    });
}

fn lettered(window: &Window) -> bool {
    window.rt.elements().iter().any(|it| it.path.ends_with("/agent/corner/letters"))
}

#[test]
fn the_color_of_an_account_goes_with_its_threads() {
    let mut window = Window::new(|app| *app = scene("harbor-providers"));
    window.rt.state.page = None;
    window.settle();
    assert!(!lettered(&window));
    let mut window = Window::new(|app| *app = scene("harbor-colors"));
    window.settle();
    assert!(lettered(&window));
    let name = window.rt.state.accounts[1].name.clone();
    assert!(window.shows(&format!(" · {name}")));
}

#[test]
fn the_setup_says_where_the_program_runs_and_whether_it_is_there() {
    let texts = texts();
    let mut window = Window::sized(WIDE, |app| *app = scene("harbor-providers"));
    window.settle();
    assert!(window.shows(texts.device_detail) && window.shows(texts.program_there));
    // A program of the user's own is not Crucible's to install.
    window.rt.update(|app, _| {
        let setup = app.accounts[0].setup.get_or_insert_default();
        setup.program = "/opt/codex".into();
    });
    window.settle();
    assert!(!window.shows(texts.device_detail) && window.shows(texts.account));
}

#[test]
fn an_agent_of_ones_own_is_added_step_by_step() {
    let texts = texts();
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.show_page(Page::Agents));
        window.until(|app| app.agents.care.upkeep.is_some());
        window.settle();
        window.click("/head/named/add");
        window.settle();
        // The registry is not asked for real here. What was set up for another agent does not go along.
        window.rt.update(|app, _| {
            for field in [Field::Program, Field::Shadow, Field::Arguments] {
                *app.draft_field(field) = TextEdit::new("codex");
            }
            app.draft_what(What::Local);
            let draft = app.new_account().unwrap();
            draft.more = true;
            assert_eq!(draft.get(Field::Program).text, "");
            assert_eq!(
                (draft.get(Field::Shadow).text.as_str(), draft.get(Field::Arguments).text.as_str()),
                ("", "")
            );
        });
        window.settle();
        window.click("/buttons/act");
        window.settle();
        assert!(window.shows(texts.executable_missing));
        let write = |window: &mut Window, field: &str, words: &str| {
            window.click(field);
            window.settle();
            window.command('a');
            window.press(Key::Text(words.into()));
            window.settle();
        };
        write(&mut window, "/new-command", "no-such-sail");
        // It stands below what is seen of the dialog, but gets the keys at once.
        window.rt.update(|app, tx| app.add_argument(tx));
        window.settle();
        window.press(Key::Text("a b".into()));
        window.settle();
        assert_eq!(window.rt.state.new_account().unwrap().words[0].text, "a b");
        window.click("/buttons/act");
        window.settle();
        assert_eq!(window.rt.state.new_account().unwrap().step, 1);
        write(&mut window, "/new-label", "Little boat");
        assert!(window.shows("acp_little_boat"));
        write(&mut window, "/new-id", "acp");
        window.click("/buttons/act");
        window.settle();
        assert!(window.shows(&texts.id_taken.replacen("{}", "acp", 1)));
        write(&mut window, "/new-id", "boat");
        window.click("/buttons/act");
        window.until(|app| app.accounts.iter().any(|it| it.id == "boat"));
        window.settle();
        let app = &window.rt.state;
        let boat = app.accounts.iter().find(|it| it.id == "boat").unwrap();
        assert_eq!((boat.name.as_str(), boat.missing, boat.own), ("Little boat", true, true));
        assert!(app.agents.draft.is_none() && app.agents.listed.as_deref() == Some("boat"));
        assert!(window.shows(texts.account_added));
    });
}

#[test]
fn what_is_wrong_with_the_agent_of_a_thread_is_said_over_it() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("provider-signed-out"));
    window.settle();
    let name = window.rt.state.account().unwrap().name.clone();
    let title = texts.is_unauthenticated.replacen("{}", &name, 1);
    assert!(window.shows(&title) && window.shows(texts.open_provider_setup));
    window.click("/dismiss");
    window.settle();
    assert!(!there(&window, "/provider-note"));
    // It is put away for as long as nothing else is the matter.
    window.rt.update(|app, _| {
        let id = app.account().unwrap().id.clone();
        let account = app.accounts.iter_mut().find(|it| it.id == id).unwrap();
        (account.signed_out, account.problem) = (false, Some("it does not answer".into()));
    });
    window.settle();
    assert!(there(&window, "/provider-note") && window.shows("it does not answer"));
    window.click("/acts/setup");
    window.settle();
    let app = &window.rt.state;
    assert!(app.page == Some(Page::Agents) && app.agents.listed == app.account().map(|it| it.id.clone()));
}

#[test]
fn an_installation_that_lacks_a_part_is_installed_again() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("providers-reinstall"));
    window.settle();
    assert!(window.shows(texts.reinstall_needed) && window.shows(texts.reinstall_detail));
    window.rt.update(|app, _| app.agents.care.asking = Some("codex".into()));
    window.settle();
    let asked = texts.reinstall_asked.replacen("{}", "Codex", 1);
    assert!(window.shows(&asked) && window.shows("npm install -g @openai/codex@latest"));
}

#[test]
fn a_value_that_is_refused_stays_in_its_field() {
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene("providers-claude"));
    window.settle();
    let claude = |window: &Window| {
        let accounts = &window.rt.state.accounts;
        accounts.iter().find(|it| it.id == "claude").unwrap().setup.as_deref().unwrap().window.clone()
    };
    let write = |window: &mut Window, words: &str| {
        window.click("/account-window");
        window.settle();
        window.command('a');
        window.press(Key::Text(words.into()));
        window.press(Key::Enter);
        window.settle();
    };
    write(&mut window, "a lot");
    assert!(window.shows(texts().value_not_saved));
    assert_eq!(claude(&window), "400000");
    // Not even what the daemon says next takes it away.
    window.press(Key::Tab);
    window.rt.update(|app, _| app.fields_known());
    window.settle();
    assert_eq!(window.rt.state.account_field(Part::Window).text, "a lot");
    write(&mut window, "500000");
    assert!(!window.shows(texts().value_not_saved));
    assert_eq!(claude(&window), "500000");
}

#[test]
fn an_endpoint_of_ones_own_is_named() {
    let mut window = Window::new(|app| {
        *app = scene("providers-claude");
        let claude = app.accounts.iter_mut().find(|it| it.id == "claude").unwrap();
        (claude.endpoint, claude.problem) = (Some("proxy.example".into()), None);
    });
    window.settle();
    assert!(window.shows(&format!("{} (proxy.example)", texts().own_endpoint)));
}

#[test]
fn an_agent_is_added_from_the_choice_of_a_model() {
    let mut window = Window::new(|app| *app = scene("picker"));
    window.settle();
    window.click("/rail/foot/add");
    window.settle();
    let app = &window.rt.state;
    assert!(app.picker.is_none() && app.page.is_none() && app.agents.draft.is_some());
}

#[test]
fn the_sessions_an_agent_keeps_can_be_imported_and_deleted() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 3000.0), |app| *app = scene("providers-sessions"));
    // Nobody is at the other end, so what is asked stays without an answer.
    let dir = tempfile::tempdir().unwrap();
    let link = Link::start(Profile::new(dir.path().to_owned()), |_| Ok(()), |_| {}).unwrap();
    window.rt.state.link = Some(link);
    window.settle();
    assert!(window.shows(texts.session_brought) && window.shows(texts.load_more));
    // It has a thread already, so it can neither be imported nor deleted.
    let pressable = |window: &Window, words: &str, name: &str| {
        let label = format!("{words}: {name}");
        window.rt.elements().iter().any(|it| it.label.as_deref() == Some(&label) && !it.disabled)
    };
    assert!(!pressable(&window, texts.session_brought, "Paint the hull"));
    assert!(!pressable(&window, texts.delete, "Paint the hull"));
    assert!(pressable(&window, texts.session_bring, "Why does the crane stop?"));

    let crane = "4e9a7d10-22c3-4f1b-8a6e-6f7081920a1b";
    window.click(&format!("session-{crane}/acts/delete"));
    window.settle();
    assert!(window.shows(texts.session_delete_detail));
    window.click_text(texts.cancel);
    window.settle();
    assert!(!window.shows(texts.session_delete_detail) && window.shows(crane));

    window.click(&format!("session-{crane}/acts/bring"));
    window.settle();
    assert!(window.shows(texts.session_bringing));
    // One thing after the other.
    assert!(!pressable(&window, texts.delete, "Why does the crane stop?"));
}
