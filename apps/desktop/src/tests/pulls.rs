//! The page with the pull requests of all projects.

use crucible_proto::{LinkKey, PullDetail};

use super::*;
use crate::link::{PullsAsked, PullsFound};
use crate::pull_list::{PullList, State};
use crate::way::Board;

const FLAKY: &str = "Remove the sleep from the checkout test";
const DARK: &str = "Dark mode for the notes editor";
const EXPORT: &str = "Export notes as CSV";
const NODE: &str = "Upgrade to Node 24";

fn listed() -> Window {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("harbor-pulls-page"));
    window.settle();
    window
}

/// The titles as they stand below each other.
fn titles(window: &Window) -> Vec<String> {
    let titles =
        window.rt.elements().into_iter().filter(|it| !it.exiting && it.path.ends_with("/first/title"));
    titles.filter_map(|it| it.text).collect()
}

/// The names of the groups as they stand below each other.
fn headings(window: &Window) -> Vec<String> {
    let of_list = |it: &ElementInfo| it.path.ends_with("/heading") && !it.path.contains("/sidebar/");
    let headings = window.rt.elements().into_iter().filter(|it| !it.exiting && of_list(it));
    headings.filter_map(|it| it.label).collect()
}

fn write(window: &mut Window, words: &str) {
    window.command('f');
    window.settle();
    window.press(Key::Text(words.into()));
    window.settle();
}

fn project(window: &Window, name: &str) -> ProjectId {
    window.rt.state.state.projects.values().find(|it| it.name == name).unwrap().id
}

#[test]
fn what_the_user_has_to_do_with_pull_requests_groups_them() {
    let mut window = listed();
    let texts = texts();
    // What needs the user comes first, and not a second time in the group it would be in otherwise.
    assert_eq!(titles(&window), [FLAKY, EXPORT, DARK, NODE]);
    assert_eq!(headings(&window), [texts.needs_you, texts.pulls_authored, texts.other_pulls]);
    // Another order is one of all of them, and the button says which.
    window.click("/pulls-by-0-trigger");
    window.settle();
    window.click_text(texts.sort_newest);
    window.settle();
    assert_eq!(titles(&window), [DARK, FLAKY, EXPORT, NODE]);
    assert_eq!(headings(&window), [] as [&str; 0]);
    let named = |it: &ElementInfo| it.path.contains("/pulls-by-0-trigger");
    assert!(window.rt.elements().iter().any(|it| named(it) && it.text.as_deref() == Some(texts.sort_newest)));
}

#[test]
fn a_line_says_why_it_needs_the_user_while_there_is_room() {
    let texts = texts();
    let ready = texts.ready_to_merge_into.replacen("{}", "main", 1);
    let reasons = |wide: f32| {
        let mut window = Window::sized((wide, 820.0), |app| *app = scene("harbor-pulls-page"));
        window.settle();
        let elements = window.rt.elements().into_iter();
        let reasons = elements.clone().filter(|it| it.path.ends_with("/reason"));
        let highs: Vec<_> = elements.filter(|it| it.path.ends_with("/first")).map(|it| it.rect[3]).collect();
        assert!(highs.iter().all(|it| *it <= 36.0), "a line stays one: {highs:?}");
        reasons.filter_map(|it| it.text).collect::<Vec<_>>()
    };
    assert_eq!(reasons(1280.0), [ready.as_str(), texts.waits_on_your_review]);
    assert_eq!(reasons(640.0), [] as [&str; 0], "the title goes before it");
}

#[test]
fn the_button_of_a_line_merges_with_a_second_press_and_moves_nothing() {
    let mut window = listed();
    let texts = texts();
    let button = |it: &ElementInfo| {
        it.path.ends_with("/need/do") && it.label.as_deref().is_some_and(|it| it.ends_with(" #41"))
    };
    let said = |window: &Window| {
        let elements = window.rt.elements();
        elements.iter().find(|it| button(it)).and_then(|it| it.label.as_ref().map(|it| it.to_string()))
    };
    let places = |window: &Window| -> Vec<_> {
        let parts = ["/first/title", "/waits", "/tail", "/author", "/age"];
        let elements = window.rt.elements().into_iter();
        elements.filter(|it| parts.iter().any(|end| it.path.ends_with(end))).map(|it| it.rect).collect()
    };
    let before = places(&window);
    assert_eq!(said(&window), Some(format!("{} #41", texts.merge)));
    window.press_on("merge", button);
    window.frame();
    assert_eq!(said(&window), Some(format!("{} #41", texts.merge_sure)));
    assert_eq!(places(&window), before);
    assert!(window.rt.state.pulls.viewing.is_none(), "the line itself was not pressed");
    let of = (project(&window, "harbor"), 41);
    assert!(!window.rt.state.pull_list.quick.merges(of));
    // The second half of a double click answers nothing.
    window.press_on("merge", button);
    window.frame();
    assert_eq!(said(&window), Some(format!("{} #41", texts.merge_sure)));
    // With no daemon nothing is merged, but it was asked for.
    window.rt.state.clock = || (scene("harbor-pulls-page").clock)() + crate::pulls::TWICE;
    window.press_on("merge", button);
    window.frame();
    assert_ne!(said(&window), Some(format!("{} #41", texts.merge_sure)));
    // The others lead to the pull request.
    window.press_on("review", |it| {
        it.path.ends_with("/need/do") && it.label.as_deref() == Some(&format!("{} #38", texts.review_it))
    });
    window.settle();
    assert_eq!(window.rt.state.pulls.viewing.map(|it| it.1), Some(38));
}

#[test]
fn filters_narrow_the_list_before_the_forge_answers() {
    let mut window = listed();
    let texts = texts();
    window.click("/pulls-by-filters-trigger");
    window.settle();
    window.click_text(texts.filter_by_part);
    window.settle();
    // The tab above the list is called the same.
    let part = |it: &ElementInfo| it.text.as_deref() == Some(texts.pulls_reviewing);
    window.press_on("the part", |it| part(it) && !it.path.contains("/pulls-part"));
    window.settle();
    assert_eq!(titles(&window), [EXPORT]);
    window.rt.update(|app, _| app.want_pulls(|it| it.part = Default::default()));
    window.rt.update(|app, _| app.want_pulls(|it| it.traits.labels = vec![vec!["api".into()]]));
    window.settle();
    assert_eq!(titles(&window), [NODE]);
    // A late answer to another question does not show.
    let id = project(&window, "harbor-api");
    window.rt.update(|app, _| {
        app.want_pulls(|it| it.state = State::Merged);
        app.want_pulls(|it| it.state = State::Open);
        let query = PullQuery { which: Some(PullWhich::Merged), ..app.asked_pulls()[0].1.query.clone() };
        let asked = PullsAsked { query, most: 50 };
        app.pulls_known(id, asked, Ok(PullsFound { pulls: Vec::new(), more: false }));
    });
    window.settle();
    assert_eq!(titles(&window), [NODE]);
}

#[test]
fn what_the_pointer_or_the_keyboard_rests_on_is_there_when_it_is_opened() {
    let mut window = listed();
    let (app, number) = (&window.rt.state, 17);
    let named = |it: &&ProjectId| app.known_pull(**it, number).is_some_and(|it| it.title == NODE);
    let project = *app.state.projects.keys().find(named).unwrap();
    let of = |number| crucible_proto::LinkKey { project, issue: false, number };
    let rest = |window: &mut Window, after: Time| {
        window.rt.update(|app, tx| {
            let now = (app.clock)();
            app.keep_ahead(now, tx);
            app.keep_ahead(now + after, tx);
        });
        window.rt.state.rested_on()
    };
    window.rt.update(|app, _| app.point_ahead(of(number), true));
    assert_eq!(rest(&mut window, 100), None, "it may only pass over");
    assert_eq!(rest(&mut window, 200), Some(of(number)));
    window.rt.update(|app, _| app.point_ahead(of(number), false));
    window.rt.update(|_, tx| tx.focus(crate::ahead::line(of(number)), true));
    window.settle();
    assert_eq!(rest(&mut window, 200), Some(of(number)));

    let said = |body: &str| Ok(PullDetail { body: body.into(), ..PullDetail::default() });
    window.rt.update(|app, _| {
        app.pull_detail_known(project, number, said("known ahead"));
        app.view_pull(project, number);
    });
    window.settle();
    assert!(window.shows("known ahead"));
    // Another one does not show it, and it is still there when the user comes back.
    window.rt.update(|app, _| app.view_pull(project, 999));
    window.settle();
    assert!(!window.shows("known ahead"));
    window.rt.update(|app, _| app.view_pull(project, number));
    window.settle();
    assert!(window.shows("known ahead"));

    window.rt.update(|app, _| {
        let issue = Some(Box::new(crucible_proto::Issue { number: 7, ..crucible_proto::Issue::default() }));
        let detail = IssueDetail { issue, body: "a known issue".into(), ..IssueDetail::default() };
        app.issue_detail_known(project, 7, Ok(detail));
        app.go_to_issue(project, 7);
    });
    window.settle();
    assert!(window.shows("a known issue"));
}

#[test]
fn a_search_shows_what_is_known_at_once_and_asks_when_the_user_stops_typing() {
    let mut window = listed();
    write(&mut window, "csv");
    assert_eq!(titles(&window), [EXPORT]);
    // What the forge finds in the texts comes to it.
    let asked = window.rt.state.asked_pulls();
    assert!(asked.iter().any(|it| it.1.query.words == "csv"));
    let id = project(&window, "harbor");
    let found = Pull {
        number: 7,
        title: "Quotes".into(),
        url: "https://github.harbor.test/harbor-notes/harbor/pull/7".into(),
        ..Pull::default()
    };
    window.rt.update(|app, _| {
        app.look_at_pulls();
        let (_, asked) = asked.into_iter().find(|it| it.0 == id && it.1.query.words == "csv").unwrap();
        app.pulls_known(id, asked, Ok(PullsFound { pulls: vec![found], more: false }));
    });
    window.settle();
    assert_eq!(titles(&window), [EXPORT, "Quotes"]);
    assert!(window.rt.elements().iter().any(|it| it.label.as_deref() == Some(texts().in_description)));
    window.press(Key::Escape);
    window.settle();
    assert_eq!(titles(&window).len(), 4);
    write(&mut window, "label:bug");
    assert_eq!(titles(&window), [FLAKY]);
    window.press(Key::Escape);
    write(&mut window, "#17");
    assert_eq!(titles(&window), [NODE]);
}

#[test]
fn the_page_opens_from_the_list_with_the_keyboard_in_its_search_and_leads_back() {
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    let before = window.rt.state.open;
    window.click("/ways/pulls");
    window.settle();
    assert!(window.rt.state.board == Some(Board::Pulls) && window.shows(texts().loading_pulls));
    window.press(Key::Text("notes".into()));
    window.settle();
    assert_eq!(window.rt.state.pull_list.wanted.words, "notes");
    window.click("/line/back");
    window.settle();
    assert!(window.rt.state.board.is_none() && window.rt.state.open == before);
    // It shows again what it showed before.
    window.click("/ways/pulls");
    window.settle();
    assert_eq!(window.rt.state.pull_list.search.text, "notes");
}

#[test]
fn a_long_list_takes_its_filters_and_the_search_into_the_row_above_it() {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("harbor-pulls-many"));
    window.settle();
    let above = |window: &Window, end: &str| window.rt.elements().iter().any(|it| it.path.ends_with(end));
    assert!(!above(&window, "/header/tools-above"));
    window.rt.wheel(700.0, 400.0, -400.0);
    window.settle();
    assert!(above(&window, "/header/tools-above") && above(&window, "/header/filters"));
    window.command('f');
    window.settle();
    window.press(Key::Text("csv".into()));
    window.settle();
    // The list is short now, so all goes back to its place, and the keyboard with it.
    assert!(!above(&window, "/header/tools-above"));
    window.press(Key::Text(" export".into()));
    window.settle();
    assert_eq!(window.rt.state.pull_list.search.text, "csv export");
}

#[test]
fn what_the_page_shows_is_kept_under_a_name() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = Window::sized((1280.0, 820.0), |app| {
        *app = scene("harbor-pulls-page");
        app.remember(folder.path()).unwrap();
        app.show_pulls();
    });
    window.settle();
    write(&mut window, "label:bug");
    window.click("/pull-views-trigger");
    window.settle();
    window.click_text(texts().save_view);
    window.settle();
    window.press(Key::Text("Bugs".into()));
    window.press(Key::Enter);
    window.settle();
    let wanted = |app: &App| app.pull_list.wanted.words.clone();
    assert!(window.shows("Bugs") && window.rt.state.pull_list.views.kept.len() == 1);

    // Something else is searched for, which the name says with a star.
    window.rt.update(|app, _| app.want_pulls(|it| it.words.clear()));
    window.settle();
    assert!(window.shows("Bugs") && window.shows("*"));
    window.click("/pull-views-trigger");
    window.settle();
    window.click("/view-Bugs");
    window.settle();
    assert!(wanted(&window.rt.state) == "label:bug" && !window.shows("*"));

    window.rt.update(|app, _| app.save());
    let mut later = App::new();
    later.remember(folder.path()).unwrap();
    assert_eq!(later.pull_list.views.kept[0].name, "Bugs");
    assert_eq!(wanted(&later), "label:bug");

    window.click("/pull-views-trigger");
    window.settle();
    window.click_text(texts().delete_view);
    window.settle();
    assert!(window.rt.state.pull_list.views.kept.is_empty() && !window.shows("Bugs"));
}

#[test]
fn a_link_to_a_pull_request_of_a_project_opens_it_here_if_the_user_likes_that() {
    let own = "https://github.harbor.test/harbor-notes/harbor/pull/41#issuecomment-1";
    let foreign = "https://github.harbor.test/someone/else/pull/41";
    let mut window = Window::new(|app| *app = scene("harbor"));
    window.settle();
    // No project comes from there, and not all of a repository is a pull request.
    for address in [foreign, "https://github.harbor.test/harbor-notes/harbor/actions"] {
        window.rt.update(|app, tx| app.follow_address(address.into(), tx));
        assert!(window.rt.state.board.is_none() && !window.rt.state.panel.open);
    }
    window.rt.update(|app, _| app.settings.opens_pulls = false);
    window.rt.update(|app, tx| app.follow_address(own.into(), tx));
    assert!(window.rt.state.board.is_none() && !window.rt.state.panel.open);
    window.rt.update(|app, _| app.settings.opens_pulls = true);
    window.rt.update(|app, tx| app.follow_address(own.into(), tx));
    window.settle();
    let id = project(&window, "harbor");
    // Beside the chat it came from, or on the page if there is none.
    assert_eq!(window.rt.state.panel.shown, Tab::Pull(id, 41));
    assert_eq!(window.rt.state.pulls.viewing, Some((id, 41)));
    window.rt.update(|app, tx| {
        app.new_thread(None);
        app.follow_address(own.into(), tx);
    });
    window.settle();
    assert!(window.rt.state.board == Some(Board::Pulls));
    assert_eq!(window.rt.state.pulls.viewing, Some((id, 41)));
}

#[test]
fn another_label_is_added_to_a_choice_between_two() {
    let mut window = listed();
    write(&mut window, "label:bug,docs");
    window.click("/pulls-by-filters-trigger");
    window.settle();
    window.click_text(texts().filter_by_labels);
    window.settle();
    window.click("/label-api");
    window.settle();
    let labels = |window: &Window| window.rt.state.pull_list.wanted.traits.labels.clone();
    assert_eq!(labels(&window), [vec!["bug", "docs"], vec!["api"]]);
    window.click("/label-bug");
    window.settle();
    assert_eq!(labels(&window), [vec!["docs"], vec!["api"]]);
}

#[test]
fn a_project_leads_to_its_own_pull_requests() {
    let mut window = Window::sized((1280.0, 820.0), |app| {
        *app = scene("harbor-pulls-page");
        let id = app.state.projects.values().find(|it| it.name == "harbor-api").unwrap().id;
        app.show_pulls_of(id);
    });
    window.settle();
    assert_eq!(titles(&window), [NODE]);
    // The count on the button says that something is filtered.
    let count =
        |it: &ElementInfo| it.path.contains("/pulls-by-filters-trigger/") && it.text.as_deref() == Some("1");
    assert!(window.rt.elements().iter().any(count));
    let known = |list: &PullList, id| list.waiting(id).map(<[Pull]>::len);
    let id = project(&window, "harbor-api");
    assert_eq!(known(&window.rt.state.pull_list, id), Some(1));
}

#[test]
fn shift_offers_what_can_be_done_with_a_pull_request_at_once() {
    let mut window = listed();
    let offered = |window: &Window, name: &str| {
        let all = window.rt.elements().into_iter();
        all.filter(|it| !it.exiting && it.path.ends_with(&format!("/deeds/{name}"))).count()
    };
    assert_eq!(offered(&window, "close"), 0);
    window.rt.update(|app, _| app.pull_list.quick.held = true);
    window.settle();
    // A draft is made ready before it can be merged.
    assert_eq!((offered(&window, "close"), offered(&window, "merge"), offered(&window, "ready")), (4, 3, 1));
    window.rt.update(|app, _| app.pull_list.quick.held = false);
    window.settle();
    assert_eq!(offered(&window, "close"), 0);
}

#[test]
fn a_name_and_a_number_are_completed_in_a_comment() {
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("harbor-pull-comment"));
    window.settle();
    let texts = texts();
    let project = window.rt.state.pulls.viewing.unwrap().0;
    let person = |login: &str| Person { login: login.into(), name: String::new() };
    let people = Suggested { people: vec![person("tomas"), person("mia")], ..Suggested::default() };
    window.rt.update(move |app, _| app.suggested(project, Suggest::People, "", Ok(people.clone())));
    window.click("/pull-comment-field");
    window.settle();
    window.press(Key::Text("Thanks @mi".into()));
    window.settle();
    assert!(window.shows("mia"));
    window.press(Key::Enter);
    window.settle();
    assert_eq!(window.rt.state.pulls.comment.text, "Thanks @mia ");
    assert!(window.rt.state.completes().is_none());
    // Escape closes the list, and not what it stands in.
    window.press(Key::Text("@t".into()));
    window.settle();
    assert!(window.rt.state.completes().is_some());
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.completes().is_none() && window.rt.state.pulls.composing);
    // A forge that does not know the sign offers nothing.
    let refused = Err(Reason::NotOffered.into());
    window.rt.update(move |app, _| app.suggested(project, Suggest::References('#'), "", refused.clone()));
    window.press(Key::Text(" #1".into()));
    window.settle();
    assert!(window.rt.state.completes().is_none() && !window.shows(texts.searching));
}

#[test]
fn dragging_from_the_button_of_a_line_closes_all_it_goes_over() {
    let mut window = listed();
    window.rt.update(|app, _| app.pull_list.quick.held = true);
    window.settle();
    let buttons = |window: &Window| {
        let all = window.rt.elements().into_iter();
        let mut all: Vec<_> =
            all.filter(|it| !it.exiting && it.path.ends_with("/deeds/close")).map(|it| it.rect).collect();
        all.sort_by(|a, b| a[1].total_cmp(&b[1]));
        all
    };
    let over = |window: &Window| window.rt.state.pull_list.quick.sweep.as_ref().map(|it| it.over.len());
    let [x, y, wide, high] = buttons(&window)[0];
    let (x, y) = (x + wide / 2.0, y + high / 2.0);
    let next = buttons(&window)[1][1] + high / 2.0;
    window.rt.pointer_move(x, y);
    window.rt.pointer_down(x, y);
    window.rt.pointer_move(x + 2.0, y);
    window.settle();
    assert_eq!(over(&window), None);
    // The pointer may leave the lines at the side.
    window.rt.pointer_move(x - 300.0, next);
    window.settle();
    assert_eq!(over(&window), Some(2));
    window.rt.pointer_move(x, y);
    window.settle();
    assert_eq!(over(&window), Some(1));
    window.rt.pointer_up(x, y);
    window.settle();
    assert_eq!(over(&window), None);
}

#[test]
fn how_many_lines_differ_says_what_they_are_for() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("harbor-pulls-lines"));
    window.settle();
    assert!(window.shows(texts.kind_tests) && window.shows(texts.kind_made));
    assert!(!window.shows(texts.kind_mocks), "none of them changed");
    let of = window.rt.state.pull_list.quick.pointed.unwrap().1;
    // What could not be read is asked for again.
    window.rt.update(|app, _| app.pull_kinds_known(of, None));
    window.settle();
    assert!(!window.shows(texts.kind_tests) && window.rt.state.pull_list.quick.kinds(of).is_none());
}

#[test]
fn the_checks_of_a_line_lead_to_their_page() {
    let texts = texts();
    let mut window = Window::sized((1280.0, 820.0), |app| *app = scene("harbor-pulls-checks"));
    window.settle();
    assert!(window.shows("typecheck") && !window.shows("unit tests"), "what is done is left out at first");
    window.click_text(texts.show_all);
    window.settle();
    assert!(window.shows("unit tests"));
    let of = window.rt.state.pull_list.quick.peek.as_ref().unwrap().of;
    window.click("/check-1/details");
    window.settle();
    let app = &window.rt.state;
    assert!(app.pull_list.quick.peek.is_none() && app.pulls.viewing == Some(of));
    assert_eq!(app.pulls.check.as_deref(), Some("build / linux"));
}

#[test]
fn a_group_folds_under_its_heading_and_stays_folded() {
    let mut window = listed();
    let texts = texts();
    let heading =
        |it: &ElementInfo| it.path.ends_with("/heading") && it.label.as_deref() == Some(texts.pulls_authored);
    window.press_on("the heading", heading);
    window.settle();
    assert_eq!(titles(&window), [FLAKY, EXPORT, NODE]);
    window.rt.update(|app, _| app.refresh_pulls());
    window.settle();
    assert_eq!(titles(&window), [FLAKY, EXPORT, NODE]);
    window.press_on("the heading", heading);
    window.settle();
    assert_eq!(titles(&window), [FLAKY, EXPORT, DARK, NODE]);
}

#[test]
fn a_line_says_more_the_more_room_there_is() {
    let shown = |wide: f32| {
        let mut window = Window::sized((wide, 820.0), |app| *app = scene("harbor-pulls-page"));
        window.settle();
        let elements = window.rt.elements();
        ["/first/number", "/tail/changes", "/tail/author", "/tail/age"]
            .map(|end| elements.iter().any(|it| it.path.ends_with(end)))
    };
    assert_eq!(shown(1280.0), [true; 4]);
    assert_eq!(shown(640.0), [false, false, false, true]);
}

#[test]
fn the_next_window_shows_the_pull_requests_and_issues_of_the_last_one_at_once() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = Window::sized((1280.0, 820.0), |app| {
        *app = scene("harbor-pulls-page");
        app.remember(folder.path()).unwrap();
    });
    window.settle();
    let id = project(&window, "harbor-api");
    let of = LinkKey { project: id, issue: false, number: 7 };
    window.rt.update(|app, _| {
        app.keep_pull_ahead(of, PullDetail { body: "Why".into(), ..PullDetail::default() }, 1);
        app.write_heard();
    });
    let mut later = App::new();
    later.remember(folder.path()).unwrap();
    let before = window.rt.state.pull_list.waiting(id).unwrap();
    assert!(!before.is_empty());
    assert_eq!(later.pull_list.waiting(id), Some(before));
    assert_eq!(later.ahead.pull(of).map(|it| it.body.as_str()), Some("Why"));
    // It is old, so it is asked for again.
    let at = later.pull_ahead(of).map(|it| it.0);
    assert!(!later.is_ahead(of, at));
}
