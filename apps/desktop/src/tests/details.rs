//! The card with what there is to know about a thread.

use rune::PointerPress;

use super::*;
use crate::commit::{Committing, Doing, Step};
use crucible_proto::{Reason, Touched, Underway};

#[test]
fn the_card_shows_what_was_chosen_and_goes_back_to_the_usual() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    let there = |window: &Window, part: &str| {
        window.rt.elements().iter().any(|it| it.path.ends_with(&format!("/sections/{part}")))
    };
    assert!(there(&window, "machine") && there(&window, "work") && there(&window, "meters"));
    window.rt.update(|app, _| app.details.choose(PointerPress { x: 1200.0, y: 100.0 }));
    window.settle();
    window.click("/group0/context");
    window.settle();
    // The menu stays open for more.
    assert!(!there(&window, "meters"));
    for part in ["environment", "openin"] {
        window.click(&format!("/group0/{part}"));
        window.settle();
    }
    assert!(!there(&window, "machine") && there(&window, "work"));
    window.click("/rows/usual");
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/rows/usual")));
    assert!(there(&window, "machine") && there(&window, "meters"));
    assert!(window.rt.state.settings.details.is_usual());
}

#[test]
fn the_card_is_made_to_measure() {
    let mut window = Window::sized((1440.0, 1700.0), |app| *app = scene("harbor"));
    let wide = |window: &Window| {
        window.rt.elements().iter().find(|it| it.path.ends_with("/info")).map(|it| it.rect[2])
    };
    let usual = wide(&window).unwrap();
    window.click_secondary("/block-branch");
    window.click("/rows/shape");
    window.settle();
    window.rt.update(|app, _| app.settings.face.width = crate::info::face::Width::Wide);
    window.settle();
    assert!(wide(&window).unwrap() > usual + 50.0);

    // The first cannot go further up, and the order here is that on the card.
    window.click("/content/rows/openin/arrows/up");
    window.settle();
    assert_eq!(blocks(&window)[..2], ["openin", "environment"]);
    window.click("/content/rows/openin/shown");
    window.settle();
    assert!(!blocks(&window).contains(&"openin".into()));

    // Not that of the width alone.
    window.press_on("the way back", |it| it.path.ends_with("/reset") && !it.path.contains("/rows/"));
    window.settle();
    assert_eq!(wide(&window), Some(usual));
    // The program is a sign at the end of the line of the place again.
    assert_eq!(blocks(&window)[..2], ["environment", "branch"]);
}

#[test]
fn an_own_program_is_offered_until_it_is_removed() {
    let mut app = scene("harbor");
    assert!(!app.add_program("  ", "wt -d ."));
    assert!(app.add_program(" Terminal ", "wt -d ."));
    // Another command for the same name.
    assert!(app.add_program("Terminal", "wt -w 0 -d ."));
    let own: Vec<_> =
        app.programs().into_iter().filter(|it| matches!(it, crate::info::face::Program::Own(_))).collect();
    assert_eq!(own.len(), 1);
    app.take_program(&own[0]);
    assert_eq!(app.usual_program(), own[0]);
    assert_eq!(app.kept().programs, app.details.programs);
    app.remove_program("Terminal");
    assert!(!app.programs().contains(&own[0]));
    assert_ne!(app.usual_program(), own[0]);

    // One of them always stays.
    let kinds: Vec<_> =
        app.editors.iter().map(|it| it.kind).chain([crate::files::EditorKind::Folder]).collect();
    kinds.into_iter().for_each(|it| app.show_program(it, false));
    assert_eq!(app.programs().len(), 1);
}

/// The blocks that the card shows, from top to bottom.
fn blocks(window: &Window) -> Vec<String> {
    let name = |it: &ElementInfo| Some(it.path.rsplit_once("/block-")?.1.to_owned());
    window.rt.elements().iter().filter_map(name).filter(|it| !it.contains('/')).collect()
}

#[test]
fn the_blocks_of_the_card_go_where_they_are_dragged() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    assert_eq!(blocks(&window)[..4], ["environment", "branch", "scripts", "context"]);
    let there = |window: &Window, end: &str| window.rt.elements().iter().any(|it| it.path.ends_with(end));
    window.drag_and("/move-branch", "/block-environment", 0.1, |window| {
        assert!(there(window, "/block-environment/goes-here"));
        assert_eq!(blocks(window)[0], "environment", "nothing moves before it is let go");
    });
    assert!(!there(&window, "/goes-here"));
    assert_eq!(blocks(&window)[..4], ["branch", "environment", "scripts", "context"]);
    // What stands at the end of its line went along, and it has a section of its own now.
    assert!(there(&window, "/block-branch/shown/about-branch/git/main"));
    assert!(there(&window, "/sections/work/block-branch") && there(&window, "/work-scripts/block-scripts"));

    // That is there again after a restart, and goes with the way back to the usual.
    let kept = window.rt.state.kept().details;
    assert_eq!(kept, window.rt.state.details.order);
    assert!(!kept.is_usual());
    window.click_secondary("/block-branch");
    window.click("/rows/usual");
    window.settle();
    assert_eq!(blocks(&window)[0], "environment");
}

#[test]
fn the_keyboard_moves_a_block_of_the_card() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.rt.update(|_, tx| tx.focus("move-environment", true));
    window.settle();
    // An arrow alone does nothing.
    window.press(Key::Down);
    window.press(Key::Enter);
    window.press(Key::Down);
    window.press(Key::Escape);
    window.settle();
    assert_eq!(blocks(&window)[..2], ["environment", "branch"]);
    window.press(Key::Text(" ".into()));
    window.press(Key::Down);
    window.press(Key::Down);
    window.press(Key::Up);
    window.press(Key::Enter);
    window.settle();
    assert_eq!(blocks(&window)[..3], ["branch", "environment", "scripts"]);
    // The focus went along.
    window.press(Key::Enter);
    window.press(Key::Up);
    window.press(Key::Enter);
    window.settle();
    assert!(window.rt.state.details.order.is_usual());
}

#[test]
fn the_settings_say_how_much_the_card_shows() {
    let mut window = Window::sized((1280.0, 2600.0), |app| {
        *app = scene("harbor");
        app.show_page(Page::Appearance);
    });
    let count = |shown: usize| {
        texts().details_shown.replacen("{}", &shown.to_string(), 1).replacen(
            "{}",
            &Detail::ALL.len().to_string(),
            1,
        )
    };
    window.settle();
    assert!(window.shows(&count(11)));
    window.click_text(&count(11));
    window.settle();
    window.click("/group0/usage");
    window.settle();
    assert!(window.shows(&count(10)) && !window.rt.state.settings.details.has(Detail::Usage));
    window.click("/rows/usual");
    window.settle();
    assert!(window.shows(&count(11)) && window.rt.state.has_usual_details());
}

#[test]
fn only_what_differs_from_the_usual_is_kept() {
    let mut settings = Settings::default();
    assert!(!serde_json::to_string(&settings).unwrap().contains("\"details\":"));
    settings.details.set(Detail::Tasks, true);
    settings.details.set(Detail::Branch, false);
    settings.details.set(Detail::Changes, true);
    let kept = serde_json::to_value(settings).unwrap();
    assert_eq!(kept["details"], serde_json::json!({ "branch": false, "tasks": true }));
    assert_eq!(serde_json::from_value::<Settings>(kept).unwrap().details, settings.details);
}

#[test]
fn the_card_is_there_while_a_new_thread_is_written() {
    let card = |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with("/info-side/info"));
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-new"));
    assert!(card(&window));
    window.rt.update(|app, _| app.toggle_info());
    window.settle();
    assert!(!card(&window));
    // That is not about the threads that are open already.
    let thread = *window.rt.state.state.threads.keys().next().unwrap();
    window.rt.update(|app, _| app.open(thread));
    window.settle();
    assert!(card(&window));
}

#[test]
fn the_menu_of_the_folder_goes_once_its_path_is_copied() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.click_secondary("/environment");
    window.click("/rows/copy");
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| it.path.ends_with("/rows/copy")));
}

#[test]
fn choosing_a_program_for_folders_opens_nothing() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("info"));
    window.click("/open-with-trigger");
    window.settle();
    window.click("/rows/code");
    window.settle();
    assert_eq!(window.rt.state.settings.editor, Some(EditorKind::Code));
    assert_eq!(window.rt.state.opens_in(), EditorKind::Code);
    // The one of the system is always there.
    window.rt.update(|app, _| app.editors.clear());
    assert_eq!(window.rt.state.opens_in(), EditorKind::Folder);
}

#[test]
fn a_folder_without_git_offers_to_begin_with_it() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("git-init"));
    window.settle();
    assert!(window.shows(texts().git_initialize));
    let project = window.rt.state.in_front().unwrap();
    window.rt.update(|app, tx| app.hear_in(News::Initialized(project, Ok((None, true))), tx));
    window.settle();
    assert!(!window.shows(texts().git_initialize));
    // Somebody else took it away again.
    window.rt.update(|app, tx| app.hear_in(News::Repository(project, None, false), tx));
    window.settle();
    assert!(window.shows(texts().git_initialize));
}

#[test]
fn what_a_hook_says_is_shown_while_it_runs() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("git-hook"));
    window.settle();
    let hook = texts().doing_hook.replacen("{}", "pre-commit", 1);
    assert!(window.shows(&hook) && !window.shows(texts().doing_commit));
    let thread = window.rt.state.open.unwrap();
    let way = Underway { writing: true, ..Underway::default() };
    window.rt.update(|app, tx| app.hear_in(News::Underway(thread, way), tx));
    window.settle();
    assert!(window.shows(texts().doing_message) && !window.shows(&hook));
    window.rt.update(|app, tx| app.hear_in(News::Underway(thread, Underway::default()), tx));
    window.settle();
    assert!(window.shows(texts().doing_commit));
}

#[test]
fn a_step_goes_on_until_the_pull_request_and_a_failed_one_keeps_what_was_written() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    let thread = window.rt.state.open.unwrap();
    let found = window.rt.state.leaving.as_ref().unwrap().found.clone();
    let made = Commit { id: "1234567890".into(), title: "Keep a queue".into(), credits_agent: false };
    window.rt.update(|app, _| {
        let leaving = app.leaving.as_mut().unwrap();
        leaving.doing = Some(Doing { step: Step::Commit, since: (app.clock)() });
        leaving.onward = Onward::Open;
    });
    window.settle();
    assert!(window.shows(texts().doing_commit));
    let committed = Outgoing { uncommitted: false, commits: vec![made.clone()], ..found.clone() };
    window.rt.update(|app, tx| app.hear_in(News::Committed(thread, Some(committed.clone())), tx));
    window.settle();
    assert!(window.shows(texts().doing_push));
    let pushed = Outgoing { commits: Vec::new(), beyond: vec![made.clone()], ..committed };
    window.rt.update(|app, tx| app.hear_in(News::Left(thread, Ok(Some(pushed))), tx));
    window.settle();
    let said = texts().did_push_commit.replacen("{}", "1234567", 1);
    let branch = found.branch.unwrap();
    assert!(window.shows(&said.replacen("{}", &format!("origin/{branch}"), 1)));
    assert!(window.shows("Keep a queue"));

    // One that fails leaves it at that, and what was written is there again.
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.rt.update(|app, _| {
        let leaving = app.leaving.as_mut().unwrap();
        leaving.doing = Some(Doing { step: Step::Commit, since: 0 });
        leaving.onward = Onward::Open;
        leaving.sent = Some(Committing { message: TextEdit::new("Mine"), ..Committing::default() });
    });
    let other = window.rt.state.open.unwrap();
    window.rt.update(|app, tx| app.hear_in(News::Left(other, Err(Reason::Unknown.into())), tx));
    assert_eq!(window.rt.state.leaving.as_ref().unwrap().onward, Onward::Stay);
    window.rt.update(App::start_commit);
    let leaving = window.rt.state.leaving.as_ref().unwrap();
    assert_eq!(leaving.commit.as_ref().unwrap().message.text, "Mine");
}

#[test]
fn what_goes_to_the_usual_branch_is_asked_about() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.rt.update(|app, _| app.leaving.as_mut().unwrap().found.onto = None);
    window.settle();
    window.click("/git/main");
    window.settle();
    assert!(window.shows(texts().commit_push_usual) && window.shows(texts().go_on_apart));
    window.click("/buttons/cancel");
    window.settle();
    assert_eq!(window.rt.state.leaving.as_ref().unwrap().asked, None);
    // Without a commit there is nothing to name a branch after.
    window.rt.update(|app, _| app.take_step(Act::Push(Onward::Stay)));
    window.settle();
    assert!(window.shows(texts().push_usual));
    let branch = window.rt.state.leaving.as_ref().unwrap().found.branch.clone().unwrap();
    assert!(window.shows(&texts().apart_without_commit.replacen("{}", &branch, 1)));
}

#[test]
fn the_list_of_tasks_says_only_the_current_one_until_it_is_unfolded() {
    let mut window = Window::sized((1440.0, 900.0), |app| {
        *app = scene("info");
        app.settings.details.set(Detail::Tasks, true);
    });
    let lines = |window: &Window| {
        window
            .rt
            .elements()
            .iter()
            .filter(|it| it.path.contains("/tasks/list/") && it.path.ends_with("/text"))
            .count()
    };
    assert_eq!(lines(&window), 1);
    window.click("/tasks/heading/fold");
    window.settle();
    assert_eq!(lines(&window), 4);
}

#[test]
fn a_computer_is_asked_how_busy_it_is_only_while_that_is_shown() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    let ask = |window: &mut Window, now| {
        window.rt.update(|app, tx| app.recall_load(now, tx));
        window.rt.state.details.load_at
    };
    let before = window.rt.state.details.load_at;
    assert_eq!(ask(&mut window, 1_000), before);
    window.rt.state.settings.details.set(Detail::MachineLoad, true);
    assert_eq!(ask(&mut window, 100_000), Some(100_000));
    assert_eq!(ask(&mut window, 104_000), Some(100_000));
    assert_eq!(ask(&mut window, 105_000), Some(105_000));
}

#[test]
fn a_failed_check_or_a_conflict_becomes_a_task_for_the_thread() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-failed"));
    window.settle();
    let label = |window: &Window| {
        let elements = window.rt.elements();
        let pill = elements.iter().find(|it| it.path.ends_with("/state/next"));
        pill.and_then(|it| it.label.clone()).unwrap_or_default()
    };
    assert!(label(&window).starts_with(texts().fix_it));
    window.click("/state/next");
    window.settle();
    let written = window.rt.state.written_text();
    assert!(
        written.starts_with("Fix the actionable findings on PR #17.") && written.contains("checks failed")
    );

    window.rt.update(|app, _| {
        app.rewrite(String::new());
        app.pull.as_mut().expect("a pull request").1.conflicts = true;
    });
    window.settle();
    assert!(label(&window).starts_with(texts().resolve));
    window.click("/state/next");
    window.settle();
    assert!(window.rt.state.written_text().contains("conflicts with its base branch"));

    // While checks run, there is nothing to do.
    window.rt.update(|app, _| {
        let pull = &mut app.pull.as_mut().expect("a pull request").1;
        (pull.conflicts, pull.checks.failed, pull.checks.pending) = (false, 0, 1);
    });
    window.settle();
    assert_eq!(label(&window), "");
}

#[test]
fn a_watched_pull_request_shows_an_eye() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-failed"));
    let eye = |window: &Window| window.rt.elements().iter().any(|it| it.path.ends_with("/state/watched"));
    window.settle();
    assert!(!eye(&window));
    window.rt.update(|app, _| {
        let open = app.open.expect("a thread");
        app.state.threads.get_mut(&open).expect("a thread").watching = Some(Default::default());
    });
    window.settle();
    assert!(eye(&window));
}

#[test]
fn a_computer_that_is_short_of_something_says_so_until_that_is_put_away() {
    use crate::strain::Until;
    let texts = texts();
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-strain"));
    window.settle();
    let has = |window: &Window, end: &str| window.rt.elements().iter().any(|it| it.path.ends_with(end));
    assert!(window.shows(texts.hide_warning) && window.shows(texts.until_over));
    // The card says which drive is full, and how much is left on both.
    let said =
        window.rt.elements().iter().find_map(|it| {
            it.path.ends_with("/disk").then(|| it.label.clone().unwrap_or_default().to_string())
        });
    let said = said.unwrap();
    assert!(said.contains("Windows (C:)") && said.contains("Archive (D:)"), "{said}");
    window.rt.update(|app, _| app.hide_strain(Until::Over));
    window.settle();
    assert!(!window.rt.state.strains.open && !has(&window, "/strain"));
    // It was over in between and is there again.
    window.rt.update(|app, _| {
        let load = app.machine.load.as_mut().unwrap();
        load.strain.since.values_mut().for_each(|it| *it += 1);
    });
    window.settle();
    assert!(has(&window, "/strain"));
    window.rt.update(|app, _| app.hide_strain(Until::Hour));
    window.settle();
    assert!(!has(&window, "/strain"));
    // An hour later it is back, and with the connection the warning goes.
    window.rt.state.clock = || (scene("harbor-strain").clock)() + 61 * 60_000;
    assert_eq!(window.rt.state.strained().len(), 1);
    window.rt.state.connection = crate::app::Connection::Lost;
    assert!(window.rt.state.strained().is_empty());
}

#[test]
fn the_context_says_exactly_how_full_it_is_and_when_it_is_compacted() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    let said = window.rt.elements().iter().find_map(|it| {
        it.path.ends_with("/context").then(|| it.label.clone()).flatten().map(|it| it.to_string())
    });
    let said = said.unwrap();
    let texts = texts();
    let of = texts.tokens_of.replacen("{}", &texts.grouped(48_000), 1);
    assert!(said.contains(&of.replacen("{}", &texts.grouped(200_000), 1)), "{said}");
    assert!(said.contains(&texts.compacts_at.replacen("{}", &texts.grouped(167_000), 1)), "{said}");
}

#[test]
fn what_git_does_stands_at_the_end_of_the_branch_until_it_does_it() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    let there = |window: &Window, end: &str| {
        window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
    };
    let named = |window: &Window, end: &str| {
        let it = window.rt.elements().into_iter().find(|it| it.path.ends_with(end));
        it.and_then(|it| it.label).map(|it| it.to_string()).unwrap_or_default()
    };
    assert_eq!(named(&window, "/about-branch/git/main"), texts().commit_push_pull);
    let program = window.rt.state.opens_in().name(texts());
    assert_eq!(named(&window, "/where/open/main"), texts().open_with.replacen("{}", program, 1));
    window.click("/git-actions-trigger");
    window.settle();
    assert!(window.shows(texts().commit));
    window.press(Key::Escape);
    window.rt.update(|app, _| {
        app.leaving.as_mut().unwrap().doing = Some(Doing { step: Step::Push, since: (app.clock)() });
    });
    window.settle();
    assert!(window.shows(texts().doing_push) && !there(&window, "/about-branch/git/main"));

    // Apart from the branch it has a line of its own.
    window.rt.update(|app, _| {
        app.leaving.as_mut().unwrap().doing = None;
        app.settings.details.set(Detail::Branch, false);
    });
    window.settle();
    assert!(window.shows(texts().commit_push_pull) && there(&window, "/block-git/shown/git/main"));
}

#[test]
fn the_dots_of_a_thread_that_works_move() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-details"));
    window.settle();
    let elements = window.rt.elements();
    let signs = elements.iter().filter(|it| it.path.ends_with("/state/glyph"));
    let moves = |sign: &str| {
        elements.iter().any(|it| it.loop_phase.is_some() && it.path.starts_with(&format!("{sign}/")))
    };
    let (moving, still): (Vec<_>, Vec<_>) = signs.partition(|it| moves(&it.path));
    // One thread works there. The signs of the others stay as they are.
    assert_eq!(moving.len(), 1);
    assert!(!still.is_empty());
}

#[test]
fn the_card_says_what_is_left_and_sums_up_the_conversation() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-details"));
    window.settle();
    let label = |window: &Window, end: &str| {
        let it = window.rt.elements().into_iter().find(|it| it.path.ends_with(end));
        it.and_then(|it| it.label).map(|it| it.to_string())
    };
    assert!(label(&window, "/five_hour").unwrap().contains("62"));
    // Used up faster than its time goes by.
    let week = label(&window, "/seven_day").unwrap();
    assert!(week.contains("39") && week.contains(texts().ahead_of_pace), "{week}");
    assert_eq!(label(&window, "/about-context/compact").as_deref(), Some(texts().slash_compact));

    // While its agent works that has to wait.
    let waits = |window: &Window| {
        let elements = window.rt.elements();
        elements.iter().find(|it| it.path.ends_with("/about-context/compact")).unwrap().disabled
    };
    assert!(!waits(&window));
    window.rt.update(|app, _| {
        let open = app.open.unwrap();
        app.state.turns.get_mut(&open).unwrap().state = TurnState::Running;
    });
    window.settle();
    assert!(waits(&window));

    // Where nothing is known, nothing is said.
    window.rt.update(|app, _| {
        app.accounts.iter_mut().for_each(|it| it.limits.clear());
    });
    window.settle();
    assert!(!window.rt.elements().iter().any(|it| !it.exiting && it.path.contains("/block-usage")));
}

#[test]
fn files_that_were_left_out_of_a_refused_commit_stay_out_while_the_list_loads() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.rt.update(|app, tx| {
        let leaving = app.leaving.as_mut().unwrap();
        leaving.doing = Some(Doing { step: Step::Commit, since: 0 });
        let without = ["secret.env".to_owned()].into();
        leaving.sent = Some(Committing { without, ..Committing::default() });
        app.hear_in(News::Left(app.open.unwrap(), Err(Reason::Unknown.into())), tx);
        app.start_commit(tx);
    });
    window.settle();
    let can = |window: &Window, end: &str| {
        window.rt.elements().iter().any(|it| it.path.ends_with(end) && !it.disabled)
    };
    // Until it is known which files there are, all of them would go.
    assert!(!can(&window, "/buttons/act") && !can(&window, "/buttons/apart"));
    let files = ["secret.env", "a.rs"].map(|path| Touched { path: path.into(), lines: None });
    window.rt.update(|app, _| app.uncommitted_known(app.open.unwrap(), Ok(files.to_vec())));
    window.settle();
    assert!(can(&window, "/buttons/act"));
}
