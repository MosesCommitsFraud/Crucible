//! All branches of a project, with pull requests in every state and threads that work on them.

use crucible_proto::{
    Branched, Changes, Checks, Logged, MergeBox, MergeState, Merging, ProjectId, Pull, PullCommit,
    PullDetail, PullQuery, PullState, Reviewed, TurnState,
};

use super::harbor::HOUR;
use super::{MINUTE, NOW, Scene, harbor};
use crate::app::App;
use crate::graph::{Found, Shown};
use crate::link::{News, PullsAsked, PullsFound};
use crate::project::Listed;

pub const SCENES: &[Scene] = &[
    ("harbor-graph", branches),
    ("harbor-live", live),
    ("harbor-live-open", |app| {
        live(app);
        open(app);
    }),
    ("harbor-pulls-graph", |app| {
        live(app);
        squashed(app);
    }),
    ("harbor-live-quiet", |app| {
        live(app);
        let project = app.history_project();
        app.history.graph.pulls.clear();
        let threads = app.state.threads.values().filter(|it| it.project == project).map(|it| it.id);
        for id in threads.collect::<Vec<_>>() {
            app.state.turns.remove(&id);
        }
    }),
];

/// Id, title, author, hours ago, the branches and tags at it, and what it follows on. The newest first.
const COMMITS: [(&str, &str, &str, u64, &str, &str); 17] = [
    ("d4a1", "Merge what came in while offline", "mia", 1, "feat/offline-sync", "d3a1"),
    ("b2c7", "Wait for the order instead of a second", "mia", 2, "fix/flaky-checkout", "b1c7"),
    ("e9f0", "Export notes as CSV (#38)", "jonas", 3, "main origin/main", "a8f0"),
    ("d3a1", "Keep edits in a queue", "mia", 4, "", "d2a1"),
    ("c3b5", "Read the colours of the system", "lena", 5, "feat/dark-mode", "c2b5"),
    ("b1c7", "Remove the sleep from the checkout test", "mia", 6, "", "a8f0"),
    ("d2a1", "Merge main into feat/offline-sync", "mia", 8, "", "d1a1 a8f0"),
    ("a8f0", "Merge pull request #36 from docs/quickstart", "jonas", 10, "v2.4.0", "a7f0 f2d3"),
    ("92e1", "Quote fields with a comma", "jonas", 12, "feat/csv-export", "91e1"),
    ("f2d3", "Show the first note at once", "lena", 14, "", "f1d3"),
    ("c2b5", "Give the editor night colours", "lena", 17, "", "c1b5"),
    ("91e1", "Write notes as CSV", "jonas", 20, "", "a7f0"),
    ("d1a1", "Notice when the connection is gone", "mia", 26, "", "a6f0"),
    ("a7f0", "Limit how often the search is asked", "jonas", 30, "", "a6f0"),
    ("f1d3", "Rewrite the quickstart guide", "lena", 34, "", "a6f0"),
    ("c1b5", "Name every colour once", "lena", 40, "", "a6f0"),
    ("a6f0", "Upgrade to Node 24", "jonas", 52, "v2.3.0", "a5f0"),
];

/// Name, tip, base, ahead, behind, lines added and removed.
const BRANCHES: [(&str, &str, &str, usize, usize, usize, usize); 6] = [
    ("main", "e9f0", "e9f0", 0, 0, 0, 0),
    ("feat/offline-sync", "d4a1", "a8f0", 4, 1, 412, 38),
    ("fix/flaky-checkout", "b2c7", "a8f0", 2, 1, 36, 19),
    ("feat/dark-mode", "c3b5", "a6f0", 3, 5, 191, 25),
    ("feat/csv-export", "92e1", "a7f0", 2, 4, 167, 12),
    ("spike/graphql", "0a0a", "0b0b", 7, 212, 980, 311),
];

fn id(short: &str) -> String {
    short.repeat(10)
}

fn branches(app: &mut App) {
    harbor::seed(app);
    let project = app.state.projects.values().find(|it| it.name == "harbor").expect("it is there").id;
    app.new_thread(Some(project));
    app.list_on_page(Listed::History);
    app.show_graph(Shown::All);
    show(app, project);
}

/// Two threads work, one of them on a branch without a pull request, and three pull requests wait.
fn live(app: &mut App) {
    branches(app);
    let project = app.history_project().expect("it is shown");
    app.show_graph(Shown::Live);
    let works = [("feat/editor-dark-mode", "feat/dark-mode"), ("feat/offline-sync", "feat/offline-sync")];
    for (before, branch) in works {
        let threads = app.state.threads.values_mut();
        let thread =
            threads.filter(|it| it.project == Some(project)).find(|it| it.branch.as_deref() == Some(before));
        let thread = thread.expect("it is there");
        thread.branch = Some(branch.into());
        let turn = app.state.turns.get_mut(&thread.id).expect("it worked");
        (turn.state, turn.started, turn.ended) = (TurnState::Running, NOW - 4 * MINUTE, None);
    }
    let about = [
        (42, "Sync edits that were made offline", "mia-lindqvist", 1, 412, 38, None),
        (41, "Fix the flaky checkout test", "alex-rivera", 2, 36, 19, Some(Reviewed::Approved)),
        (40, "Dark mode for the editor", "sam-okafor", 5, 191, 25, None),
    ];
    for (number, title, author, hours, added, removed, review) in about {
        let pull = app.history.graph.pulls.iter_mut().find(|it| it.number == number).expect("it is there");
        (pull.title, pull.author) = (title.into(), author.into());
        (pull.created, pull.updated) = (NOW - hours * HOUR, NOW - hours * HOUR);
        (pull.added, pull.removed, pull.review) = (added, removed, review);
    }
}

/// Id, title, hours ago, branch, and where that began.
const SQUASHED: [(&str, &str, u64, &str, &str); 9] = [
    ("5a09", "Keep the search open while it loads (#35)", 54, "fix/search-closes", "5a07"),
    ("5a08", "Show who changed a note last (#34)", 57, "feat/last-editor", "5a03"),
    ("5a07", "Ask the server once for all notes (#33)", 60, "perf/one-request", "5a05"),
    ("5a06", "Undo more than one step (#32)", 66, "feat/undo", "5a02"),
    ("5a05", "Name the sizes of the grid (#31)", 71, "chore/grid", "5a04"),
    ("5a04", "Fix the colour of links at night (#30)", 75, "fix/links-at-night", "5a02"),
    ("5a03", "Move the settings into one page (#29)", 80, "feat/settings-page", "5a01"),
    ("5a02", "Count words while typing (#28)", 90, "feat/word-count", "5a01"),
    ("5a01", "Start without a network (#27)", 99, "feat/offline-start", "0b0b"),
];

/// The page of the pull requests, with branches that were squashed and deleted.
fn squashed(app: &mut App) {
    let project = app.history_project().expect("it is shown");
    let mut found = app.history.graph.known.clone().and_then(Result::ok).expect("it is known");
    let mut pulls = Vec::new();
    for (at, (short, title, hours, branch, began)) in SQUASHED.into_iter().enumerate() {
        let before = SQUASHED.get(at + 1).map_or("5a00", |it| it.0);
        found.commits.push(Logged {
            id: id(short),
            title: title.into(),
            author: ["mia", "jonas", "lena"][at % 3].into(),
            at: NOW - hours * HOUR,
            refs: Vec::new(),
            tags: Vec::new(),
            parents: vec![id(before)],
        });
        pulls.push(Pull {
            number: 35 - at as u64,
            title: title.into(),
            branch: branch.into(),
            base: "main".into(),
            state: PullState::Merged,
            created: NOW - (hours + 1) * HOUR,
            began: Some(id(began)),
            landed: Some(id(short)),
            ..Pull::default()
        });
    }
    if let Some(it) = found.commits.iter_mut().find(|it| it.id == id("a6f0")) {
        it.parents = vec![id("5a09")];
    }
    app.show_pulls_of(project);
    app.show_pull_graph(true);
    app.graph_known(project, false, Ok(found));
    let asked = PullsAsked { query: PullQuery { began: true, ..PullQuery::ended() }, most: 50 };
    app.graph_pulls_known(project, &asked, &Ok(PullsFound { pulls, more: false }));
}

fn open(app: &mut App) {
    let project = app.history_project().expect("it is shown");
    let pull = app.history.graph.pulls.iter().find(|it| it.number == 41).cloned().map(Box::new);
    let commit = |title: &str| PullCommit { title: title.into(), ..PullCommit::default() };
    let detail = PullDetail {
        pull,
        body: "## What\n\nThe test waited for a second and hoped that the order was there by then. Now it waits for \
               the order itself, so it is faster and fails only when something is wrong.\n\nCloses #37."
            .into(),
        commits: vec![
            commit("Remove the sleep from the checkout test"),
            commit("Wait for the order instead of a second"),
        ],
        merge: Some(Box::new(MergeBox {
            state: MergeState::Clean,
            ways: vec![Merging::Squash],
            ..MergeBox::default()
        })),
        ..PullDetail::default()
    };
    app.open_live(41);
    app.hear(News::PullDetail(project, 41, Ok(detail)));
    let file = |path: &str, added: usize, removed: usize| {
        let (plus, minus) = ("+it\n".repeat(added), "-it\n".repeat(removed));
        format!(
            "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1,{removed} +1,{added} @@\n{minus}{plus}"
        )
    };
    let patch = [
        file("tests/checkout.spec.ts", 24, 17),
        file("tests/helpers/orders.ts", 10, 2),
        file("package.json", 2, 0),
    ];
    let changes = Changes { patch: patch.concat(), ..Changes::default() };
    app.hear(News::PullDiff(project, 41, None, Ok(changes)));
}

fn show(app: &mut App, project: ProjectId) {
    let words = |it: &str| it.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let commit =
        |(short, title, author, hours, refs, parents): &(&str, &str, &str, u64, &str, &str)| Logged {
            id: id(short),
            title: (*title).into(),
            author: (*author).into(),
            at: NOW - hours * HOUR,
            refs: words(refs),
            tags: words(refs).into_iter().filter(|it| it.starts_with('v')).collect(),
            parents: words(parents).iter().map(|it| id(it)).collect(),
        };
    let branch = |(name, tip, base, ahead, behind, added, removed): &(
        &str,
        &str,
        &str,
        usize,
        usize,
        usize,
        usize,
    )| {
        Branched {
            name: (*name).into(),
            tip: id(tip),
            usual: *name == "main",
            here: *name == "main",
            base: Some(id(base)),
            ahead: Some(*ahead),
            behind: Some(*behind),
            added: Some(*added),
            removed: Some(*removed),
            ..Branched::default()
        }
    };
    let found = Found {
        commits: COMMITS.iter().map(commit).collect(),
        more: true,
        branches: BRANCHES.iter().map(branch).collect(),
    };
    app.graph_known(project, true, Ok(found));
    let pull = |number, branch: &str, state, checks| Pull {
        number,
        title: branch.into(),
        branch: branch.into(),
        base: "main".into(),
        state,
        checks,
        ..Pull::default()
    };
    let checks = |passed, failed, pending| Checks { passed, failed, pending };
    let pulls = vec![
        pull(42, "feat/offline-sync", PullState::Open, checks(2, 0, 1)),
        pull(41, "fix/flaky-checkout", PullState::Open, checks(3, 0, 0)),
        pull(40, "feat/dark-mode", PullState::Draft, checks(2, 1, 0)),
        pull(38, "feat/csv-export", PullState::Merged, checks(3, 0, 0)),
    ];
    let asked = PullsAsked { query: PullQuery::open(), most: 100 };
    app.graph_pulls_known(project, &asked, &Ok(PullsFound { pulls, more: false }));
}
