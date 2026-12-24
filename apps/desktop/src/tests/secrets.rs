//! The page about the accounts of a password manager, and what reads from them.

use crucible_proto::SecretReference;
use rune::Key;

use super::{Window, scene, texts, with_daemon};
use crate::settings::Page;

fn write(window: &mut Window, field: &str, words: &str) {
    window.click(field);
    window.settle();
    window.command('a');
    window.press(Key::Text(words.into()));
    window.settle();
}

/// None of it asks the password manager for anything.
#[test]
fn an_account_of_a_password_manager_is_added_named_anew_and_removed() {
    let texts = texts();
    with_daemon(|profile| {
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.show_page(Page::Secrets));
        window.until(|app| app.secrets.stores.is_some());
        window.settle();
        assert!(window.shows(texts.no_secret_providers));
        window.click("/head/add");
        window.settle();
        write(&mut window, "/secret-store-name", "Work");
        window.press(Key::Enter);
        window.settle();
        assert!(window.shows(texts.enter_op_account));
        write(&mut window, "/secret-store-account", "example.1password.com");
        window.press(Key::Enter);
        window.until(|app| app.secrets.all().len() == 1);
        window.settle();
        assert!(!window.shows("example.1password.com"), "it is only shown when somebody wants to see it");
        window.click("/acts/edit");
        window.settle();
        write(&mut window, "/secret-store-name", "Office");
        window.press(Key::Enter);
        window.until(|app| app.secrets.all()[0].name == "Office");
        assert_eq!(window.rt.state.secrets.all()[0].id, "work", "what reads from it finds it still");
        window.settle();
        window.click("/acts/remove");
        window.settle();
        assert!(window.shows(&texts.secret_unused.replacen("{}", "Office", 1)));
        window.click("/buttons/act");
        window.until(|app| app.secrets.all().is_empty());
    });
}

#[test]
fn a_variable_is_read_from_there_once_its_place_is_written() {
    let texts = texts();
    let mut window = Window::sized((1700.0, 900.0), |app| *app = scene("providers-secrets"));
    window.settle();
    let last = window.rt.state.agents.care.fields.variables.len() - 1;
    window.rt.update(|app, tx| app.choose_secret_source(last, Some("work".into()), tx));
    window.settle();
    let before = window.rt.state.agents.care.fields.variables[last].from();
    assert!(before.is_some());
    let place = format!("/account-place({last})");
    write(&mut window, &place, "Private/Gateway");
    assert!(window.shows(texts.bad_secret_reference));
    write(&mut window, &place, "op://Private/Gateway/token");
    assert!(!window.shows(texts.bad_secret_reference));
    let from = SecretReference { store: "work".into(), path: "op://Private/Gateway/token".into() };
    assert_eq!(window.rt.state.agents.care.fields.variables[last].from(), Some(from));
}

#[test]
fn what_reads_from_an_account_is_named_before_it_goes() {
    let mut window = Window::new(|app| *app = scene("secret-removing"));
    window.settle();
    let uses = window.rt.state.secret_uses("work", texts());
    assert!(!uses.is_empty() && uses.iter().all(|it| window.shows(it)));
}
