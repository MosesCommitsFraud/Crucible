//! The page about Git, the servers of repositories.

use crucible_proto::{HostKind, Reason, SignedIn};

use super::*;
use crate::rules::About;

fn page(name: &str) -> Window {
    let mut window = Window::sized((1280.0, 3400.0), |app| *app = scene(name));
    window.settle();
    window
}

#[test]
fn a_server_is_offered_once_the_user_wants_it() {
    let mut window = page("source-control");
    let offered = |window: &Window, kind| window.rt.state.state.repos.offers(kind);
    assert!(offered(&window, HostKind::Github) && !offered(&window, HostKind::Gitlab));
    window.click("/gitlab/line/end/choice");
    window.click("/github/line/end/choice");
    window.settle();
    assert!(!offered(&window, HostKind::Github) && offered(&window, HostKind::Gitlab));
    // Git itself can only be there or not.
    let shown = window.rt.state.forges.known.clone();
    assert!(shown.unwrap().0.is_some() && window.shows("git version 2.52.0.windows.1"));
}

#[test]
fn a_token_that_is_not_taken_stays_and_says_why() {
    let texts = texts();
    let mut window = page("source-control");
    window.click("/github/line/end/toggle");
    window.settle();
    window.rt.update(|app, _| {
        app.services.form_mut().token = rune::TextEdit::new(" t0k ");
        app.services.busy = true;
        // Another answer, to what the page asked for, says nothing about it.
        app.hear(News::Services(false, Ok(Vec::new())));
        assert!(app.services.busy && app.services.form().token.text == " t0k ");
        app.hear(News::Services(true, Err(Reason::BadToken.into())));
    });
    window.settle();
    assert!(window.shows(texts.because_bad_token));
    assert_eq!(window.rt.state.services.form().token.text, " t0k ");
    let signed = SignedIn { host: "github.com".into(), name: "Anna".into(), token_from: None };
    window.rt.update(|app, _| {
        app.services.busy = true;
        app.hear(News::Services(true, Ok(vec![signed])));
    });
    window.settle();
    assert!(window.rt.state.services.wrong.is_none() && !window.shows(texts.because_bad_token));
    assert!(window.rt.state.services.form().token.text.is_empty() && window.shows(texts.remove));
}

/// What a password manager has is not typed.
#[test]
fn a_token_can_lie_in_a_password_manager() {
    let texts = texts();
    let mut window = page("servers-secrets");
    assert!(window.shows("op://Private/GitHub/token"));
    window.rt.update(|app, _| app.services.form_mut().from.place = rune::TextEdit::new("GitHub"));
    window.settle();
    assert!(window.shows(texts.bad_secret_reference));
    let from = |window: &Window| window.rt.state.services.form().from;
    assert!(from(&window).misplaced() && !from(&window).is_ready(&rune::TextEdit::new("typed")));
    // Removing the account of the password manager says what stops working.
    let uses = window.rt.state.secret_uses("work", texts);
    assert!(uses.iter().any(|it| it.starts_with("GitHub (github.com)")));
    // Typed here again, the field is empty.
    window.choose("token-source", 0);
    window.settle();
    assert_eq!(from(&window).store, None);
    assert!(!window.shows(texts.bad_secret_reference));
}

#[test]
fn accounts_of_github_can_be_read_only_when_asked_and_chosen_for_each_server() {
    let texts = texts();
    let mut window = page("servers");
    assert!(!window.shows("anna-berg"));
    window.click("/github/line/end/toggle");
    window.settle();
    assert!(window.shows(texts.account_gone) && !window.shows("harbor-bot"));
    window.click("/accounts/head/eye");
    window.settle();
    assert!(window.shows("anna-berg") && window.shows("old-anna"));

    window.click("/gone/active");
    window.settle();
    let hosts = |window: &Window| window.rt.state.state.repos.hosts.clone();
    assert!(hosts(&window).is_empty() && !window.shows(texts.account_gone));
    window.choose("account-github.com", 2);
    window.settle();
    assert_eq!(hosts(&window)["github.com"].account.as_deref(), Some("harbor-bot"));
    window.choose("account-github.com", 0);
    window.settle();
    assert!(hosts(&window).is_empty());
    window.click("/on-git.harbor.dev/line/choice");
    window.settle();
    assert!(hosts(&window)["git.harbor.dev"].off);
}

#[test]
fn an_owner_or_a_repository_is_asked_for_as_somebody_else() {
    let texts = texts();
    let mut window = page("servers-overrides");
    let github = |window: &Window| window.rt.state.state.repos.hosts["github.com"].clone();
    assert!(window.shows(&texts.override_gone.replacen("{}", "harbor/website", 1)));
    assert!(window.shows(texts.override_owner) && !window.shows("harbor-bot"));
    window.click("/rule-harbor:website/remove");
    window.settle();
    assert!(github(&window).repositories.is_empty());
    window.rt.update(|app, _| app.add_rule("github.com", About::Repository, "harbor/website"));
    window.settle();
    // Somebody else than it is by its owner.
    assert_eq!(github(&window).repositories["harbor/website"], "anna-berg");
    window.choose("account-github.com-harbor", 0);
    window.settle();
    assert_eq!(github(&window).owners["harbor"], "anna-berg");
    let left = window.rt.state.without_rule("github.com");
    assert_eq!(left, [(About::Repository, "harbor/crucible".to_owned())]);
}

#[test]
fn a_project_chooses_the_account_of_its_repository() {
    let mut window = page("source-control-project");
    window.choose("project-account", 1);
    window.settle();
    let rules = |window: &Window| window.rt.state.state.repos.hosts["github.com"].repositories.clone();
    assert_eq!(rules(&window)["harbor/crucible"], "anna-berg");
    window.choose("project-account", 0);
    window.settle();
    assert!(!rules(&window).contains_key("harbor/crucible"));
}
