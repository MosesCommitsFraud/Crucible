//! The page about Git, the servers of repositories and what keeps issues.

use crucible_proto::{HostKind, IssueSource, Reason, Service, SignedIn};

use super::*;
use crate::rules::About;
use crate::services::{Slot, Wrong};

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
fn bitbucket_takes_a_token_and_says_why_it_does_not() {
    let texts = texts();
    let mut window = page("source-control");
    assert!(!window.shows(texts.access_token));
    window.click("/bitbucket/line/end/toggle");
    window.settle();
    assert!(window.shows(texts.access_token) && window.shows(texts.atlassian_email));
    let own = Slot { form: crate::services::BITBUCKET_API.into(), ..Slot::new(Service::Bitbucket, "") };
    window.rt.update(|app, _| {
        app.services.form_mut(&own.form).token = rune::TextEdit::new(" t0k ");
        app.sign_in_to(&own);
    });
    window.settle();
    // A token of an account is of no use without the address of the account.
    assert!(window.shows(&texts.enter_first.replace("{}", texts.atlassian_email)));
    window.rt.update(|app, _| {
        app.services.busy = Some(own.form.clone());
        app.hear(News::Services(Err(Reason::NoBitbucketKey.into())));
    });
    window.settle();
    assert!(window.shows(texts.because_no_bitbucket_key));
    assert_eq!(window.rt.state.services.form(&own.form).token.text, " t0k ");
    let signed = SignedIn {
        service: Service::Bitbucket,
        id: String::new(),
        site: String::new(),
        name: "Anna".into(),
        user: String::new(),
        token_from: None,
    };
    window.rt.update(|app, _| {
        app.services.busy = Some(own.form.clone());
        app.hear(News::Services(Ok(vec![signed])));
    });
    window.settle();
    assert!(window.rt.state.services.wrong.is_none() && !window.shows(texts.because_no_bitbucket_key));
    assert!(window.rt.state.services.form(&own.form).token.text.is_empty() && window.shows(texts.remove));
}

#[test]
fn jira_wants_to_know_where_it_is() {
    let mut window = page("source-control");
    window.click("/jira/line/end/toggle");
    window.settle();
    let slot = Slot::new(Service::Jira, "");
    let missing = |window: &Window| match &window.rt.state.services.wrong {
        Some((_, Wrong::Missing(what))) => what(texts()),
        _ => "",
    };
    window.rt.update(|app, _| {
        app.services.form_mut(&slot.form).token = rune::TextEdit::new("t0k");
        app.sign_in_to(&slot);
    });
    assert_eq!(missing(&window), texts().jira_site);
    window.rt.update(|app, _| {
        app.services.form_mut(&slot.form).site = rune::TextEdit::new("harbor.atlassian.net");
        app.sign_in_to(&slot);
    });
    assert_eq!(missing(&window), texts().account_email);
}

/// What a password manager has is not typed, and not asked for again only because its field is left.
#[test]
fn a_token_can_lie_in_a_password_manager() {
    let texts = texts();
    let mut window = page("servers-secrets");
    assert!(window.shows("op://Private/Linear/credential"));
    let slot = Slot::new(Service::Linear, "");
    let from = |window: &Window| window.rt.state.services.form(&slot.form).from;
    window.rt.update(|app, _| app.services.form_mut(&slot.form).from.place = rune::TextEdit::new("Linear"));
    window.settle();
    assert!(window.shows(texts.bad_secret_reference));
    assert!(from(&window).misplaced() && !from(&window).is_ready(&rune::TextEdit::new("typed")));
    // Removing the account of the password manager says what stops working.
    let uses = window.rt.state.secret_uses("work", texts);
    assert!(uses.iter().any(|it| it.starts_with("Linear")) && uses.iter().any(|it| it.starts_with("GitHub")));
    // Typed here again, the field is empty.
    window.choose("token-source-linear", 0);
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
fn a_project_takes_its_issues_from_a_team() {
    let texts = texts();
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.rt.update(|app, _| app.show_page(Page::SourceControl));
        window.until(|app| app.services.list.is_some() && app.forges.known.is_some());
        let from = IssueSource { service: Service::Linear, account: String::new(), place: "WEB".into() };
        let place = crucible_proto::IssuePlace { source: from.clone(), name: "Website".into() };
        let name = "Anna".to_owned();
        let signed = SignedIn {
            service: Service::Linear,
            id: String::new(),
            site: String::new(),
            name,
            user: String::new(),
            token_from: None,
        };
        window.rt.update(|app, _| {
            app.services.list = Some(vec![signed]);
            app.services.places = vec![place];
        });
        window.settle();
        window.click("/linear/line/end/toggle");
        window.settle();
        let id = *window.rt.state.state.projects.keys().next().unwrap();
        assert!(window.shows(texts.linear_projects));
        window.choose(&format!("issues-linear-{id}"), 1);
        window.until(|app| app.state.projects[&id].issues == Some(from.clone()));
    });
}

#[test]
fn a_second_account_is_kept_beside_the_first() {
    let texts = texts();
    let mut window = page("servers");
    window.click("/linear/line/end/toggle");
    window.settle();
    window.click("/another/add");
    window.settle();
    assert!(window.shows(&texts.for_new_account.replace("{}", "Linear")));
    let services = &window.rt.state.services;
    assert_eq!(services.next(Service::Linear).id, "2");
    // The second account of Jira has one already.
    assert_eq!(services.next(Service::Jira).id, "3");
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
