//! The page of the usage with the same numbers as in the pictures of the app it is modelled on.

use crucible_proto::*;
use rune::Tx;

use super::{MINUTE, Scene, harbor};
use crate::app::App;
use crate::link::News;
use crate::settings::Page;
use crate::usage::Measure;

pub const SCENES: &[Scene] = &[
    ("harbor-usage-cost", |app| used(app, Measure::Cost)),
    ("harbor-usage-days", |app| {
        used(app, Measure::Cost);
        app.choose_days();
    }),
    ("harbor-usage-none", |app| {
        used(app, Measure::Cost);
        app.show_days([18_000, 18_002]);
    }),
    ("harbor-usage-tokens", |app| used(app, Measure::Tokens)),
    ("harbor-usage-agent", |app| {
        used(app, Measure::Tokens);
        app.spending.agent = Some("claude".into());
    }),
    ("harbor-usage-limits", limits),
    ("harbor-usage-prices", prices),
    ("harbor-usage-course", |app| {
        course(app);
        app.page = Some(Page::Usage);
    }),
    ("harbor-glance", course),
    ("harbor-glance-details", |app| {
        course(app);
        app.open = titled(app, "Sync offline edits on reconnect");
    }),
    ("harbor-areas", areas),
    ("harbor-areas-new", |app| {
        areas(app);
        app.name_area(None, None, &mut Tx::default());
    }),
    ("harbor-usage-year", |app| {
        limits(app);
        app.hear(News::GithubYear(Ok(year())));
    }),
    ("harbor-usage-quotas", |app| {
        limits(app);
        app.hear(News::Quotas(None, Ok(quotas())));
    }),
];

/// 21 December 2026, at noon.
const NOW: Time = 1_797_854_400_000;
const HOUR: Time = 60 * MINUTE;
const DAY: Time = 24 * HOUR;

/// How much of the cost and of the tokens of Claude Code, and of those of Codex, fell on each of thirty days.
const DAYS: [(u64, u64, u64); 30] = [
    (15, 28, 11),
    (121, 191, 60),
    (67, 109, 42),
    (134, 209, 84),
    (133, 208, 77),
    (130, 185, 66),
    (18, 26, 12),
    (16, 19, 9),
    (85, 151, 55),
    (125, 204, 64),
    (58, 93, 30),
    (131, 205, 64),
    (105, 149, 61),
    (24, 38, 13),
    (14, 32, 13),
    (153, 193, 85),
    (97, 136, 58),
    (70, 99, 39),
    (54, 104, 37),
    (56, 81, 32),
    (21, 29, 14),
    (22, 25, 13),
    (63, 111, 46),
    (93, 149, 46),
    (92, 147, 52),
    (138, 247, 88),
    (135, 198, 83),
    (22, 26, 14),
    (19, 29, 10),
    (98, 139, 46),
];

fn used(app: &mut App, measure: Measure) {
    harbor::seed(app);
    app.clock = || NOW;
    let part = |all: u64, of: u64, whole: u64| (all as f64 * of as f64 / whole as f64) as u64;
    let whole = DAYS.iter().fold((0, 0, 0), |sum, it| (sum.0 + it.0, sum.1 + it.1, sum.2 + it.2));
    let mut uses = Vec::new();
    for (day, (cost, claude, codex)) in (0..).zip(DAYS) {
        let mut add =
            |account: &str, model: &str, cost: Option<f64>, (of, whole): (u64, u64), tokens: u64| {
                // Of a hundred million tokens, how many were of which kind.
                let kind = |share: u64| part(tokens, of * share, whole * 100_000_000);
                uses.push(Use {
                    account: account.into(),
                    at: NOW - (29 - day) * DAY - 3 * HOUR,
                    model: model.into(),
                    turns: 4,
                    input: kind(18_870_000),
                    cache_read: kind(73_000_000),
                    cache_write: kind(5_580_000),
                    output: kind(2_550_000),
                    thinking: kind(80_000),
                    cost,
                    sessions: vec![day * 2 + u64::from(account == "codex")],
                    ..Use::default()
                });
            };
        let cost = |all: f64| Some(all * cost as f64 / whole.0 as f64);
        add("claude", "claude-opus-5-6", cost(156.46), (claude, whole.1), 24_000_000);
        add("claude", "claude-sonnet-5-6", cost(75.38), (claude, whole.1), 11_600_000);
        add("codex", "gpt-6.3-astra", None, (codex, whole.2), 13_300_000);
    }
    let records = ["claude", "codex"].map(|it| Records {
        account: it.into(),
        folders: Vec::new(),
        allowed: Some(true),
    });
    app.hear(News::Spent(None, Ok(Spent::default())));
    app.hear(News::Elsewhere(None, Ok(Elsewhere { records: records.to_vec(), uses })));
    app.measure(measure);
    app.page = Some(Page::Usage);
}

/// Busy weeks and quiet ones, until the day of the pictures.
pub fn year() -> GithubYear {
    let days: Vec<u64> = (0..366)
        .map(|day: u64| {
            let noise = day.wrapping_mul(2_654_435_761) % 97;
            let busy = [2, 5, 9, 14, 6, 1, 0, 4, 11][(day / 17 % 9) as usize];
            // The first day is a Sunday.
            if (day % 7).is_multiple_of(6) { noise % 4 / 3 * 2 } else { noise * busy / 60 }
        })
        .collect();
    GithubYear { login: "ada".into(), total: days.iter().sum(), first: "2025-12-21".into(), days }
}

/// One that says something and one that cannot be read.
pub fn quotas() -> Vec<QuotaSource> {
    let window = |name: &str, used, resets| QuotaWindow { name: name.into(), used, resets };
    let accounts = vec![
        QuotaAccount {
            name: "Team".into(),
            windows: vec![
                window("Daily", 0.35, Some(NOW + 6 * HOUR)),
                window("Monthly", 0.62, Some(NOW + 9 * DAY)),
            ],
        },
        QuotaAccount { name: "Personal".into(), windows: vec![window("Monthly", 0.08, None)] },
    ];
    let source = |id: &str, label: &str, accounts: Vec<_>| QuotaSource {
        id: id.into(),
        label: label.into(),
        url: format!("https://{id}/v1/quota"),
        token_from: None,
        read: Some(QuotaReading { at: NOW, failed: accounts.is_empty(), accounts }),
    };
    vec![source("quota.harbor.local", "Gateway", accounts), source("spare.harbor.local", "", Vec::new())]
}

/// The window with the prices of the user, where one line cannot be kept.
fn prices(app: &mut App) {
    used(app, Measure::Cost);
    app.edit_prices(Some("gpt-6.3-astra".into()));
    let price = |input, output, cache_read| Price { input, output, cache_read, cache_write: None };
    let own = [("claude-sonnet-5-6", price(2.0, 10.0, Some(0.2))), ("glm-5.2", price(0.6, 2.2, None))];
    let kept = Prices {
        own: own.map(|(model, it)| (model.to_owned(), it)).into(),
        counts_as: [("codex-auto-review".to_owned(), "gpt-6.2-sol".to_owned())].into(),
    };
    app.hear(News::Prices(None, Ok(kept)));
}

/// A limit that runs out soon, on the way to the page that says more, and more limits than have room on the card.
pub fn ending(app: &mut App) {
    limits(app);
    app.page = None;
    let account = app.accounts.iter_mut().find(|it| it.id == "claude").expect("it is there");
    account.limits[0].used = Some(0.88);
    let opus = Limit { window: "seven_day_opus".into(), used: Some(0.31), ..account.limits[1].clone() };
    account.limits.push(opus);
    // The card says it of the account that the thread has.
    app.open =
        app.state.threads.values().find(|it| it.title == "Sync offline edits on reconnect").map(|it| it.id);
}

fn titled(app: &App, title: &str) -> Option<ThreadId> {
    app.state.threads.values().find(|it| it.title == title).map(|it| it.id)
}

/// An account, when its week ends from now, and what was used of it at which hour before now.
type Week = (&'static str, Time, [(Time, f64); 9]);

/// A new thread, after days in which the agents said again and again what is left.
fn course(app: &mut App) {
    limits(app);
    let mut turns = Vec::new();
    let weeks: [Week; 2] = [
        (
            "claude",
            3 * DAY + 5 * HOUR,
            [
                (88, 0.02),
                (80, 0.09),
                (71, 0.16),
                (60, 0.21),
                (47, 0.33),
                (36, 0.38),
                (24, 0.47),
                (12, 0.55),
                (3, 0.6),
            ],
        ),
        (
            "codex",
            3 * DAY + 18 * HOUR,
            [
                (120, 0.61),
                (104, 0.68),
                (96, 0.72),
                (70, 0.06),
                (58, 0.13),
                (45, 0.21),
                (30, 0.3),
                (18, 0.38),
                (4, 0.46),
            ],
        ),
    ];
    for (account, resets, said) in weeks {
        let Some(thread) = app.state.threads.values().find(|it| it.account == account).map(|it| it.id) else {
            continue;
        };
        for (hours, used) in said {
            let at = NOW - hours * HOUR;
            // The one before it ended a week earlier.
            let end = NOW + resets;
            let resets = if at + 7 * DAY < end { end - 7 * DAY } else { end };
            let limit = Limit {
                window: "seven_day".into(),
                lasts: Some(7 * DAY),
                used: Some(used),
                resets: Some(resets),
                warned: false,
                reached: false,
            };
            turns.push(SpentTurn {
                thread,
                at,
                input: 40_000,
                output: 9_000,
                thinking: 0,
                cache_read: 900_000,
                cache_write: 60_000,
                cost: Some(1.4),
                kinds: None,
                speeds: None,
                using: None,
                counts_as: None,
                limits: vec![limit],
            });
        }
    }
    app.hear(News::Spent(None, Ok(Spent { turns })));
    app.page = None;
    app.open = None;
}

/// The projects in two areas, of which one is shown.
fn areas(app: &mut App) {
    harbor::seed(app);
    app.open = titled(app, "Sync offline edits on reconnect");
    let mut projects: Vec<_> = app.state.projects.values().map(|it| (it.name.clone(), it.id)).collect();
    projects.sort();
    let own = projects.iter().filter(|it| !it.0.starts_with("harbor")).map(|it| it.1).collect();
    let work = projects.iter().filter(|it| it.0.starts_with("harbor")).map(|it| it.1).collect();
    let area = |name: &str, projects| crate::areas::Area { name: name.into(), projects };
    app.areas.all = vec![area("Harbor", work), area("Studio", own)];
    app.areas.chosen = Some("Harbor".into());
}

fn limits(app: &mut App) {
    used(app, Measure::Cost);
    let window = |window: &str, minutes: Time, left: f64, resets: Time| Limit {
        window: window.into(),
        lasts: Some(minutes * MINUTE),
        used: Some(1.0 - left),
        resets: Some(NOW + resets),
        warned: false,
        reached: false,
    };
    let said = [
        ("codex", (0.76, 3 * HOUR - 1), (0.53, 3 * DAY + 18 * HOUR - 1)),
        ("claude", (0.62, 2 * HOUR + 24 * MINUTE), (0.39, 3 * DAY + 5 * HOUR - 1)),
    ];
    for (id, session, week) in said {
        let Some(account) = app.accounts.iter_mut().find(|it| it.id == id) else { continue };
        account.limits =
            vec![window("five_hour", 300, session.0, session.1), window("seven_day", 10_080, week.0, week.1)];
        account.limits_at = Some(NOW - 2 * MINUTE);
    }
}
