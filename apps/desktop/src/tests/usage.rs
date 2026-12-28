//! The page of the usage: what is counted, for whom, and where its lines lead.

use std::path::PathBuf;
use std::sync::Arc;

use crucible_agent::Provider;
use crucible_agent::scripted::Scripted;
use crucible_client::Profile;
use crucible_proto::{Limit, ProjectId, Reason, SpentTurn, Using};
use rune::Key;

use super::{Window, scene, texts, with_agent, with_daemon};
use crate::app::App;
use crate::link::News;
use crate::others::Thing;
use crate::overview;
use crate::settings::{Language, Page};
use crate::usage::{Cause, Measure, Period};

/// How many lines the table has below its head.
fn rows(window: &Window) -> usize {
    let elements = window.rt.elements();
    let row = |path: &str| path.rsplit('/').next().is_some_and(|it| it.starts_with("cause-"));
    elements.iter().filter(|it| !it.exiting && it.path.contains("/breakdown/table/") && row(&it.path)).count()
}

fn there(window: &Window, end: &str) -> bool {
    window.rt.elements().iter().any(|it| !it.exiting && it.path.ends_with(end))
}

fn tall(name: &'static str) -> Window {
    let mut window = Window::sized((1280.0, 2400.0), |app| *app = scene(name));
    window.settle();
    window
}

#[test]
fn a_model_without_a_price_is_said_to_have_none() {
    let mut window = Window::sized((1280.0, 2400.0), |app| {
        *app = scene("usage");
        let (_, turns) = app.spending.here.known.as_mut().unwrap();
        turns.iter_mut().for_each(|it| it.cost = None);
    });
    window.settle();
    assert!(window.shows(texts().price_unknown));
    assert!(there(&window, "/stats/costs/unpriced"), "the sum says what it leaves out");
}

#[test]
fn an_agent_without_a_price_has_no_share_of_the_cost() {
    let window = tall("harbor-usage-cost");
    let label = |of: &str| {
        let elements = window.rt.elements();
        let line =
            elements.iter().find(|it| it.path.contains(&format!("/agent-{of}/")) && it.label.is_some());
        line.and_then(|it| it.label.clone()).unwrap_or_else(|| panic!("no line of {of}"))
    };
    assert!(label("codex").contains(texts().price_unknown) && !label("codex").contains('%'));
    assert!(label("claude").contains('%'), "{}", label("claude"));
}

#[test]
fn a_line_that_leads_somewhere_says_what_it_used() {
    // The window takes the language of the system, so the test says which one it compares.
    for (language, tokens) in [(Language::German, " Mio."), (Language::English, "M")] {
        let mut window = Window::sized((1280.0, 2400.0), |app| {
            *app = scene("usage-threads");
            app.settings.language = language;
        });
        window.settle();
        let elements = window.rt.elements();
        let rows = elements.iter().filter(|it| it.role == "button" && it.path.contains("/cause-"));
        let said: Vec<_> = rows.filter_map(|it| it.label.clone()).collect();
        assert!(said.len() > 3, "{said:?}");
        // The name first, as it stands there, then what it cost, its share and its tokens.
        assert!(said.iter().all(|it| it.split(", ").count() >= 4), "{said:?}");
        assert!(said[0].starts_with("Sidebar cannot be moved, "), "{said:?}");
        assert!(said[0].ends_with(tokens), "{said:?}");
    }
}

#[test]
fn usage_is_told_apart_by_model_and_by_time() {
    let mut window = tall("usage");
    let texts = texts();
    assert!(window.shows("Claude Code") && window.shows("Codex"));
    let models = rows(&window);
    assert!(models >= 3);
    window.click("/split/split-1");
    window.settle();
    assert_eq!((window.rt.state.spending.cause, rows(&window)), (Cause::Time, 0));
    let days = |window: &Window| {
        let elements = window.rt.elements();
        elements.iter().filter(|it| !it.exiting && it.path.ends_with("/when")).count()
    };
    assert!(days(&window) > 20, "a line for each day something happened");
    window.click("/usage-period-trigger/period");
    window.settle();
    window.press_on("the last day", |it| it.role.starts_with("menuitem") && it.path.ends_with("/0"));
    window.settle();
    assert_eq!(window.rt.state.spending.shown.period, Period::Day);
    assert!(window.shows(texts.hour) && days(&window) <= 25);
    window.click("/stats/tokens");
    window.settle();
    assert_eq!(window.rt.state.spending.shown.measure, Measure::Tokens);
}

#[test]
fn an_agent_opens_what_its_use_is_made_of() {
    let mut window = tall("usage");
    let texts = texts();
    assert!(!window.shows(texts.cost_by_type));
    window.click("/agent-claude/line/who/name");
    window.settle();
    assert!(window.shows(texts.cost_by_type) && window.shows(texts.tokens_by_type));
    // Only one is open, and all of them have a line together.
    window.click("/every/line/who/name");
    window.settle();
    assert!(there(&window, "/every/parts") && !there(&window, "/agent-claude/parts"));
    window.click("/every/line/who/name");
    window.settle();
    assert!(!window.shows(texts.cost_by_type));
}

#[test]
fn an_agent_shows_the_window_that_runs_out_first_and_opens_the_others() {
    let mut window = tall("limits");
    let texts = texts();
    let opus = format!("{} · Opus", texts.limit_week);
    // Whichever of the session and the week runs out first, the other is in sight as well.
    assert!(window.shows(texts.limit_five_hours) && window.shows(texts.limit_week));
    // What only some models have to keep to stops no others.
    assert!(!window.shows(&opus));
    window.click("/limits-claude/meter/who/about");
    window.settle();
    assert!(window.shows(&opus) && there(&window, "/limits-claude/others/window-1"));
    window.click("/limits-claude/meter/who/about");
    window.settle();
    assert!(!window.shows(&opus));
}

#[test]
fn the_session_is_in_sight_beside_a_week_that_runs_out_first() {
    let mut window = tall("harbor-usage-limits");
    let texts = texts();
    // 39 % of the week and 62 % of the session.
    assert!(
        window.shows(&format!("39{}", texts.percent)) && there(&window, "/limits-claude/others/window-0")
    );
    let session = format!("62{}", texts.percent);
    assert!(window.shows(texts.limit_five_hours) && window.shows(&session));
    // Everything is there, so there is nothing to open.
    window.click("/limits-claude/meter/who/about");
    window.settle();
    assert_eq!(window.rt.state.spending.windows, None);
}

#[test]
fn another_window_stays_below_the_first_once_it_is_chosen() {
    let mut window = tall("limits");
    let texts = texts();
    let opus = format!("{} · Opus", texts.limit_week);
    window.click_secondary("/limits-claude/meter");
    window.settle();
    assert!(window.shows(texts.also_show));
    let choice = |it: &rune::ElementInfo| {
        it.role.starts_with("menuitem") && it.label.as_deref().or(it.text.as_deref()) == Some(&*opus)
    };
    window.press_on("the window", choice);
    window.press(Key::Escape);
    window.settle();
    assert!(!window.shows(texts.also_show) && window.shows(&opus));
    assert_eq!(window.rt.state.spending.windows, None);
    // It is kept for the next time, and goes the same way.
    let kept = serde_json::to_string(&window.rt.state.spending.shown).unwrap();
    assert!(kept.contains("claude:seven_day_opus"), "{kept}");
    window.click_secondary("/limits-claude/meter");
    window.settle();
    window.press_on("the window", choice);
    window.press(Key::Escape);
    window.settle();
    assert!(!window.shows(&opus));
}

#[test]
fn the_card_at_a_limit_says_all_of_its_account() {
    let mut window = tall("limits");
    let texts = texts();
    window.rt.update(|app, _| {
        let claude = app.accounts.iter_mut().find(|it| it.id == "claude").unwrap();
        claude.plan = Some("Max".into());
    });
    let [x, y, wide, high] =
        window.rect("the bar", |it| it.path.contains("/limits-claude/") && it.path.ends_with("/bar-0"));
    window.rt.pointer_move(x + wide / 2.0, y + high / 2.0);
    window.settle();
    let said: Vec<_> =
        window.rt.elements().into_iter().filter(|it| !it.exiting && it.path.contains("/windows/")).collect();
    let lines = |end: &str| said.iter().filter(|it| it.path.ends_with(end)).count();
    assert_eq!((lines("/window-0"), lines("/window-1"), lines("/window-2"), lines("/even")), (1, 1, 1, 1));
    assert!(window.shows("Max") && window.shows(texts.this_machine) && window.shows(texts.even_pace));
}

#[test]
fn a_day_of_the_chart_says_what_it_cost_and_what_for() {
    let mut window = tall("usage");
    let texts = texts();
    let [x, y, wide, high] =
        window.rect("the chart", |it| it.path.ends_with("/plot") && it.path.contains("/chart/"));
    window.rt.pointer_move(x + wide - 2.0, y + high / 2.0);
    window.settle();
    let told = |window: &Window, end: &str| {
        window
            .rt
            .elements()
            .iter()
            .any(|it| !it.exiting && it.path.contains("/told/") && it.path.contains(end))
    };
    assert!(
        ["/head/total", "/agents/of-", "/kinds/kind-", "/models/model-0"].iter().all(|it| told(&window, it))
    );
    assert!(window.shows(texts.tokens_input));
    // Beside the pointer, within the window, and no lower than the chart.
    let [left, top, own, tall] = window.rect("the card", |it| it.path.ends_with("/told"));
    assert!(left + own <= x + wide && top >= 8.0 && top + tall <= y + high + 1.0, "{left} {top} {tall}");
    // The same whichever measure the curves show.
    window.click("/stats/tokens");
    window.rt.pointer_move(x + 2.0, y + high / 2.0);
    window.settle();
    assert!(told(&window, "/head/total"));
}

#[test]
fn the_card_at_the_chart_never_lags_behind_what_it_says() {
    let mut window = tall("harbor-usage-cost");
    // Days with nothing, and with one or several models, make it higher and lower.
    window.rt.update(|app, _| {
        let uses = &mut app.spending.here.elsewhere.as_mut().unwrap().uses;
        let first = uses[0].at;
        uses.retain(|it| (it.at - first) / 86_400_000 % 3 != 1 || it.account == "codex");
        uses.retain(|it| (it.at - first) / 86_400_000 % 4 != 2);
    });
    window.settle();
    let [x, y, wide, high] =
        window.rect("the chart", |it| it.path.ends_with("/plot") && it.path.contains("/chart/"));
    let mut heights = std::collections::BTreeSet::new();
    for step in [0, 9, 3, 22, 5, 6, 7, 8, 28, 14, 2, 1, 10, 11, 12, 13, 25, 26] {
        window.rt.pointer_move(x + wide * step as f32 / 29.0, y + high / 2.0);
        for frame in 0..3 {
            window.rt.frame(1.0 / 60.0);
            let elements = window.rt.elements();
            let card = elements.iter().find(|it| !it.exiting && it.path.ends_with("/told"));
            let Some([left, top, own, tall]) = card.map(|it| it.rect) else { panic!("no card at {step}") };
            heights.insert(tall as i32);
            for it in elements.iter().filter(|it| it.path.contains("/told/")) {
                let [a, b, w, h] = it.rect;
                assert!(
                    a >= left - 0.5
                        && b >= top - 0.5
                        && a + w <= left + own + 0.5
                        && b + h <= top + tall + 0.5,
                    "day {step}, frame {frame}: {} {:?} is outside {:?}, exiting: {}",
                    it.path,
                    it.rect,
                    [left, top, own, tall],
                    it.exiting
                );
            }
        }
    }
    assert!(heights.len() > 2, "{heights:?}");
}

#[test]
fn what_speed_cost_is_told_where_answers_came_faster() {
    let texts = texts();
    let mut window = tall("usage");
    window.click("/every/line/who/name");
    window.settle();
    let shown = |window: &Window| window.shows(texts.cost_by_speed) && window.shows(texts.speed_premium);
    assert!(shown(&window) && window.shows(texts.extra_fast) && !window.shows(texts.extra_ultrafast));
    let mut window = Window::sized((1280.0, 2400.0), |app| {
        *app = scene("usage");
        let (_, turns) = app.spending.here.known.as_mut().unwrap();
        turns.iter_mut().for_each(|it| it.speeds = None);
        app.spending.agent = Some("claude".into());
    });
    window.settle();
    assert!(window.shows(texts.cost_by_type) && !shown(&window));
}

#[test]
fn plain_letters_lead_through_the_page_and_stop_below_what_covers_it() {
    let mut window = Window::sized((1280.0, 620.0), |app| *app = scene("limits"));
    window.settle();
    let measure = |window: &Window| window.rt.state.spending.shown.measure;
    let above = |window: &Window| window.rect("the limits", |it| it.path.ends_with("/content/limits"))[1];
    let top = above(&window);
    for (key, to) in [("t", Measure::Tokens), ("c", Measure::Cost)] {
        window.press(Key::Text(key.into()));
        window.settle();
        assert_eq!(measure(&window), to);
    }
    window.press(Key::Text("l".into()));
    window.settle();
    // They may be higher than the window, and begin right below its bar then.
    assert!((0.0..=8.0).contains(&(top - above(&window))), "the limits are in sight");
    // A model in a window of its own covers the page.
    window.click("/breakdown/table/cause-0");
    window.settle();
    assert!(window.shows(texts().cache_hit));
    window.press(Key::Text("t".into()));
    window.settle();
    assert_eq!(measure(&window), Measure::Cost);
    window.press(Key::Escape);
    window.settle();
    assert!(window.rt.state.spending.open.is_none() && window.rt.state.page == Some(Page::Usage));
}

#[test]
fn the_same_account_on_another_computer_has_limits_of_its_own() {
    let mut app = scene("used-up");
    let (open, account) = (app.open.unwrap(), app.account().unwrap().id.clone());
    assert!(app.used_up(&account));
    crate::demo::joined::joined(&mut app);
    let server = app.others.all[0].address.clone();
    app.others.homes.put(Thing::Thread(open), &server);
    assert!(app.accounts_here().iter().any(|it| it.id == account));
    assert!(!app.used_up(&account) && app.used_up_at(None, &account));
    // The settings are about this computer.
    app.page = Some(Page::Threads);
    assert!(app.used_up(&account));
}

#[test]
fn a_provider_that_is_left_out_is_not_counted_and_stays_so() {
    let folder = tempfile::tempdir().unwrap();
    let mut window = Window::sized((1280.0, 2400.0), |app| {
        *app = scene("usage");
        app.remember(folder.path()).unwrap();
    });
    window.settle();
    let codex = |window: &Window| there(window, "/agents/agent-codex");
    assert!(codex(&window));
    window.click("/agents");
    window.settle();
    window.press_on("the agent in the menu", |it| {
        it.path.ends_with("/agent-codex") && it.role.starts_with("menuitem")
    });
    window.settle();
    assert!(!codex(&window) && window.rt.state.spending.shown.hidden.contains("codex"));
    window.rt.update(|app, _| app.save());
    let mut next = App::new();
    next.remember(folder.path()).unwrap();
    assert_eq!(next.spending.shown, window.rt.state.spending.shown);
}

#[test]
fn a_thread_and_a_project_are_gone_to_from_what_they_used() {
    let mut window = tall("usage-threads");
    assert!(rows(&window) > 3);
    window.click("/breakdown/table/cause-0");
    window.settle();
    let app = &window.rt.state;
    assert!(app.page.is_none() && app.open.is_some());

    let mut window = Window::sized((1280.0, 620.0), |app| {
        *app = scene("usage");
        app.settings.rail = false;
        // Many projects, and those that used something stand last, below what the list shows.
        let known: Vec<ProjectId> = overview::projects(app).iter().map(|it| it.id).collect();
        let one = app.state.projects[&known[0]].clone();
        let mut order = Vec::new();
        for number in 0..24 {
            let id = ProjectId::new();
            let name = format!("project {number}");
            app.state.projects.insert(id, crucible_proto::Project { id, name, ..one.clone() });
            order.push(id);
        }
        order.extend(known);
        app.list.projects = order;
        app.list.order = overview::Order::Own;
        app.spending.cause = Cause::Project;
    });
    window.settle();
    window.rt.update(|_, tx| tx.scroll_into_view("cause-0"));
    window.settle();
    window.click("/breakdown/table/cause-0");
    window.settle();
    let chosen = window.rt.state.in_front().expect("the row led to its project");
    let place = overview::projects(&window.rt.state).iter().position(|it| it.id == chosen);
    assert!(place.is_some_and(|it| it >= 24), "{place:?}");
    let room = window.rect("projects", |it| it.path.ends_with("/column/full/threads"));
    let tile = window.rect("heading", |it| it.path.ends_with(&format!("/{chosen}/heading")));
    assert!(tile[1] >= room[1] && tile[1] + tile[3] <= room[1] + room[3], "{tile:?} in {room:?}");
}

#[test]
fn usage_counts_a_turn_towards_the_model_it_was_asked_with() {
    let mut window = tall("usage");
    let before = rows(&window);
    // One turn was asked with a model that no thread has now.
    let set = |window: &mut Window, using: Option<Using>| {
        window.rt.update(|app, _| {
            app.spending.here.known.as_mut().unwrap().1.last_mut().unwrap().using = using;
        });
        window.settle();
    };
    set(&mut window, Some(Using { model: Some("another".to_owned()), effort: None, speed: None }));
    assert_eq!(rows(&window), before + 1);
    // One from before its model was kept goes with its thread.
    set(&mut window, None);
    assert_eq!(rows(&window), before);
    // The same goes for how hard it was asked to think.
    window.rt.update(|app, _| app.spending.cause = Cause::Effort);
    window.settle();
    let before = rows(&window);
    set(&mut window, Some(Using { model: None, effort: Some("unheard".to_owned()), speed: None }));
    assert_eq!(rows(&window), before + 1);
    assert!(window.shows("unheard"));
}

#[test]
fn the_choices_of_the_usage_stay_whole_and_apart_in_every_window() {
    for width in [1700.0, 1280.0, 960.0, 720.0] {
        let mut window = Window::sized((width, 2400.0), |app| {
            *app = scene("usage");
            app.settings.language = Language::German;
        });
        window.settle();
        let ends = ["name", "computers", "agents", "period", "again", "close"];
        let mut parts: Vec<[f32; 4]> = window
            .rt
            .elements()
            .iter()
            .filter(|it| !it.exiting && it.path.contains("/settings/bar/"))
            .filter(|it| ends.contains(&it.path.rsplit('/').next().unwrap_or_default()))
            .map(|it| it.rect)
            .collect();
        parts.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert!(parts.len() >= 6, "{width}: {parts:?}");
        assert!(parts.windows(2).all(|it| it[1][0] >= it[0][0] + it[0][2]), "{width}: {parts:?}");
        assert!(parts.iter().all(|it| it[0] >= 0.0 && it[0] + it[2] <= width), "{width}: {parts:?}");
    }
}

#[test]
fn usage_without_any_says_so() {
    let window = tall("usage-empty");
    assert!(window.shows(texts().no_activity));
}

#[test]
fn what_a_thread_used_is_asked_from_the_daemon() {
    with_daemon(|profile| {
        let folder = tempfile::tempdir().unwrap();
        let mut window = Window::in_project(profile, folder.path());
        window.new_thread();
        window.send("say one two three");
        window
            .until(|app| app.open.is_some_and(|it| app.state.turns.contains_key(&it)) && !app.chat.working());
        let thread = window.rt.state.open.unwrap();
        window.click("/ways/usage");
        window.until(|app| app.spending.here.known.as_ref().is_some_and(|it| !it.1.is_empty()));
        assert_eq!(window.rt.state.page, Some(Page::Usage));
        let (_, turns) = window.rt.state.spending.here.known.clone().unwrap();
        assert!(turns.iter().all(|it| it.thread == thread && it.input > 0));
        window.settle();
        // The scripted agent names no price, and the page does not make one up.
        assert!(there(&window, "/stats/costs/unpriced"));
    });
}

#[test]
fn the_usage_shows_the_limits_a_subscription_reported_last() {
    let mut window = tall("limits");
    let texts = texts();
    let percent = |it: u8| format!("{it}{}", texts.percent);
    assert!(window.shows(texts.limit_five_hours) && window.shows(&percent(16)) && window.shows(&percent(54)));
    window.click("/limits-claude/meter/who/about");
    window.settle();
    assert!(window.shows(&format!("{} · Opus", texts.limit_week)));
    // The same the other way round.
    window.rt.update(|app, _| app.settings.shows_used = true);
    window.settle();
    assert!(window.shows(texts.limits_used) && window.shows(&percent(84)) && window.shows(&percent(46)));
    assert!(!window.shows(&percent(16)) && !window.shows(texts.limits_left));
    window.rt.update(|app, _| app.settings.shows_used = false);
    // Long after, the windows have started over, and what was reported then is not shown as now.
    window.rt.update(|app, _| app.clock = || 1_800_691_200_000);
    window.settle();
    assert!(window.shows(&percent(100)) && !window.shows(&percent(16)));
    // Where no agent reported any, the page says so.
    window.rt.update(|app, _| {
        let turns = &mut app.spending.here.known.as_mut().unwrap().1;
        turns.iter_mut().for_each(|it| it.limits.clear());
        app.accounts.iter_mut().for_each(|it| it.limits.clear());
    });
    window.settle();
    assert!(window.shows(texts.limits_unknown) && !window.shows(texts.limit_five_hours));
}

#[test]
fn a_reset_credit_is_used_only_after_a_yes() {
    use crucible_proto::LimitReset;
    let texts = texts();
    let mut window = tall("limits");
    let labels = |window: &Window| -> Vec<String> {
        window.rt.elements().iter().filter_map(|it| it.label.clone()).collect()
    };
    let banked = (texts.reset_credits)(2);
    assert!(labels(&window).iter().any(|it| it.ends_with(&banked)), "the bar says it as well");
    window.click("/credits-0/banked/use");
    window.settle();
    assert!(window.shows(texts.use_credit_ask) && window.shows(texts.use_credit_detail));
    window.click_text(texts.cancel);
    window.settle();
    assert!(!window.shows(texts.use_credit_ask) && !window.shows(texts.using_credit));
    // What came of it stands below, also once the last credit is gone.
    window.rt.update(|app, _| {
        app.accounts.iter_mut().for_each(|it| it.resets = None);
        app.limits_reset(None, "codex".into(), Ok(LimitReset::Done));
    });
    window.settle();
    assert!(window.shows(texts.reset_done) && !there(&window, "/credits-0/banked/use"));
}

#[test]
fn several_accounts_of_one_agent_share_a_window() {
    let mut window = Window::sized((1280.0, 2400.0), |app| {
        *app = scene("limits");
        let codex = app.accounts.iter().find(|it| it.id == "codex").unwrap().clone();
        let mut other = crucible_proto::Account { id: "codex-2".into(), name: "Work".into(), ..codex };
        other.limits[1].used = Some(0.66);
        app.accounts.push(other);
    });
    window.settle();
    let texts = texts();
    // The middle of 54 and 34, with a bar for each of them.
    assert!(window.shows(&format!("44{}", texts.percent)) && window.shows("Work"));
    window.rect("the second bar", |it| it.path.ends_with("/limits-codex/meter/bars/bar-1"));
}

#[test]
fn what_an_account_said_last_about_its_limits_counts() {
    let mut app = scene("limits");
    let codex =
        |app: &App| app.reported().into_iter().find(|it| it.account == "codex").map(|it| it.limits[0].used);
    assert_eq!(codex(&app), Some(Some(0.12)));
    // A turn after it was looked at said something newer.
    let thread = app.state.threads.values().find(|it| it.account == "codex").map(|it| it.id);
    let thread = thread.expect("one is with Codex");
    let at = app.accounts.iter().find(|it| it.id == "codex").unwrap().limits_at.unwrap() + 1;
    let limit = Limit {
        window: "five_hour".into(),
        lasts: None,
        used: Some(0.5),
        resets: None,
        warned: false,
        reached: false,
    };
    let turns = &mut app.spending.here.known.as_mut().unwrap().1;
    turns.push(SpentTurn { thread, at, limits: vec![limit], ..turns[0].clone() });
    assert_eq!(codex(&app), Some(Some(0.5)));
    // It did not name the week, which is still known from before.
    assert!(app.reported().iter().any(|it| it.account == "codex" && it.limits.len() == 2));
    // Without anything said, nothing is shown.
    app.spending.here.known = None;
    app.accounts.iter_mut().for_each(|it| it.limits.clear());
    assert!(app.reported().is_empty());
}

#[test]
fn limits_that_are_told_only_when_asked_are_asked_again_now_and_then() {
    use crate::usage::reported::AGAIN;
    let mut app = scene("limits");
    let start = 1_000_000;
    app.recall_limits(start);
    assert_eq!(app.limits_asked, Some(start), "the start asks anyway");
    app.recall_limits(start + AGAIN - 1);
    assert_eq!(app.limits_asked, Some(start));
    app.recall_limits(start + AGAIN);
    assert_eq!(app.limits_asked, Some(start + AGAIN));
    // Without such an account there is nothing to ask.
    let mut app = scene("limits");
    app.accounts.iter_mut().for_each(|it| it.limits_at = None);
    app.recall_limits(start);
    assert_eq!(app.limits_asked, None);
}

#[test]
fn what_ran_without_crucible_is_counted_once_it_is_allowed() {
    let texts = texts();
    let window = tall("usage-ask");
    assert!(window.shows(texts.elsewhere_ask) && window.shows(texts.elsewhere_detail));
    assert!(!there(&window, "/overview"), "the question comes first");
    // The limits need no records.
    assert!(window.shows(texts.limits_left));

    let mut window = tall("usage-elsewhere");
    assert!(!window.shows(texts.elsewhere_ask) && there(&window, "/overview"));
    // A folder without a project stands for itself, and one in a project counts for it.
    assert!(window.shows("werkstatt") && window.shows("crucible"));
    for (cause, shown) in [(Cause::Model, "claude-opus-5-5"), (Cause::Thread, texts.elsewhere)] {
        window.rt.update(|app, _| app.spending.cause = cause);
        window.settle();
        let elements = window.rt.elements();
        let mut rows = elements.iter().filter(|it| it.path.contains("/breakdown/table/cause-"));
        assert!(rows.any(|it| it.text.as_deref() == Some(shown)), "{shown}");
    }
}

/// The scripted agent with records of its own.
struct Recorded(PathBuf);

impl Provider for Recorded {
    fn account(&self) -> crucible_proto::Account {
        Scripted.account()
    }

    fn history(&self) -> Option<crucible_agent::history::History> {
        use crucible_agent::history::{Answer, Found, History, Reader, Speed, Tokens, key};
        struct Lines;
        impl Reader for Lines {
            fn marks(&self) -> &'static [&'static str] {
                &["answer"]
            }

            fn read(&mut self, line: &str, found: &mut Found) {
                let at = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64 - 60_000;
                let tokens = Tokens { output: 70, ..Tokens::default() };
                let (session, model) = ("s".into(), "claude-opus-5-5".into());
                let (effort, folder) = (None, Some("/code/elsewhere".into()));
                found.add(Answer {
                    key: key(line),
                    session,
                    at,
                    model,
                    effort,
                    folder,
                    tokens,
                    speed: Speed::Standard,
                    cost: None,
                    asked: 1,
                });
            }
        }
        Some(History {
            folders: vec![self.0.clone()],
            reader: || Box::new(Lines),
            price: std::sync::Arc::new(|_| Some(2.0)),
            teller: None,
        })
    }

    fn open(
        &self,
        spec: &crucible_agent::SessionSpec,
        events: crucible_agent::Events,
    ) -> anyhow::Result<Box<dyn crucible_agent::Session>> {
        Scripted.open(spec, events)
    }
}

#[test]
fn records_are_read_when_the_person_allows_it_and_no_longer_when_not() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("records");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("one.jsonl"), "answer 1\nanswer 2\n").unwrap();
    with_agent(Profile::new(dir.path().join("data")), Arc::new(Recorded(folder)), |profile| {
        let mut window = Window::connected(profile);
        window.click("/ways/usage");
        window.until(|app| !app.accounts.is_empty() && app.spending.here.elsewhere.is_some());
        window.settle();
        let uses = |app: &App| app.spending.here.elsewhere.as_ref().map_or(0, |it| it.uses.len());
        assert_eq!(uses(&window.rt.state), 0, "nobody allowed it");
        assert!(there(&window, "/of-scripted/switch") || there(&window, "/of-scripted/choice"));
        window.click("/answer/allow");
        window.until(|app| uses(app) == 1);
        window.settle();
        assert!(window.shows("claude-opus-5-5"));
        let sum = &window.rt.state.spending.here.elsewhere.as_ref().unwrap().uses[0];
        assert_eq!((sum.turns, sum.output, sum.cost), (2, 140, Some(4.0)));
        // From now on the settings of the agent have a switch for it.
        window.rt.update(|app, _| {
            app.show_page(Page::Agents);
            app.agents.step = true;
        });
        window.settle();
        window.click("/usage-access/choice");
        window.until(|app| uses(app) == 0);
        let records = &window.rt.state.spending.here.elsewhere.as_ref().unwrap().records;
        assert_eq!(records[0].allowed, Some(false));
    });
}

#[test]
fn what_a_model_costs_is_said_by_the_user() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("records");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("one.jsonl"), "answer 1\nanswer 2\n").unwrap();
    with_agent(Profile::new(dir.path().join("data")), Arc::new(Recorded(folder)), |profile| {
        let mut window = Window::connected(profile);
        window.click("/ways/usage");
        window.until(|app| !app.accounts.is_empty() && app.spending.here.elsewhere.is_some());
        window.settle();
        window.click("/answer/allow");
        let sum = |app: &App| {
            let uses = &app.spending.here.elsewhere.as_ref()?.uses;
            uses.first().map(|it| (it.model.clone(), it.cost))
        };
        window.until(|app| sum(app).is_some());
        window.rt.update(|app, _| app.edit_prices(Some("claude-opus-5-5".into())));
        window.wait("the line for it", |it| there(it, "/rate-0"));
        // Nothing can be saved before the computer said what it keeps.
        window.until(App::prices_told);
        window.settle();
        for (field, words) in [("/rate-0", "0"), ("/rate-1", "1000000")] {
            window.click(field);
            window.press(Key::Text(words.into()));
        }
        window.settle();
        window.click("/save");
        window.until(|app| sum(app).is_some_and(|it| it.1 != Some(4.0)));
        assert_eq!(sum(&window.rt.state).unwrap(), ("claude-opus-5-5".into(), Some(140.0)));
        window.settle();
        assert!(window.shows(texts().prices_saved));
    });
}

#[test]
fn a_server_that_tells_quotas_is_added_read_and_removed() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/quota", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let _ = stream.read(&mut [0; 4096]);
            let body = r#"{"version":1,"accounts":[{"id":"a","label":"Harbor team","windows":
                [{"id":"d","kind":"other","label":"Daily","usedPercent":25}]}]}"#;
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close", body.len());
            let _ = write!(stream, "{head}\r\n\r\n{body}");
        }
    });
    with_daemon(|profile| {
        let texts = texts();
        let mut window = Window::connected(profile);
        window.rt.update(|app, _| app.show_page(Page::Agents));
        window.settle();
        assert!(window.shows(texts.no_quotas));
        window.click("/add-quota");
        window.settle();
        window.press(Key::Text("nowhere".into()));
        window.settle();
        window.click("/buttons/act");
        window.until_shown(texts.because_bad_endpoint);
        window.click("/quota-url");
        window.command('a');
        window.press(Key::Text(url.clone()));
        window.settle();
        window.click("/buttons/act");
        window.until(|app| app.spending.here.quotas.len() == 1 && app.agents.quotas.adding.is_none());
        window.rt.update(|app, _| {
            app.show_page(Page::Usage);
        });
        window.until_shown("Harbor team");
        assert!(window.shows("Daily"));
        window.rt.update(|app, _| app.show_page(Page::Agents));
        window.settle();
        window.press_on("remove", |it| it.path.contains("/quota-") && it.path.ends_with("/remove"));
        window.settle();
        window.click("/buttons/act");
        window.until(|app| app.spending.here.quotas.is_empty());
    });
}

#[test]
fn the_token_for_quotas_is_read_from_a_place_that_can_be_one() {
    let texts = texts();
    let mut window = Window::new(|app| *app = scene("providers-quota-secret"));
    window.settle();
    let act = |window: &Window| !window.rt.state.agents.quotas.adding.as_ref().unwrap().is_ready();
    assert!(!act(&window) && !window.shows(texts.bad_secret_reference));
    window.click("/quota-place");
    window.command('a');
    window.press(Key::Text("Gateway".into()));
    window.settle();
    assert!(act(&window) && window.shows(texts.bad_secret_reference));
    window.choose("quota-token-source", 0);
    window.settle();
    assert!(!act(&window) && !window.shows(texts.bad_secret_reference));
}

#[test]
fn days_of_ones_own_are_chosen_in_a_calendar() {
    let mut window = tall("harbor-usage-cost");
    let texts = texts();
    window.click("/usage-period-trigger/period");
    window.settle();
    window.click_entry(texts.own_days);
    let days = |window: &Window| window.rt.state.spending.shown.days;
    assert!(window.rt.state.spending.choosing && days(&window).is_none());
    // The scene is of the 21 December 2026.
    window.click("day-2026-12-18");
    window.click("day-2026-12-10");
    window.settle();
    window.click("/act");
    window.settle();
    let first = 20_797;
    assert_eq!(days(&window), Some([first, first + 8]), "whichever was pressed first");
    assert!(!window.rt.state.spending.choosing && there(&window, "/plot"));
    // It is kept, and one of the usual periods takes its place.
    let kept = serde_json::to_string(&window.rt.state.spending.shown).unwrap();
    assert_eq!(serde_json::from_str::<crate::usage::Shown>(&kept).unwrap(), window.rt.state.spending.shown);
    window.rt.update(|app, _| app.show_period(Period::Week));
    assert_eq!(days(&window), None);
}

#[test]
fn a_time_without_any_use_says_so_once() {
    let window = tall("harbor-usage-none");
    assert!(window.shows(texts().no_activity));
    assert!(!there(&window, "/plot") && !there(&window, "/breakdown/table"));
}

#[test]
fn the_year_on_github_names_its_days_and_can_be_hidden() {
    let mut window = tall("harbor-usage-year");
    let texts = texts();
    let total = texts.contributions.replace("{n}", "");
    assert!(there(&window, "/year/head/said") && window.shows(total.trim()));
    let [x, y, ..] = window.rect("the days", |it| it.path.ends_with("/days") && it.role == "img");
    // The Monday of the first week.
    window.rt.pointer_move(x + 4.0, y + 18.0);
    window.settle();
    assert!(window.shows("2025 · "), "the day the pointer is on");
    window.rt.pointer_move(x, y - 200.0);
    window.settle();
    assert!(!window.shows("2025 · "));

    let toggle = |window: &mut Window| {
        window.click("/usage-computers-trigger/computers");
        window.settle();
        window.press_on("the year", |it| {
            it.role.starts_with("menuitem") && it.label.as_deref() == Some(texts.github_year)
        });
        window.settle();
    };
    toggle(&mut window);
    assert!(!there(&window, "/year/head/said"));
    toggle(&mut window);
    assert!(there(&window, "/year/head/said"));

    // Without a network it stays, without a sign-in it goes.
    let hear = |window: &mut Window, reason: Reason| {
        window.rt.update(move |app, _| app.hear(News::GithubYear(Err(reason.into()))));
        window.settle();
    };
    hear(&mut window, Reason::Unknown);
    assert!(there(&window, "/year/head/said"));
    hear(&mut window, Reason::NoForgeLogin);
    assert!(!there(&window, "/year/head/said"));
}
