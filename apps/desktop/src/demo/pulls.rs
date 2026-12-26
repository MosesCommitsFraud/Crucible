//! The pull requests of the made-up projects in [`harbor`](super::harbor).

use crucible_proto::*;

use super::harbor::{HOUR, seed};
use super::{MINUTE, NOW, Scene};
use crate::app::App;
use crate::link::{News, PullsFound};
use crate::pull_list::quick::Place;

pub const SCENES: &[Scene] = &[
    ("harbor-pulls-page", listed),
    ("harbor-pulls-filter", |app| {
        listed(app);
        app.pull_list.open_filters();
    }),
    ("harbor-pulls-typed", |app| {
        listed(app);
        app.want_pulls(|page| page.words = "logger label:bug".into());
        answer(app, &[]);
    }),
    ("harbor-pulls-quick", |app| {
        listed(app);
        app.pull_list.quick.held = true;
    }),
    ("harbor-pulls-lines", |app| {
        listed(app);
        let (project, pull) = one(app, 41);
        app.point_at_lines(Place::Line, &pull, project, true);
        app.pull_kinds_known((project, pull.number), Some([(18, 4), (25, 9), (0, 0), (1_204, 380), (3, 0)]));
    }),
    ("harbor-pulls-checks", |app| {
        listed(app);
        let (project, pull) = one(app, 17);
        app.peek_at_checks((project, pull.number));
        let check = |name: &str, state| Check { name: name.into(), state, url: None, exact: None };
        let checks = vec![
            check("typecheck", CheckState::Failed),
            check("build / linux", CheckState::Pending),
            check("unit tests", CheckState::Passed),
            check("lint", CheckState::Passed),
        ];
        app.quick_detail_known((project, pull.number), &Ok(PullDetail { checks, ..PullDetail::default() }));
    }),
    ("harbor-merge-queue", |app| {
        listed(app);
        queue(app, None);
    }),
    ("harbor-merge-queue-stopped", |app| {
        listed(app);
        queue(app, Some(QueueStop::Conflicts));
    }),
    ("harbor-pulls-loading", |app| {
        seed(app);
        app.show_pulls();
    }),
    ("harbor-pulls-none", |app| {
        seed(app);
        app.show_pulls();
        answer(app, &[]);
    }),
    ("harbor-pulls-failed", |app| {
        seed(app);
        app.show_pulls();
        for (project, asked) in app.asked_pulls() {
            app.hear(News::Pulls(project, asked, Err(Reason::NoForgeLogin.into())));
        }
    }),
    ("harbor-pulls-stale", |app| {
        listed(app);
        for (project, asked) in app.asked_pulls() {
            app.hear(News::Pulls(project, asked, Err(Reason::NoForgeLogin.into())));
        }
    }),
];

pub fn listed(app: &mut App) {
    seed(app);
    app.show_pulls();
    answer(app, &all());
}

/// Three on their way to `main`, of which one is there already. The second goes on unless it is stopped.
pub fn queue(app: &mut App, stop: Option<QueueStop>) {
    let step = if stop.is_some() { QueueStep::Stopped } else { QueueStep::Checks };
    let queued = |number, title: &str, branch: &str, (added, removed, commits), step| QueuedPull {
        number,
        title: title.into(),
        branch: branch.into(),
        base: "main".into(),
        head: "c0ffee".into(),
        how: Merging::Squash,
        added,
        removed,
        commits,
        step,
        since: NOW - 2 * MINUTE,
        stop: stop.filter(|_| step == QueueStep::Stopped),
        failure: None,
    };
    let pulls = vec![
        queued(36, "Rewrite the quickstart guide", "docs/quickstart", (212, 38, 4), QueueStep::Merged),
        queued(41, "Remove the sleep from the checkout test", "fix/flaky-checkout-test", (36, 19, 2), step),
        queued(38, "Export notes as CSV", "feat/csv-export", (167, 12, 3), QueueStep::Waits),
    ];
    let project = one(app, 41).0;
    app.hear(News::MergeQueue(project, 0, None, Ok(MergeQueue { pulls, fresh: false })));
}

fn one(app: &App, number: u64) -> (ProjectId, Pull) {
    let pull = all().into_iter().find(|it| it.number == number).expect("it is listed");
    let project = app.state.projects.keys().find(|it| belongs(app, **it, &pull));
    (*project.expect("it has a project"), pull)
}

/// What the forge says to a dialog that asks about one of the pull requests.
pub fn tell(app: &mut App, number: u64) {
    let (project, pull) = one(app, number);
    let detail = PullDetail { pull: Some(Box::new(pull)), ..PullDetail::default() };
    app.hear(News::PullDetail(project, number, Ok(detail)));
}

/// What the forge says to all that was asked, each project with its own.
pub fn answer(app: &mut App, all: &[Pull]) {
    for (project, asked) in app.asked_pulls() {
        let pulls = all.iter().filter(|it| belongs(app, project, it)).cloned().collect();
        app.hear(News::Pulls(project, asked, Ok(PullsFound { pulls, more: false })));
    }
}

pub fn belongs(app: &App, project: ProjectId, pull: &Pull) -> bool {
    let project = app.state.projects.get(&project).expect("it is asked for");
    pull.url.split('/').nth(4) == Some(&project.name)
}

fn label(name: &str, color: u32) -> Vec<Label> {
    vec![Label { name: name.into(), color: Some(color), about: String::new() }]
}

pub fn all() -> Vec<Pull> {
    let pull = |repository: &str, number: u64, title: &str, author: &str, branch: &str| Pull {
        number,
        title: title.into(),
        url: format!("https://github.harbor.test/harbor-notes/{repository}/pull/{number}"),
        base: "main".into(),
        head: "c0ffee".into(),
        branch: branch.into(),
        author: author.into(),
        ..Pull::default()
    };
    let passed = Checks { passed: 3, ..Checks::default() };
    vec![
        Pull {
            checks: passed,
            review: Some(Reviewed::Approved),
            labels: label("bug", 0xd7_3a_4a),
            mine: true,
            added: 1,
            removed: 2,
            created: NOW - 5 * HOUR,
            updated: NOW - 51 * MINUTE,
            ..pull(
                "harbor",
                41,
                "Remove the sleep from the checkout test",
                "alex-rivera",
                "fix/flaky-checkout-test",
            )
        },
        Pull {
            state: PullState::Draft,
            checks: Checks { pending: 1, passed: 2, failed: 0 },
            labels: label("editor", 0x53_19_e7),
            mine: true,
            added: 3,
            removed: 2,
            created: NOW - 3 * HOUR,
            updated: NOW - HOUR,
            ..pull("harbor", 42, "Dark mode for the notes editor", "alex-rivera", "feat/dark-mode")
        },
        Pull {
            checks: passed,
            review: Some(Reviewed::Needed),
            asked: true,
            added: 1,
            created: NOW - 26 * HOUR,
            updated: NOW - 20 * HOUR,
            ..pull("harbor", 38, "Export notes as CSV", "mia-lindqvist", "feat/csv-export")
        },
        Pull {
            checks: Checks { failed: 1, passed: 2, pending: 0 },
            review: Some(Reviewed::Refused),
            labels: label("api", 0x000e_8a16),
            added: 1,
            removed: 1,
            created: NOW - 30 * HOUR,
            updated: NOW - 4 * HOUR,
            ..pull("harbor-api", 17, "Upgrade to Node 24", "sam-okafor", "chore/node-24")
        },
    ]
}
