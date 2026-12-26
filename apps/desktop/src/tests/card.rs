//! The pull request in the card with the details of a thread, and how much of the card is shown.

use crucible_proto::{Check, CheckState, Checks, PullDetail, PullState};

use super::*;
use crate::link::News;
use crate::pulls::PullTab;

pub fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| it.path.ends_with(end))
}

/// The pull request of the open thread as `change` makes it, with these checks.
fn with_checks(window: &mut Window, checks: &[(&str, CheckState)], change: impl Fn(&mut Pull)) {
    let count = |wanted: &[CheckState]| {
        u32::try_from(checks.iter().filter(|it| wanted.contains(&it.1)).count()).unwrap()
    };
    let mut pull = window.rt.state.shown_pull().unwrap().clone();
    (pull.state, pull.conflicts) = (PullState::Open, false);
    pull.checks = Checks {
        passed: count(&[CheckState::Passed]),
        failed: count(&[CheckState::Failed]),
        pending: count(&[CheckState::Pending]),
    };
    change(&mut pull);
    let named = |it: &(&str, CheckState)| Check { name: it.0.into(), state: it.1, url: None, exact: None };
    let detail = PullDetail { checks: checks.iter().map(named).collect(), ..PullDetail::default() };
    let number = pull.number;
    window.rt.update(move |app, _| {
        let (thread, project) = (app.open.unwrap(), app.project().unwrap());
        app.pulled(thread, Some(pull.clone()), false);
        app.hear(News::PullDetail(project, number, Ok(detail.clone())));
    });
    window.settle();
}

const MIXED: [(&str, CheckState); 3] =
    [("lint", CheckState::Passed), ("test", CheckState::Failed), ("build", CheckState::Pending)];

fn window(high: f32) -> Window {
    let mut window = Window::sized((1440.0, high), |app| {
        *app = scene("pull-request");
        app.language = rune::system_languages().into_iter().next();
    });
    window.settle();
    window
}

#[test]
fn what_failed_goes_into_the_field_of_the_thread() {
    let texts = texts();
    let mut window = window(900.0);
    let label = |window: &Window| {
        let elements = window.rt.elements();
        elements.iter().find(|it| it.path.ends_with("/state/next")).and_then(|it| it.label.clone()).unwrap()
    };
    with_checks(&mut window, &MIXED, |_| {});
    assert!(label(&window).starts_with(texts.fix_it));
    window.click("/state/next");
    window.settle();
    let written = window.rt.state.written_text().to_string();
    assert!(written.starts_with("Fix the actionable findings on PR #") && written.contains("checks failed"));
    assert!(written.contains("test") && !written.contains("lint"), "{written}");
    assert!(window.shows(texts.in_composer));

    // Conflicts come first, and there the checks say nothing.
    with_checks(&mut window, &MIXED, |pull| pull.conflicts = true);
    assert!(!there(&window, "/own-checks-trigger/checks"));
    assert!(label(&window).starts_with(texts.resolve));
    window.click("/state/next");
    window.settle();
    assert!(window.rt.state.written_text().contains("conflicts with its base branch"));
    // While they still run, there is nothing to do.
    with_checks(&mut window, &[("build", CheckState::Pending)], |_| {});
    assert!(there(&window, "/own-checks-trigger/checks") && !there(&window, "/state/next"));
}

#[test]
fn the_checks_are_listed_where_the_card_counts_them() {
    let texts = texts();
    let mut window = window(900.0);
    with_checks(&mut window, &MIXED, |_| {});
    window.click("/own-checks-trigger/checks");
    window.settle();
    assert!(window.shows(texts.some_checks_failed));
    assert!(window.shows("test") && window.shows("build") && !window.shows("lint"));
    window.click("/fold/more");
    window.settle();
    assert!(window.shows("lint"));
    window.click("/check-0/details");
    window.settle();
    let app = &window.rt.state;
    assert!(matches!(app.panel.shown, Tab::Pull(..)) && app.panel.open);
    assert_eq!((app.pulls.tab, app.pulls.check.as_deref()), (PullTab::Checks, Some("test")));
    assert!(!there(&window, "/fold/more"));
}

#[test]
fn a_low_window_leaves_out_of_the_card_what_matters_least() {
    const MIDDLE: f32 = 320.0;
    let block = |window: &Window, name: &str| there(window, &format!("/block-{name}"));
    let of = |high| {
        let mut window = Window::sized((1440.0, high), |app| *app = scene("info"));
        window.settle();
        window
    };
    let high = of(1400.0);
    assert!(["environment", "branch", "scripts", "servers", "lineage"].iter().all(|it| block(&high, it)));
    let middle = of(MIDDLE);
    assert!(block(&middle, "environment") && there(&middle, "/where/open/main"));
    assert!(!block(&middle, "servers") && !block(&middle, "lineage"));
    let low = of(240.0);
    assert!(!block(&low, "environment") && block(&low, "branch"));
    // There is no card at all in so little, but a menu.
    let mut least = of(200.0);
    assert!(!there(&least, "/info-side"));
    least.click("/info-menu-trigger");
    least.settle();
    assert!(block(&least, "branch"));

    // It is measured anew once there is room again.
    let mut window = of(MIDDLE);
    window.rt.set_viewport((1440.0, 1400.0), 1.0);
    window.settle();
    assert!(block(&window, "servers"));

    // The user may want all of it in any case.
    let mut window = of(MIDDLE);
    window.rt.update(|app, _| app.settings.face.extent = crate::info::face::Extent::Full);
    window.settle();
    assert!(block(&window, "servers") && block(&window, "lineage"));
}
