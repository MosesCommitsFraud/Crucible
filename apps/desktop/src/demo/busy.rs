//! A repository where a lot happens: a long list of pull requests, and one of them that many have worked on.

use crucible_proto::*;

use super::harbor::{HOUR, seed};
use super::pulls::{answer, belongs};
use super::{BUTTONS, MINUTE, NOW, Scene};
use crate::app::App;
use crate::link::{News, PullsFound};
use crate::pulls::PullTab;

pub const SCENES: &[Scene] = &[
    ("harbor-pulls-many", |app| {
        seed(app);
        app.show_pulls();
        let all = all();
        for (project, asked) in app.asked_pulls() {
            let own = all.iter().filter(|it| belongs(app, project, it)).cloned().collect();
            app.hear(News::Pulls(project, asked, Ok(PullsFound { pulls: own, more: true })));
        }
    }),
    ("harbor-pull-busy", busy),
    ("harbor-pull-busy-large", |app| {
        busy(app);
        app.pulls.desk.large = true;
    }),
    ("windows-pull", |app| {
        busy(app);
        app.buttons = Some(BUTTONS);
    }),
    ("windows-pull-large", |app| {
        busy(app);
        app.pulls.desk.large = true;
        app.buttons = Some(BUTTONS);
    }),
    ("harbor-pull-busy-failing", |app| {
        busy(app);
        app.pulls.desk.large = true;
        let Some(Ok(detail)) = &mut app.pulls.detail else { return };
        for (at, state) in [(0, CheckState::Failed), (3, CheckState::Failed), (5, CheckState::Pending)] {
            detail.checks[at].state = state;
        }
        if let Some(merge) = &mut detail.merge {
            (merge.state, merge.behind, merge.can_update) = (MergeState::Behind, Some(4), true);
        }
    }),
];

/// The one that is looked at.
const NUMBER: u64 = 482;

type One = (u64, &'static str, &'static str, Time, (u64, u64));

const OWN: [One; 3] = [
    (479, "feat(orders): export the order history as CSV", "feat/order-csv", 34 * MINUTE, (214, 12)),
    (476, "fix(auth): refresh the session before it expires", "fix/session-refresh", 3 * HOUR, (48, 31)),
    (471, "refactor(notes): move the sync queue into its own module", "sync-queue", 26 * HOUR, (640, 588)),
];
const ASKED: [One; 3] = [
    (
        NUMBER,
        "feat(checkout): retry declined cards with backoff",
        "feat/checkout-retry",
        8 * MINUTE,
        (186, 42),
    ),
    (480, "perf(search): stream results as they arrive", "perf/stream-search", 47 * MINUTE, (97, 60)),
    (478, "fix(cart): keep the discount after a currency switch", "fix/cart-currency", 21 * MINUTE, (22, 9)),
];
const OTHERS: [One; 24] = [
    (477, "fix(webhooks): ignore events we already handled", "fix/webhook-twice", HOUR, (35, 4)),
    (475, "feat(admin): search customers by email", "feat/admin-search", 8 * HOUR, (120, 18)),
    (474, "chore(deps): bump the image library to 4.2", "deps/image", 11 * HOUR, (4, 4)),
    (473, "docs(api): describe how pages are counted", "docs/pages", 6 * HOUR, (61, 3)),
    (472, "Show the total with tax in the summary", "summary-tax", 15 * HOUR, (18, 7)),
    (
        470,
        "feat(editor)!: store notes as documents instead of plain text",
        "editor-docs",
        21 * HOUR,
        (1_840, 902),
    ),
    (469, "ci: run the browser tests on two machines", "ci/two", 10 * HOUR, (26, 14)),
    (468, "fix(ui): do not cut long names in the sidebar", "fix/long-names", 30 * HOUR, (9, 2)),
    (467, "[mobile] open links in the app", "mobile/links", 4 * HOUR, (77, 21)),
    (466, "test(cart): cover an empty cart", "test/empty-cart", 18 * HOUR, (54, 0)),
    (465, "feat(profile): choose a picture from the camera", "feat/camera", 5 * HOUR, (260, 33)),
    (464, "perf(images): resize on the client before the upload", "perf/resize", 40 * HOUR, (143, 58)),
    (463, "fix(mail): send the receipt only once", "fix/receipt", 50 * HOUR, (12, 5)),
    (462, "build: drop the old bundler", "build/bundler", 52 * HOUR, (31, 420)),
    (461, "feat(teams): invite with a link", "feat/invite", 55 * HOUR, (310, 40)),
    (460, "style: one order for imports", "style/imports", 60 * HOUR, (212, 212)),
    (459, "fix(api): answer 409 when a note was changed meanwhile", "fix/conflict", 70 * HOUR, (66, 19)),
    (458, "feat(search): find notes by their labels", "feat/label-search", 75 * HOUR, (88, 12)),
    (457, "refactor(auth): one place that reads the token", "refactor/token", 80 * HOUR, (140, 175)),
    (456, "Remember which note was open", "last-note", 90 * HOUR, (42, 6)),
    (455, "fix(sync): wait longer after each failure", "fix/backoff", 100 * HOUR, (29, 11)),
    (454, "docs: how to run it on your own server", "docs/self-host", 120 * HOUR, (190, 0)),
    (453, "feat(export): take pictures into the archive", "feat/export-images", 130 * HOUR, (170, 24)),
    (452, "chore: remove a flag that is always on", "chore/flag", 150 * HOUR, (0, 64)),
];

pub fn all() -> Vec<Pull> {
    let passed = Checks { passed: 6, ..Checks::default() };
    let pull = |(number, title, branch, ago, (added, removed)): One, author: &str| Pull {
        number,
        title: title.into(),
        url: format!("https://github.harbor.test/harbor-notes/harbor/pull/{number}"),
        base: "main".into(),
        head: "c0ffee".into(),
        branch: branch.into(),
        author: author.into(),
        checks: passed,
        created: NOW - ago - 5 * HOUR,
        updated: NOW - ago,
        added,
        removed,
        ..Pull::default()
    };
    let failed = Checks { failed: 2, ..passed };
    let own = OWN.map(|it| Pull { mine: true, ..pull(it, "alex-rivera") }).into_iter().enumerate();
    let own = own.map(|(at, it)| match at {
        0 => Pull { review: Some(Reviewed::Approved), ..it },
        1 => Pull { checks: failed, ..it },
        _ => Pull { state: PullState::Draft, conflicts: true, ..it },
    });
    let people = ["mia-lindqvist", "priya-nair", "sam-okafor", "tomas-berg", "lena-vogt"];
    let asked = ASKED.into_iter().enumerate().map(|(at, it)| {
        let checks = if at == 2 { failed } else { passed };
        Pull { asked: true, checks, review: Some(Reviewed::Needed), ..pull(it, people[at]) }
    });
    let others = OTHERS.into_iter().enumerate().map(|(at, it)| {
        let it = pull(it, people[(at * 3 + 2) % people.len()]);
        match at {
            2 | 11 => Pull { checks: Checks { pending: 3, ..passed }, ..it },
            4 | 13 => Pull { review: Some(Reviewed::Refused), ..it },
            6 => Pull { conflicts: true, ..it },
            7 | 9 => Pull { review: Some(Reviewed::Needed), ..it },
            10 | 16 => Pull { state: PullState::Draft, ..it },
            _ => it,
        }
    });
    own.chain(asked).chain(others).collect()
}

fn remark(id: &str, author: &str, at: Time, body: &str) -> Remark {
    let url = Some(format!("https://github.harbor.test/{id}"));
    let (id, author, body) = (id.into(), author.into(), body.into());
    Remark { id, author, at, body, url, can_react: true, ..Remark::default() }
}

/// It is approved and could be merged.
fn busy(app: &mut App) {
    seed(app);
    app.show_pulls();
    answer(app, &all());
    let project = app.state.projects.values().find(|it| it.name == "harbor").expect("it is there").id;
    app.view_pull(project, NUMBER);
    let label = |name: &str, color| Label { name: name.into(), color: Some(color), about: String::new() };
    let labels = vec![label("area:payments", 0x000e_8a16), label("size:M", 0xfb_ca_04)];
    let pull = all().into_iter().find(|it| it.number == NUMBER).expect("it is listed");
    let commit = |id: &str, title: &str, at| PullCommit {
        id: id.into(),
        title: title.into(),
        author: "mia-lindqvist".into(),
        at,
        added: 40,
        removed: 6,
    };
    let approved = Remark {
        review: Some(Reviewed::Approved),
        reviews: true,
        ..remark(
            "r1",
            "priya-nair",
            NOW - 18 * MINUTE,
            "Tested on staging with the soft decline card. The status line reads well.",
        )
    };
    let checks = ["typecheck", "unit tests", "lint", "browser tests", "bundle size", "preview"];
    let detail = PullDetail {
        pull: Some(Box::new(Pull { labels: labels.clone(), review: Some(Reviewed::Approved), ..pull })),
        body: "Declined cards fail the whole checkout today. Most of those declines are temporary, and the buyer \
               retries by hand or gives up.\n\n### What changed\n\n- Retry a soft decline up to three times, waiting \
               1, 2 and 4 seconds\n- Keep the cart locked while a retry is running\n- Tell the buyer what is happening \
               instead of a spinner\n\n### How to test\n\n1. Pay with the test card `4000 0000 0000 0341`\n2. Place \
               the order and watch the status line\n3. The third attempt goes through"
            .into(),
        checks: checks
            .map(|name| Check { name: name.into(), state: CheckState::Passed, url: None, exact: None })
            .into(),
        remarks: vec![
            remark(
                "c1",
                "sam-okafor",
                NOW - HOUR,
                "Love this. Can we log how often the third attempt works? It would tell us if four is worth trying.",
            ),
            remark("c2", "mia-lindqvist", NOW - 52 * MINUTE, "Added in the last commit, as `checkout.retry.outcome`."),
            remark("c3", "sam-okafor", NOW - 34 * MINUTE, "Perfect, that is all I needed."),
            approved,
        ],
        reviewers: vec!["sam-okafor".into()],
        labels: labels.iter().map(|it| it.name.clone()).collect(),
        merge: Some(Box::new(MergeBox {
            state: MergeState::Clean,
            ways: vec![Merging::Squash, Merging::Merge],
            behind: Some(0),
            ..MergeBox::default()
        })),
        files: 9,
        commits: vec![
            commit("1b0c6653813448b4f38ce64e9f8f1b7515da59a6", "Retry soft declines", NOW - 4 * HOUR),
            commit("2b0c6653813448b4f38ce64e9f8f1b7515da59a6", "Lock the cart meanwhile", NOW - 3 * HOUR),
            commit("3b0c6653813448b4f38ce64e9f8f1b7515da59a6", "Log the outcome of every attempt", NOW - 55 * MINUTE),
        ],
        can: PullCan { comment: true, close: true, commits: true, ..PullCan::default() },
        me: "alex-rivera".into(),
        ..PullDetail::default()
    };
    app.hear(News::PullDetail(project, NUMBER, Ok(detail)));
    app.show_pull_tab(PullTab::Summary);
    let updated = app.viewed_pull().map(|it| it.updated).unwrap_or_default();
    app.want_kinds((project, NUMBER), updated);
    let kinds = [(118, 40), (68, 2), (0, 0), (0, 0), (0, 0)];
    app.pull_kinds_known((project, NUMBER), Some(kinds));
}
