//! The page with the issues of all projects, one of them beside it, and a new one.

use super::*;
use crate::desk::On;
use crate::issue_list::{Part, State};
use crate::link::{IssuesAsked, IssuesFound, IssuesOf};
use crate::way::Board;

const OFFLINE: &str = "Notes typed offline are lost on reload";
const COLOUR: &str = "The selection colour is hard to see in dark mode";
const SLOW: &str = "Search answers slowly for short queries";
const FLAKY: &str = "Checkout test fails once in ten runs";

fn shown(name: &'static str) -> Window {
    let mut window = Window::sized((1280.0, 820.0), move |app| *app = scene(name));
    window.settle();
    window
}

/// The titles as they stand below each other.
fn titles(window: &Window) -> Vec<String> {
    let titles =
        window.rt.elements().into_iter().filter(|it| !it.exiting && it.path.ends_with("/first/title"));
    titles.filter_map(|it| it.text).collect()
}

fn project(window: &Window, name: &str) -> ProjectId {
    window.rt.state.state.projects.values().find(|it| it.name == name).unwrap().id
}

/// What the page wants to know of a project.
fn asked(app: &App, project: ProjectId) -> (IssuesOf, IssuesAsked) {
    app.asked_issues().into_iter().find(|it| it.0.project == project).expect("it is asked")
}

/// Answers what the page asks about a project, in place of its forge.
fn known(window: &mut Window, project: ProjectId, issues: Vec<Issue>) {
    window.rt.update(|app, _| {
        let (of, asked) = asked(app, project);
        app.hear(News::Issues(of, asked, Ok(IssuesFound { issues, more: false })));
    });
    window.settle();
}

fn detailed(window: &mut Window, project: ProjectId, number: u64, detail: IssueDetail) {
    window.rt.update(|app, _| {
        let of = app.issues_of(project);
        app.hear(News::IssueDetail(of, number, Ok(detail)));
    });
    window.settle();
}

/// The field for what is looked for, in the menu that is open.
fn write(window: &mut Window, words: &str) {
    window.press(Key::Text(words.into()));
    window.settle();
}

#[test]
fn issues_stand_below_the_place_they_are_kept_at() {
    let window = shown("harbor-issues");
    assert_eq!(titles(&window), [OFFLINE, COLOUR, SLOW, FLAKY]);
    let texts = texts();
    let place = format!("· github.harbor.test · {}", (texts.projects_count)(2));
    assert!(window.shows("GitHub") && window.shows(&place));

    let window = shown("harbor-issues-elsewhere");
    assert_eq!(titles(&window), [OFFLINE, COLOUR, FLAKY, SLOW]);
    assert!(window.shows("Linear") && window.shows("ENG-16"));
}

#[test]
fn filters_narrow_the_issues_before_the_forge_answers() {
    let mut window = shown("harbor-issues");
    let texts = texts();
    window.rt.update(|app, _| app.want_issues(|page| page.labels = vec!["bug".into()]));
    window.settle();
    assert_eq!(titles(&window), [OFFLINE, FLAKY]);
    window.rt.update(|app, _| app.want_issues(|page| page.words = "checkout".into()));
    window.settle();
    assert_eq!(titles(&window), [FLAKY]);
    // Whose they are only the forge knows, so nothing is shown until it says so.
    window.rt.update(|app, _| {
        app.want_issues(|page| *page = Default::default());
        app.want_issues(|page| page.part = Part::Mentioned);
    });
    window.settle();
    assert!(titles(&window).is_empty() && window.shows(texts.loading_issues));
    // A late answer to another question does not show.
    let harbor = project(&window, "harbor");
    let (of, late) = asked(&window.rt.state, harbor);
    window.rt.update(|app, _| {
        app.want_issues(|page| (page.part, page.state) = (Part::Everyone, State::Closed));
        app.hear(News::Issues(of, late, Ok(IssuesFound { issues: vec![Issue::default()], more: false })));
    });
    window.settle();
    assert!(titles(&window).is_empty());
}

#[test]
fn a_filter_is_chosen_in_the_menu_and_the_button_counts_it() {
    let mut window = shown("harbor-issues");
    let texts = texts();
    window.click("/issues-by-filters-trigger");
    window.settle();
    window.click_text(texts.filter_by_labels);
    window.settle();
    write(&mut window, "edit");
    window.press_on("editor", |it| it.path.ends_with("/label-editor") && it.role.starts_with("menuitem"));
    window.settle();
    assert_eq!(window.rt.state.issue_list.wanted.labels, ["editor"]);
    assert_eq!(titles(&window), [COLOUR]);
    let count =
        |it: &ElementInfo| it.path.contains("/issues-by-filters-trigger/") && it.text.as_deref() == Some("1");
    assert!(window.rt.elements().iter().any(count));
}

#[test]
fn projects_can_be_left_out_and_brought_back() {
    let mut window = shown("harbor-issues");
    let api = project(&window, "harbor-api");
    window.rt.update(|app, _| app.show_issues_of(api));
    window.settle();
    assert_eq!(titles(&window), [SLOW]);
    let every = window.rt.state.state.projects.keys().copied().collect();
    window.rt.update(|app, _| app.want_issues(|page| page.hidden = every));
    window.settle();
    assert!(window.shows(texts().every_project_hidden));
    window.click("/show");
    window.settle();
    assert_eq!(titles(&window).len(), 4);
}

#[test]
fn what_the_page_of_the_issues_shows_is_there_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = Window::sized((1280.0, 820.0), |app| {
        *app = scene("harbor-issues");
        app.remember(folder.path()).unwrap();
        app.show_issues();
    });
    window.settle();
    window.command('f');
    window.settle();
    write(&mut window, "offline");
    window.rt.update(|app, _| app.save());
    let mut later = App::new();
    later.remember(folder.path()).unwrap();
    assert_eq!(later.issue_list.search.text, "offline");
    assert_eq!(later.issue_list.wanted, window.rt.state.issue_list.wanted);
}

#[test]
fn the_page_of_the_issues_opens_from_the_sidebar_and_leads_back() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    let before = window.rt.state.open;
    window.click("/ways/issues");
    window.settle();
    assert!(window.rt.state.board == Some(Board::Issues) && window.shows(texts().loading_issues));
    write(&mut window, "notes");
    assert_eq!(window.rt.state.issue_list.wanted.words, "notes");
    window.click("/ways/back");
    window.settle();
    assert!(window.rt.state.board.is_none() && window.rt.state.open == before);
}

#[test]
fn an_issue_opens_beside_the_list_with_all_that_belongs_to_it() {
    let mut window = shown("harbor-issue-more");
    let texts = texts();
    for said in [texts.pull_body, texts.linked_pulls, texts.linked_issues, texts.issue_parts, "Bug"] {
        assert!(window.shows(said), "{said}");
    }
    assert!(window.shows(&format!("{} (2)", texts.issue_activity)));
    assert!(window.shows(&texts.event_renamed.replacen("{}", OFFLINE, 1)));
    // A pull request of the same project opens here.
    window.click("/pull--45");
    window.settle();
    let harbor = project(&window, "harbor");
    assert_eq!(window.rt.state.pulls.viewing, Some((harbor, 45)));
    assert!(window.rt.state.board == Some(Board::Pulls));
    window.click("/ways/back");
    window.settle();
    assert!(window.rt.state.board == Some(Board::Issues));
}

#[test]
fn what_was_done_with_an_issue_shows_at_once() {
    let mut window = shown("harbor-issue");
    let texts = texts();
    let harbor = project(&window, "harbor");
    let done = |window: &mut Window, act| {
        window.rt.update(|app, _| {
            app.issues.acting = Some(act);
            let of = app.issues_of(harbor);
            app.hear(News::IssueChanged(of, 44, Ok(())));
        });
        window.settle();
    };
    window.click("/issue-state-trigger");
    window.settle();
    assert!(window.shows(texts.issue_not_planned) && window.shows(texts.issue_duplicate));
    done(&mut window, IssueAct::Close { not_planned: true, duplicate: false });
    let issue = window.rt.state.viewed_issue().unwrap();
    assert!(issue.closed && issue.not_planned);
    done(&mut window, IssueAct::Rename { title: "Notes are lost".into() });
    assert!(titles(&window).contains(&"Notes are lost".to_owned()));
    let change = PullEdit { facet: PullFacet::Labels, name: "editor".into(), on: true };
    done(&mut window, IssueAct::Give { change });
    assert_eq!(window.rt.state.given(On::Issue, PullFacet::Labels), ["bug", "editor"]);
    // What went wrong is said, and what was written stays.
    window.rt.update(|app, _| {
        app.issues.comment = TextEdit::new("Thanks");
        app.issues.acting = Some(IssueAct::Comment { body: "Thanks".into() });
        let of = app.issues_of(harbor);
        app.hear(News::IssueChanged(of, 44, Err(Reason::NoForgeLogin.into())));
    });
    let app = &mut window.rt.state;
    assert!(app.problem.take().is_some() && app.issues.comment.text == "Thanks");
    done(&mut window, IssueAct::Comment { body: "Thanks".into() });
    assert!(window.rt.state.issues.comment.text.is_empty());
}

#[test]
fn a_title_is_written_anew_where_it_stands() {
    let mut window = shown("harbor-issue");
    window.click("/head/title/edit");
    window.settle();
    let writing = |app: &App| app.issues.desk.writing.as_ref().map(|it| it.1.text.clone());
    assert_eq!(writing(&window.rt.state).as_deref(), Some(OFFLINE));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(writing(&window.rt.state), None);
}

#[test]
fn a_new_issue_gets_its_labels_and_a_target_before_it_is_sent() {
    let mut window = shown("harbor-issues");
    let texts = texts();
    window.click("/middle/tools/new");
    window.settle();
    assert!(window.rt.state.issues.creating.is_some());
    // The keyboard is in the title.
    write(&mut window, "Broken");
    let harbor = window.rt.state.issues.creating.as_ref().unwrap().project;
    window.click("/choose-Labels-trigger");
    window.settle();
    let tags = vec![Label { name: "bug".into(), ..Label::default() }];
    let options = PullOptions { tags, labels: vec!["bug".into()], ..PullOptions::default() };
    window.rt.update(|app, _| app.hear(News::PullOptions(harbor, Ok(options))));
    window.settle();
    write(&mut window, "bu");
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.issues.creating.as_ref().unwrap().labels, ["bug"]);
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.issues.creating.is_some(), "only the list closes");
    // Another place has other labels, and what was written stays.
    window.click("/issue-target-trigger");
    window.settle();
    let api = project(&window, "harbor-api");
    let other = if harbor == api { project(&window, "harbor") } else { api };
    let item = format!("/{other}");
    window.press_on("the other place", |it| it.path.ends_with(&item) && it.role.starts_with("menuitem"));
    window.settle();
    let new = window.rt.state.issues.creating.as_ref().unwrap();
    assert!(new.project == other && new.labels.is_empty() && new.title.text == "Broken");
    window.click_text(texts.cancel);
    window.settle();
    assert!(window.rt.state.issues.creating.is_none());
}

#[test]
fn a_new_issue_opens_once_the_forge_has_it() {
    let mut window = shown("harbor-issue-new");
    let harbor = project(&window, "harbor");
    let created = |window: &mut Window, found| {
        window.rt.update(|app, _| {
            app.issues.creating.as_mut().unwrap().busy = true;
            let of = app.issues_of(harbor);
            app.hear(News::IssueCreated(of, found));
        });
        window.settle();
    };
    created(&mut window, Err(Reason::NoForgeLogin.into()));
    let new = window.rt.state.issues.creating.as_ref().unwrap();
    assert!(!new.busy && new.failed.is_some());
    created(&mut window, Ok(48));
    assert!(window.rt.state.issues.creating.is_none());
    assert_eq!(window.rt.state.issues.viewing, Some((harbor, 48)));
}

#[test]
fn a_project_takes_its_issues_from_elsewhere() {
    use crucible_proto::{IssuePlace, IssueSource, Service};
    let texts = texts();
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        let project = window.rt.state.project().unwrap();
        window.rt.state.issue_list.held = true;
        let engine = IssueSource { service: Service::Linear, account: String::new(), place: "ENG".into() };
        let place = IssuePlace { source: engine.clone(), name: "Engine".into() };
        let own = Issue { number: 7, title: "Crash".into(), ..Issue::default() };
        window.rt.update(|app, _| app.show_issues());
        let before = asked(&window.rt.state, project);
        known(&mut window, project, vec![own.clone()]);
        assert!(window.shows("#7"));
        window.rt.update(|app, _| app.issue_places_known(project, vec![place]));
        window.settle();
        let choose = |window: &mut Window, at: usize| {
            window.click("/issues-by-host-trigger");
            window.settle();
            window.click(&format!("/source-of-{project}"));
            window.settle();
            window.click(&format!("/source-{at}"));
        };
        choose(&mut window, 1);
        window.until(|app| app.state.projects[&project].issues.is_some());
        assert_eq!(window.rt.state.state.projects[&project].issues, Some(engine));
        // An answer that was still on its way is about the other place.
        let (late, question) = before;
        window.rt.update(|app, _| {
            app.look_at_issues();
            let found = IssuesFound { issues: vec![own.clone()], more: false };
            app.hear(News::Issues(late.clone(), question, Ok(found)));
            app.hear(News::IssueCreated(late, Ok(7)));
        });
        window.settle();
        assert!(!window.shows("#7") && window.rt.state.issues.viewing.is_none());
        known(&mut window, project, vec![Issue { key: "ENG-7".into(), ..own }]);
        assert!(window.shows("ENG-7") && window.shows("Linear"));
        assert!(!window.shows(texts.issue_source_own));
        choose(&mut window, 0);
        window.until(|app| app.state.projects[&project].issues.is_none());
    });
}

#[test]
fn a_new_issue_starts_from_a_template_of_the_project() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
        let templates = root.join(".github").join("ISSUE_TEMPLATE");
        std::fs::create_dir_all(&templates).unwrap();
        let bug = "---\nname: Bug report\nabout: Something is broken\ntitle: \"[Bug] \"\nlabels: bug\n---\n\n## Steps\n";
        std::fs::write(templates.join("bug.md"), bug).unwrap();
        let mut window = Window::in_project(profile, root);
        window.rt.state.issue_list.held = true;
        let project = window.rt.state.project().unwrap();
        window.rt.update(|app, _| app.show_issues());
        let url = "https://github.com/anna/project/issues/1";
        known(&mut window, project, vec![Issue { number: 1, url: url.into(), ..Issue::default() }]);
        window.click("/middle/tools/new");
        // The templates are read from the folder by the daemon, without the forge.
        window.until(|app| app.issues.creating.as_ref().is_some_and(|it| !it.templates.is_empty()));
        window.click("/issue-template-trigger");
        window.settle();
        window.click("/template-0");
        window.settle();
        let new = window.rt.state.issues.creating.as_ref().unwrap();
        assert_eq!((new.title.text.as_str(), new.body.text.as_str()), ("[Bug] ", "## Steps"));
        assert_eq!(new.labels, ["bug"]);
    });
}

#[test]
fn work_on_an_issue_starts_in_a_worktree_and_tells_what_was_said() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path();
        git(root, &["init", "--quiet", "--initial-branch", "main"]);
        git(root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
        let mut window = Window::in_project(profile, root);
        window.until(|app| app.repository().is_some());
        window.rt.state.issue_list.held = true;
        let project = window.rt.state.project().unwrap();
        window.rt.update(|app, _| app.show_issues());
        let (number, title) = (7, "Crash on start".to_owned());
        let issue = Issue { number, title, labels: vec!["bug".into()], ..Issue::default() };
        known(&mut window, project, vec![issue]);
        assert!(window.shows("Crash on start") && window.shows("bug"));
        window.click(&format!("/issue-{project}-7"));
        window.settle();
        let remark =
            |at, body: &str| Remark { author: "anna".into(), at, body: body.into(), ..Remark::default() };
        let old = "x".repeat(9_000);
        let remarks = vec![remark(1, &old), remark(2, "Also **here**")];
        let detail = IssueDetail { body: "It stops.".into(), remarks, ..IssueDetail::default() };
        detailed(&mut window, project, 7, detail);
        assert!(window.shows("It stops.") && window.shows("anna") && window.shows("here"));
        window.click("/crumbs/work");
        window.settle();
        let app = &window.rt.state;
        assert!(app.apart && app.board.is_none() && app.open.is_none());
        let written = &app.draft().text;
        // The branch takes the number from the first line.
        assert!(written.starts_with("Issue #7: Crash on start\n"));
        assert!(written.contains("Labels: bug") && written.contains("Description:\nIt stops."));
        assert!(written.ends_with("anna: Also **here**") && !written.contains("xxx"));
    });
}

#[test]
fn an_issue_of_an_older_daemon_can_still_be_commented_and_closed() {
    let mut window = shown("harbor-issues");
    let harbor = project(&window, "harbor");
    window.click(&format!("/issue-{harbor}-44"));
    window.settle();
    detailed(&mut window, harbor, 44, IssueDetail { body: "It stops.".into(), ..IssueDetail::default() });
    let texts = texts();
    assert!(window.shows(texts.issue_quiet) && window.shows("It stops."));
    let there = |window: &Window, end: &str| window.rt.elements().iter().any(|it| it.path.contains(end));
    assert!(there(&window, "/issue-composer") && there(&window, "/issue-state-trigger"));
    // It does not take labels or another description.
    assert!(!there(&window, "/description/edit") && !there(&window, "/choose-Labels"));
}
