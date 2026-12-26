//! One of the pull requests in [`pulls`](super::pulls), on each of its tabs.

use crucible_proto::*;
use rune::TextEdit;

use super::harbor::{HOUR, show};
use super::pulls::{all, answer, listed};
use super::{MINUTE, NOW, Scene};
use crate::app::App;
use crate::desk::{Field, On};
use crate::link::News;
use crate::pulls::{PullTab, Pulls};
use crate::tabs::Tab;

const COMMIT: &str = "1b0c6653813448b4f38ce64e9f8f1b7515da59a6";
const PATCH: &str = "diff --git a/.node-version b/.node-version\nindex 2bd5a0a..a45fd52 100644\n--- a/.node-version\n\
    +++ b/.node-version\n@@ -1 +1 @@\n-22\n+24\n";
const JOB: &str = "https://github.harbor.test/harbor-notes/harbor-api/actions/runs/7/job/70";
const LOG: &str = "── Set up job\nCurrent runner version: 2.330.0\n── Install\nadded 312 packages in 9s\n\
    ── Check types\n> harbor-api@2.4.0 typecheck\n> tsc --noEmit\n\n\
    src/server.ts(41,7): error TS2322: Type 'string' is not assignable to type 'number'.\n\
    src/images/build.ts(12,15): error TS2339: Property 'node' does not exist on type 'BuildOptions'.\n\n\
    Found 2 errors in 2 files.\n##[error]Process completed with exit code 2.\n";

pub const SCENES: &[Scene] = &[
    ("harbor-pull", |app| upgrade(app, PullTab::Summary)),
    ("harbor-pull-checks", |app| {
        upgrade(app, PullTab::Summary);
        app.pulls.desk.turn("checks");
    }),
    ("harbor-pull-behind", |app| {
        upgrade(app, PullTab::Summary);
        with_detail(app, |detail| {
            detail.can.allow_runs = true;
            if let Some(merge) = &mut detail.merge {
                (merge.behind, merge.can_update, merge.can_rebase) = (Some(3), true, true);
            }
        });
        app.pulls.behind = true;
    }),
    ("harbor-pull-foreign", |app| {
        upgrade(app, PullTab::Summary);
        with_detail(app, |detail| detail.can.maintainers = Some(true));
        app.pulls.menus[crate::pull_page::MORE].open();
    }),
    ("harbor-pull-timeline", |app| upgrade(app, PullTab::Timeline)),
    ("harbor-pull-timeline-open", |app| {
        upgrade(app, PullTab::Timeline);
        app.pulls.desk.turn("comments-c1");
    }),
    ("harbor-pull-code", |app| upgrade(app, PullTab::Code)),
    ("harbor-pull-check", |app| {
        upgrade(app, PullTab::Checks);
        with_detail(app, |detail| detail.checks[0].url = Some("https://ci.harbor.test/7".into()));
    }),
    ("harbor-pull-log", |app| {
        upgrade(app, PullTab::Checks);
        app.pulls.log = Some((JOB.into(), Some(Ok(LOG.into()))));
    }),
    ("harbor-pull-artifacts", |app| reported(app, reports(), Some(1))),
    ("harbor-pull-artifacts-html", |app| reported(app, reports(), Some(2))),
    ("harbor-pull-artifacts-none", |app| reported(app, PullArtifacts::default(), None)),
    ("harbor-pull-page", flaky),
    ("harbor-pull-tab", beside),
    ("harbor-pulls-tab", |app| {
        beside(app);
        app.show_beside(Tab::Pulls);
        answer(app, &all());
    }),
    ("harbor-pull-large", |app| {
        flaky(app);
        app.pulls.desk.large = true;
    }),
    ("harbor-pull-menu", |app| {
        flaky(app);
        app.pulls.menus[crate::pull_page::MORE].open();
    }),
    ("harbor-pull-comment", |app| {
        flaky(app);
        app.pulls.composing = true;
    }),
    ("harbor-pull-mention", |app| completing(app, "Thanks @m", Suggest::People)),
    ("harbor-pull-refer", |app| completing(app, "Follows #", Suggest::References('#'))),
    ("harbor-pull-review", |app| {
        upgrade(app, PullTab::Code);
        app.pulls.files.set_comments(vec![super::remark_on_line()]);
        (app.pulls.composing, app.pulls.reviews) = (true, true);
    }),
    ("harbor-pull-labels", |app| {
        upgrade(app, PullTab::Summary);
        app.choose_facet(On::Pull, PullFacet::Labels);
        let tag = |name: &str, color| Label { name: name.into(), color: Some(color), about: String::new() };
        let tags = vec![tag("api", 0x000e_8a16), tag("bug", 0xd7_3a_4a), tag("good first issue", 0x70_57_ff)];
        let labels = tags.iter().map(|it| it.name.clone()).collect();
        let options = PullOptions { labels, tags, ..PullOptions::default() };
        let project = viewed(app).0;
        app.pull_options_known(project, &Ok(options));
    }),
    ("harbor-pull-talks", |app| {
        upgrade(app, PullTab::Summary);
        with_detail(app, talks);
    }),
    ("harbor-pull-answers", |app| {
        upgrade(app, PullTab::Summary);
        with_detail(app, |detail| {
            talks(detail);
            let it = &detail.discussions[0];
            let asked = "Does the cache still fit?".into();
            let other = Remark { id: "t4".into(), body: asked, ..it.remarks[0].clone() };
            let other = Discussion { id: "d3".into(), line: 40, remarks: vec![other], ..it.clone() };
            detail.discussions.push(other);
        });
        let answer = |id: &str, said: &str| (id.into(), TextEdit::new(said));
        app.pulls.answering = vec![
            answer("d1", "Both say `node:24` now."),
            answer("d3", "Yes, its key has the version in it."),
        ];
    }),
    ("harbor-pull-talks-code", |app| {
        upgrade(app, PullTab::Code);
        with_detail(app, |detail| {
            talks(detail);
            let [first, second] = detail.discussions.as_mut_slice() else { return };
            for it in [&mut *first, second] {
                (it.path, it.line) = (".node-version".into(), 1);
            }
            let elsewhere = Discussion { id: "d3".into(), line: 40, ..first.clone() };
            detail.discussions.push(elsewhere);
        });
        app.place_talks();
        app.pulls.desk.turn(crate::pull_page::inline::ELSEWHERE);
    }),
    ("harbor-pull-talks-timeline", |app| {
        upgrade(app, PullTab::Timeline);
        with_detail(app, talks);
    }),
    ("harbor-pull-editing", |app| {
        flaky(app);
        let body = app.pulls.known().expect("it is there").body.clone();
        app.pulls.desk.write(Field::Body, &body);
    }),
    ("harbor-pull-editing-changed", |app| {
        flaky(app);
        let words =
            "The test slept for 50 ms while its time limit was 45 ms.\n\nIt waits for the answer now.";
        rewrite(app, "Wait for the checkout instead of sleeping", words);
        with_detail(app, |detail| {
            detail.body.push_str("\n\nTested on Windows and Linux.");
            let pull = detail.pull.as_mut().expect("it is there");
            (pull.title, pull.updated) = ("Fix the flaky checkout test".into(), NOW);
        });
        app.pulls.desk.turn("now-desk-text-field");
    }),
    ("harbor-pull-moved", |app| {
        upgrade(app, PullTab::Code);
        app.pulls.seen = Some("5eadbee1".into());
    }),
    ("harbor-pull-guide", |app| guided(app, true)),
    ("harbor-pull-guide-large", |app| {
        guided(app, true);
        app.pulls.desk.large = true;
    }),
    ("harbor-pull-guide-files", |app| {
        guided(app, true);
        app.go_to_stop(2);
        app.guides.open.insert("docs/build.md".into());
    }),
    ("harbor-pull-guide-old", |app| {
        guided(app, true);
        app.hear(News::Guide(address(app), Box::new(GuideNow { guide: Some(told("0ld")), run: None })));
        app.go_to_stop(1);
    }),
    ("harbor-pull-guide-none", |app| guided(app, false)),
    ("harbor-pull-guide-writing", |app| {
        guided(app, false);
        let run = GuideRun::Running { head: COMMIT.into(), since: NOW };
        app.hear(News::Guide(address(app), Box::new(GuideNow { guide: None, run: Some(run) })));
    }),
    ("harbor-pull-guide-failed", |app| {
        guided(app, false);
        let said = "Claude Code ended with 1: You've hit your limit. It resets at 16:00.".into();
        let run = GuideRun::Failed { head: COMMIT.into(), at: NOW, said };
        app.hear(News::Guide(address(app), Box::new(GuideNow { guide: None, run: Some(run) })));
        app.guides.details = true;
    }),
    ("harbor-pull-loading", |app| {
        listed(app);
        view(app, 17);
    }),
    ("harbor-pull-failed", |app| {
        listed(app);
        view(app, 17);
        let (project, number) = viewed(app);
        app.pull_detail_known(project, number, Err(Reason::NoForgeLogin.into()));
    }),
];

fn viewed(app: &App) -> (ProjectId, u64) {
    app.pulls.viewing.expect("it is in sight")
}

fn view(app: &mut App, number: u64) {
    let pull = all().into_iter().find(|it| it.number == number).expect("it is listed");
    let project = app.state.projects.values().find(|it| pull.url.split('/').nth(4) == Some(&it.name));
    let project = project.expect("it has a project").id;
    app.view_pull(project, number);
}

fn with_detail(app: &mut App, change: impl FnOnce(&mut PullDetail)) {
    let Pulls { detail: Some(Ok(detail)), .. } = &mut app.pulls else { panic!("it is there") };
    change(detail);
}

fn remark(id: &str, author: &str, at: Time, body: &str) -> Remark {
    Remark {
        id: id.into(),
        author: author.into(),
        at,
        body: body.into(),
        url: Some(format!("https://github.harbor.test/{id}")),
        can_react: true,
        ..Remark::default()
    }
}

fn check(name: &str, state: CheckState) -> Check {
    Check { name: name.into(), state, url: Some(JOB.into()), exact: None }
}

fn merge() -> Option<Box<MergeBox>> {
    let ways = vec![Merging::Squash, Merging::Merge, Merging::Rebase];
    Some(Box::new(MergeBox { state: MergeState::Clean, ways, ..MergeBox::default() }))
}

const CAN: PullCan = PullCan {
    comment: true,
    edit: true,
    close: true,
    reopen: true,
    draft: true,
    rerun: true,
    delete_branch: true,
    commits: true,
    revert: true,
    allow_runs: false,
    only_advises: false,
    artifacts: false,
    maintainers: None,
};

/// Somebody else's, which failed a check and a review.
fn upgrade(app: &mut App, tab: PullTab) {
    listed(app);
    view(app, 17);
    let (project, number) = viewed(app);
    let refused = Remark {
        review: Some(Reviewed::Refused),
        reviews: true,
        ..remark("r1", "mia-lindqvist", NOW - 4 * HOUR, "Please update the image build too.")
    };
    let said =
        remark("c1", "mia-lindqvist", NOW - 5 * HOUR, "The image build still uses Node 22, see the log.");
    let detail = PullDetail {
        body: "Moves the service and the CI images to Node 24.".into(),
        checks: vec![
            check("typecheck", CheckState::Failed),
            check("test", CheckState::Passed),
            check("bundle size", CheckState::Passed),
        ],
        remarks: vec![said, refused],
        labels: vec!["api".into()],
        merge: merge(),
        files: 1,
        commits: vec![PullCommit {
            id: COMMIT.into(),
            title: "Upgrade to Node 24".into(),
            author: "sam-okafor".into(),
            at: NOW - 30 * HOUR,
            added: 0,
            removed: 0,
        }],
        can: PullCan { edit: false, ..CAN },
        me: "alex-rivera".into(),
        ..PullDetail::default()
    };
    app.hear(News::PullDetail(project, number, Ok(detail)));
    app.show_pull_tab(tab);
    if tab == PullTab::Code {
        app.pulls.files.set_split(false);
        app.pull_diff_known(project, number, None, Ok(Changes { patch: PATCH.into(), ..Changes::default() }));
    }
}

/// What programs put beside it, with one of them open.
fn reported(app: &mut App, found: PullArtifacts, open: Option<u64>) {
    upgrade(app, PullTab::Summary);
    if let Some(Ok(detail)) = &mut app.pulls.detail {
        detail.can.artifacts = true;
    }
    app.show_pull_tab(PullTab::Artifacts);
    app.pulls.artifacts.known = Some(Ok(found));
    app.pulls.artifacts.open = open;
}

fn reports() -> PullArtifacts {
    let one = |number, name: &str, body: Option<ArtifactBody>| PullArtifact {
        number,
        name: name.into(),
        author: "harbor-ci".into(),
        commit: COMMIT.into(),
        body,
    };
    let size = "## Bundle size\n\n| File | Before | After |\n| --- | --- | --- |\n| app.js | 212 kB | 209 kB |\n\n\
                The image got **3 kB** smaller.";
    let page = "<!doctype html>\n<title>Coverage</title>\n<h1>Coverage</h1>\n<p>91.4 % of the lines, 0.2 more than before.</p>\n";
    let all = vec![
        one(1, "Bundle size", Some(ArtifactBody::Markdown(size.into()))),
        one(2, "Coverage", Some(ArtifactBody::Html(page.into()))),
        one(3, "Full test log", None),
    ];
    PullArtifacts { all, more: true }
}

/// The user's own, which is ready.
fn flaky(app: &mut App) {
    listed(app);
    view(app, 41);
    slept(app);
}

/// The same as a tab beside the thread that works on it.
fn beside(app: &mut App) {
    show(app, "Fix the flaky checkout test");
    app.open_own_pull();
    slept(app);
}

/// The pull request of the open thread as it is while its checks fail.
pub fn fails(app: &mut App) {
    let (thread, mut pull) = app.pull.clone().expect("it has one");
    let project = app.project().expect("it has a project");
    let checks: Vec<_> = [
        ("typecheck", CheckState::Passed),
        ("test (windows)", CheckState::Failed),
        ("test (linux)", CheckState::Passed),
        ("bundle size", CheckState::Pending),
    ]
    .map(|(name, state)| check(name, state))
    .into();
    pull.checks = Checks { passed: 2, failed: 1, pending: 1 };
    let number = pull.number;
    app.pulled(thread, Some(pull), false);
    app.hear(News::PullDetail(project, number, Ok(PullDetail { checks, ..PullDetail::default() })));
}

/// Its name and its description are being written anew.
fn rewrite(app: &mut App, title: &str, body: &str) {
    let name = app.viewed_pull().expect("it is there").title.clone();
    let said = app.pulls.known().expect("it is there").body.clone();
    for (field, now, words) in [(Field::Title, name, title), (Field::Body, said, body)] {
        app.pulls.desk.write(field.clone(), &now);
        *app.pulls.desk.words(&field) = TextEdit::new(words);
    }
}

/// What is known of the one that is in sight then.
fn slept(app: &mut App) {
    let (project, number) = viewed(app);
    let approved = Remark {
        review: Some(Reviewed::Approved),
        reviews: true,
        ..remark("r2", "sam-okafor", NOW - 51 * MINUTE, "Works here as well.")
    };
    let said = remark("c2", "sam-okafor", NOW - HOUR, "Nice find. This one failed for me twice last week.");
    let pull = all().into_iter().find(|it| it.number == number).map(Box::new);
    let detail = PullDetail {
        pull,
        body: "The test slept for 50 ms while its time limit was 45 ms.\n\n- Removes the sleep\n- Runs 200 times in a \
               row without a failure\n\nCloses #37"
            .into(),
        checks: ["typecheck", "test", "bundle size"].map(|it| check(it, CheckState::Passed)).into(),
        remarks: vec![said, approved],
        labels: vec!["bug".into()],
        merge: merge(),
        files: 1,
        can: CAN,
        me: "alex-rivera".into(),
        ..PullDetail::default()
    };
    app.hear(News::PullDetail(project, number, Ok(detail)));
}

/// Talks about lines, one of them settled, and reactions.
fn talks(detail: &mut PullDetail) {
    let on = |it: Remark| Remark { on: Some(("ci/image.yml".into(), 12)), reviews: true, ..it };
    let first = on(remark("t1", "mia-lindqvist", NOW - 6 * HOUR, "This one still says `node:22`."));
    let answer = Remark { can_edit: true, ..on(remark("t2", "alex-rivera", NOW - 5 * HOUR, "Good catch.")) };
    let settled = on(remark("t3", "mia-lindqvist", NOW - 7 * HOUR, "Is this file used at all?"));
    let talk = |id: &str, settled, remarks| Discussion {
        id: id.into(),
        path: "ci/image.yml".into(),
        line: 12,
        removed: false,
        settled,
        outdated: settled,
        remarks,
    };
    detail.discussions = vec![talk("d1", false, vec![first, answer]), talk("d2", true, vec![settled])];
    detail.remarks[0].reactions = vec![
        Reaction { kind: ReactionKind::ThumbsUp, count: 2, mine: true },
        Reaction { kind: ReactionKind::Eyes, count: 1, mine: false },
    ];
}

const BUILD: &str = "diff --git a/src/images/build.ts b/src/images/build.ts\n--- a/src/images/build.ts\n\
    +++ b/src/images/build.ts\n@@ -8,9 +8,13 @@ import { run } from \"../run\";\n \n export interface BuildOptions {\n   tag: string;\n\
    -  node: string;\n+  /** The major version, as in .node-version. */\n+  node: number;\n+  push?: boolean;\n }\n \n\
     \x20export async function build(options: BuildOptions) {\n-  await run(\"docker\", [\"build\", \"-t\", options.tag, \".\"]);\n\
    +  const base = `node:${options.node}-alpine`;\n+  const args = [\"build\", \"--build-arg\", `BASE=${base}`, \"-t\", options.tag, \".\"];\n\
    +  await run(\"docker\", args);\n }\n\
    diff --git a/docs/build.md b/docs/build.md\n--- a/docs/build.md\n+++ b/docs/build.md\n@@ -3,3 +3,3 @@\n \n\
    -The images use Node 22.\n+The images use the version in `.node-version`.\n \n";

/// The changed file as a whole.
fn build_file() -> String {
    let above = "import { join } from \"node:path\";\n\nimport { log } from \"../log\";\n\
                 import { run } from \"../run\";\n\nconst PATIENCE = 600_000;\n// What an image is made of.\n";
    let changed = BUILD.lines().skip_while(|it| !it.starts_with("@@")).skip(1);
    let changed = changed.take_while(|it| !it.starts_with("diff")).filter(|it| !it.starts_with('-'));
    let changed = changed.map(|it| format!("{}\n", it.get(1..).unwrap_or_default()));
    let below = "\nexport function folder(tag: string) {\n  return join(\"images\", tag);\n}\n";
    format!("{above}{}{below}", changed.collect::<String>())
}

fn address(app: &App) -> String {
    app.viewed_pull().expect("it is known").url.clone()
}

fn told(head: &str) -> Guide {
    let shown = |removed, from, to, caption: &str| Excerpt {
        path: "src/images/build.ts".into(),
        removed,
        from,
        to,
        caption: caption.into(),
    };
    let note = |line, title: &str, body: &str| Note {
        path: "src/images/build.ts".into(),
        line,
        title: title.into(),
        body: body.into(),
    };
    let covered = |path: &str, note: &str| Covered { path: path.into(), note: note.into() };
    let stops = vec![
        Stop {
            title: "One file says which Node is used".into(),
            summary: "Until now the version stood in three places. The service, the CI images and the docs \
                      now follow `.node-version`, so the next upgrade is one line."
                .into(),
            files: vec![covered(".node-version", "22 becomes 24")],
            ..Stop::default()
        },
        Stop {
            title: "The image build takes the version as a number".into(),
            summary:
                "`BuildOptions.node` was a string that nobody read. It is a number now and chooses the base \
                      image, so a build without it no longer compiles."
                    .into(),
            attention: Some(Attention {
                kind: Weighs::Contract,
                note:
                    "Every caller of `build` has to pass a number. Scripts outside of this repository break."
                        .into(),
            }),
            excerpts: vec![
                shown(false, 11, 13, "The options every caller passes"),
                shown(false, 17, 19, "How the base image is chosen"),
            ],
            notes: vec![
                note(
                    12,
                    "Only the major version",
                    "The images are tagged `node:24-alpine`, never with a patch version.",
                ),
                note(17, "Alpine stays", "The size of the image is why."),
            ],
            questions: vec!["Why is the version passed in and not read from `.node-version` here?".into()],
            ..Stop::default()
        },
        Stop {
            title: "Docs follow".into(),
            summary: "Checked that no other page names a version.".into(),
            files: vec![covered("docs/build.md", "names the file instead of the version")],
            ..Stop::default()
        },
    ];
    Guide { head: head.into(), at: NOW - 20 * MINUTE, writer: None, stops }
}

/// The user wants guides, and there is one if `written`.
fn guided(app: &mut App, written: bool) {
    let mut writes = super::writes();
    writes.writing.guides = true;
    app.writing = Some(writes);
    upgrade(app, PullTab::Guide);
    let (project, number) = viewed(app);
    let patch = format!("{PATCH}{BUILD}");
    let head = app.viewed_pull().expect("it is known").head.clone();
    app.pulls.seen = Some(head.clone());
    app.pull_diff_known(project, number, None, Ok(Changes { patch, ..Changes::default() }));
    let guide = written.then(|| told(&head));
    app.hear(News::Guide(address(app), Box::new(GuideNow { guide, run: None })));
    app.hear(News::PullFile(head, "src/images/build.ts".into(), Ok(Some(build_file()))));
    if written {
        app.go_to_stop(1);
    }
}

/// A comment is being written, and the forge has found what may be meant.
fn completing(app: &mut App, words: &str, what: Suggest) {
    flaky(app);
    app.pulls.composing = true;
    app.pulls.comment = TextEdit::new(words);
    app.pulls.comment.focused = true;
    let person = |login: &str, name: &str| Person { login: login.into(), name: name.into() };
    let reference = |number, title: &str, pull, state| Reference { number, title: title.into(), pull, state };
    let mut found = Suggested::default();
    if what == Suggest::People {
        found.people = vec![person("mara", "Mara Lind"), person("tomas", "Tomas Berg"), person("emil", "")];
    } else {
        found.references = vec![
            reference(41, "Dark mode for the notes editor", true, PullState::Open),
            reference(38, "Export notes as CSV", true, PullState::Merged),
            reference(35, "Notes lose their order after a sync", false, PullState::Open),
            reference(29, "The checkout test is flaky", false, PullState::Closed),
        ];
    }
    let project = viewed(app).0;
    app.suggested(project, what, "", Ok(found));
}
