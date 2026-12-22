//! The guide through a pull request.

use super::*;
use crate::pulls::PullTab;

const TITLES: [&str; 3] =
    ["One file says which Node is used", "The image build takes the version as a number", "Docs follow"];

/// High enough for all of a stop.
fn shown(name: &str) -> Window {
    let mut window = Window::sized((1280.0, 1400.0), |app| *app = scene(name));
    window.settle();
    window
}

fn count(window: &Window, end: &str) -> usize {
    window.rt.elements().iter().filter(|it| !it.exiting && it.path.ends_with(end)).count()
}

fn address(window: &Window) -> String {
    window.rt.state.viewed_pull().expect("it is known").url.clone()
}

fn hear(window: &mut Window, now: GuideNow) {
    let url = address(window);
    window.rt.update(move |app, _| app.guide_known(url, now));
    window.settle();
}

fn running() -> GuideNow {
    GuideNow { guide: None, run: Some(GuideRun::Running { head: "1".into(), since: 1 }) }
}

fn written() -> Guide {
    scene("harbor-pull-guide").guide_now().and_then(|it| it.guide.clone()).expect("there is one")
}

#[test]
fn there_is_a_guide_only_for_those_who_want_one() {
    let texts = texts();
    let mut window = shown("harbor-pull");
    assert!(!window.shows(texts.pull_guide));
    window.rt.update(|app, _| {
        app.writing = Some(WritingNow::default());
        app.set_writing(|it| it.guides = true);
    });
    window.settle();
    window.click_text(texts.pull_guide);
    window.settle();
    assert_eq!(window.rt.state.pulls.tab, PullTab::Guide);
    window.rt.update(|app, _| app.set_writing(|it| it.guides = false));
    window.settle();
    assert!(!window.shows(texts.pull_guide) && window.rt.state.pulls.tab == PullTab::Summary);
}

#[test]
fn a_guide_is_read_stop_by_stop() {
    let texts = texts();
    let mut window = shown("harbor-pull-guide-large");
    assert!(window.shows(texts.weighs_contract) && window.shows("The options every caller passes"));
    assert_eq!((count(&window, "/excerpt-0/lines"), count(&window, "/excerpt-1/lines")), (1, 1));
    let read = |window: &Window| window.rt.state.tour();
    window.press(Key::Text("k".into()));
    window.settle();
    assert_eq!(read(&window).at, 0);
    window.press(Key::Text("j".into()));
    window.settle();
    window.click("/foot/on");
    window.settle();
    assert_eq!((read(&window).at, read(&window).seen.len()), (2, 2));
    // There is no stop after the last one.
    window.press(Key::Text("j".into()));
    assert_eq!(read(&window).at, 2);
    // A file that no excerpt is from opens where it is named.
    window.click("/file-0/head");
    window.settle();
    assert_eq!(count(&window, "/file-0/body"), 1);

    window.click("/foot/on");
    window.settle();
    assert!(
        read(&window).seen.len() == 3 && window.rt.state.pulls.composing && window.rt.state.pulls.reviews
    );
    assert!(window.shows(texts.finish_review));
}

#[test]
fn a_question_about_a_stop_goes_to_an_agent_with_what_the_guide_says_there() {
    let mut window = shown("harbor-pull-guide");
    window.click("/questions/list/question-0");
    window.settle();
    let app = &window.rt.state;
    let said = &app.draft().text;
    assert!(said.contains("stop 2 of 3") && said.contains(TITLES[1]), "{said}");
    assert!(said.contains("lines 11-13") && said.trim_end().ends_with("here?"), "{said}");
}

#[test]
fn an_old_guide_says_so_and_shows_its_lines_in_the_changes_as_they_are_now() {
    let texts = texts();
    let window = shown("harbor-pull-guide-old");
    assert!(window.shows(texts.guide_is_old) && window.shows(TITLES[1]));
    assert_eq!((count(&window, "/excerpt-0/lines/open"), count(&window, "/excerpt-0/lines/header")), (0, 1));
}

#[test]
fn what_is_around_an_excerpt_unfolds() {
    const LINE: &str = "import { run } from \"../run\";";
    let mut window = shown("harbor-pull-guide");
    let hidden = count(&window, "/body/words");
    assert!(hidden > 0 && !window.shows(LINE));
    window.click("/excerpt-0/lines/rows/changes/rows/df0.g0/body/words");
    window.settle();
    assert!(window.shows(LINE));
    // Another stop and back again, and it is folded and can be unfolded.
    window.rt.update(|app, _| {
        app.go_to_stop(0);
        app.go_to_stop(1);
    });
    window.settle();
    assert_eq!(count(&window, "/body/words"), hidden);
    // Without the file there is nothing that could be pressed.
    let mut without = Window::sized((1280.0, 1400.0), |app| {
        *app = scene("harbor-pull-guide");
        app.guides = Default::default();
        let url = app.viewed_pull().expect("it is known").url.clone();
        app.guide_known(url, GuideNow { guide: Some(written()), run: None });
        app.go_to_stop(1);
    });
    without.settle();
    assert!(count(&without, "/excerpt-0/lines/header") == 1 && count(&without, "/body/words") == 0);
}

#[test]
fn whoever_does_something_else_hears_that_a_guide_is_ready() {
    let texts = texts();
    let mut window = shown("harbor-pull-guide-none");
    hear(&mut window, running());
    assert!(window.shows(texts.guide_reading) && window.rt.state.is_guiding());
    window.rt.update(|app, _| app.show_pull_tab(PullTab::Summary));
    window.settle();
    hear(&mut window, GuideNow { guide: Some(written()), run: None });
    assert!(window.shows(texts.guide_ready));
    window.click_text(texts.open_guide);
    window.settle();
    assert!(window.rt.state.pulls.tab == PullTab::Guide && window.shows(TITLES[0]));
}

#[test]
fn whoever_looks_at_the_guide_is_not_told_about_it() {
    let texts = texts();
    let mut window = shown("harbor-pull-guide-none");
    hear(&mut window, running());
    hear(&mut window, GuideNow { guide: Some(written()), run: None });
    assert!(window.shows(TITLES[0]) && !window.shows(texts.guide_ready));
    // The daemon only knows of a run that it began itself.
    window.rt.update(|app, _| app.show_pull_tab(PullTab::Summary));
    hear(&mut window, GuideNow { run: running().run, guide: Some(written()) });
    hear(&mut window, GuideNow { guide: Some(written()), run: None });
    assert!(!window.shows(texts.guide_ready));
}
