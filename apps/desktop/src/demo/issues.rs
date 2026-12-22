//! The issues of the made-up projects in [`harbor`](super::harbor).

use crucible_proto::*;
use rune::{PointerPress, TextEdit, Tx};

use super::harbor::{HOUR, seed, show};
use super::{NOW, Scene};
use crate::app::App;
use crate::link::{IssuesFound, News};
use crate::palette::View;
use crate::tabs::Tab;

pub const SCENES: &[Scene] = &[
    ("harbor-issues", listed),
    ("harbor-issues-filter", |app| {
        listed(app);
        app.open_issue_filters();
    }),
    ("harbor-issues-typed", |app| {
        listed(app);
        app.want_issues(|page| page.words = "offline logger".into());
        answer(app, &[], false);
    }),
    ("harbor-issues-more", |app| {
        seed(app);
        app.show_issues();
        answer(app, &all(), true);
    }),
    ("harbor-issues-elsewhere", |app| {
        seed(app);
        let engine = IssueSource { service: Service::Linear, account: String::new(), place: "ENG".into() };
        let project =
            app.state.projects.values_mut().find(|it| it.name == "harbor-api").expect("it is there");
        project.issues = Some(engine.clone());
        let id = project.id;
        app.show_issues();
        let mut all = all();
        for it in all.iter_mut().filter(|it| it.url.contains("harbor-api")) {
            (it.key, it.url) = ("ENG-16".into(), "https://linear.app/harbor-api/issue/ENG-16".into());
        }
        answer(app, &all, false);
        let place = |source, name: &str| IssuePlace { source, name: name.into() };
        let web = IssueSource { service: Service::Jira, account: String::new(), place: "WEB".into() };
        app.issue_places_known(id, vec![place(engine, "Engine"), place(web, "Website")]);
    }),
    ("harbor-issues-loading", |app| {
        seed(app);
        app.show_issues();
    }),
    ("harbor-issues-failed", |app| {
        seed(app);
        app.show_issues();
        for (of, asked) in app.asked_issues() {
            app.hear(News::Issues(of, asked, Err(Reason::NoForgeLogin.into())));
        }
    }),
    ("harbor-issues-stale", |app| {
        listed(app);
        for (of, asked) in app.asked_issues() {
            app.hear(News::Issues(of, asked, Err(Reason::NoForgeLogin.into())));
        }
    }),
    ("harbor-issues-hidden", |app| {
        listed(app);
        let every = app.state.projects.keys().copied().collect();
        app.want_issues(|page| page.hidden = every);
    }),
    ("harbor-issue", notes),
    ("harbor-issue-more", happened),
    ("harbor-issue-below", |app| {
        happened(app);
        app.issues.desk.turn("description");
        app.issues.comment = TextEdit::new("The branch works for me.");
    }),
    ("harbor-issue-state", |app| {
        notes(app);
        app.issues.states.open();
    }),
    ("harbor-issue-failed", |app| {
        listed(app);
        let project = view(app, 44);
        let of = app.issues_of(project);
        app.hear(News::IssueDetail(of, 44, Err(Reason::NoForgeLogin.into())));
    }),
    ("harbor-issue-loading", |app| {
        listed(app);
        view(app, 44);
    }),
    ("harbor-issues-tab", beside),
    ("harbor-issue-tab", |app| {
        beside(app);
        let project = app.project().expect("it has one");
        app.visit_issue(project, 44);
        lost(app);
    }),
    ("harbor-links", linked),
    ("harbor-links-none", |app| {
        show(app, "Rewrite the quickstart guide");
        app.show_beside(Tab::Links);
    }),
    ("harbor-links-menu", |app| {
        linked(app);
        app.open_link_menu(PointerPress { x: 900.0, y: 260.0 });
    }),
    ("harbor-links-pull", |app| {
        linked(app);
        app.demo_linking("https://github.harbor.test/harbor-notes/harbor");
    }),
    ("harbor-link-thread", |app| {
        linked(app);
        app.show_issues();
        let project = view(app, 44);
        lost(app);
        let link = LinkKey { project, issue: true, number: 44 };
        app.open_palette(Some(View::LinkTo(link)), &mut Tx::default());
    }),
    ("harbor-issue-new", |app| {
        listed(app);
        write(app);
    }),
    ("harbor-issue-new-filled", |app| {
        listed(app);
        write(app);
        let new = app.issues.creating.as_mut().expect("it is being written");
        new.title = TextEdit::new("Notes with a slash in the title cannot be opened");
        new.body =
            TextEdit::new("Open a note called `a/b`.\n\n- The page stays *empty*\n- Nothing is logged");
        (new.preview, new.labels) = (true, vec!["bug".into(), "editor".into()]);
        new.templates = vec![IssueTemplate { name: "Bug report".into(), ..IssueTemplate::default() }];
        new.failed = Some(Reason::NoForgeLogin.into());
    }),
];

pub fn listed(app: &mut App) {
    seed(app);
    app.show_issues();
    answer(app, &all(), false);
}

fn write(app: &mut App) {
    let project = app.state.projects.values().find(|it| it.name == "harbor").expect("it is there").id;
    app.issues.creating = Some(crate::issues::Creating::of(project));
}

/// What the trackers say to all that was asked, each project with its own.
fn answer(app: &mut App, all: &[Issue], more: bool) {
    for (of, asked) in app.asked_issues() {
        let name = &app.state.projects[&of.project].name;
        if !name.starts_with("harbor") {
            app.hear(News::Issues(of, asked, Err(Reason::NoForge.into())));
            continue;
        }
        let own = |it: &&Issue| it.url.split('/').any(|it| it == name);
        let issues = all.iter().filter(own).cloned().collect();
        app.hear(News::Issues(of, asked, Ok(IssuesFound { issues, more })));
    }
}

fn all() -> Vec<Issue> {
    let tag = |name: &str, color| Label { name: name.into(), color: Some(color), about: String::new() };
    let issue = |repository: &str, number: u64, title: &str, author: &str, tags: Vec<Label>| Issue {
        number,
        title: title.into(),
        url: format!("https://github.harbor.test/harbor-notes/{repository}/issues/{number}"),
        author: author.into(),
        labels: tags.iter().map(|it| it.name.clone()).collect(),
        tags,
        ..Issue::default()
    };
    vec![
        Issue {
            assignees: vec!["alex-rivera".into()],
            comments: 2,
            created: Some(NOW - 26 * HOUR),
            updated: Some(NOW - 2 * HOUR),
            ..issue(
                "harbor",
                44,
                "Notes typed offline are lost on reload",
                "sam-okafor",
                vec![tag("bug", 0xd7_3a_4a)],
            )
        },
        Issue {
            created: Some(NOW - 9 * HOUR),
            updated: Some(NOW - 9 * HOUR),
            ..issue(
                "harbor",
                43,
                "The selection colour is hard to see in dark mode",
                "mia-lindqvist",
                vec![tag("editor", 0x53_19_e7), tag("good first issue", 0x70_57_ff)],
            )
        },
        Issue {
            assignees: vec!["sam-okafor".into()],
            comments: 1,
            created: Some(NOW - 50 * HOUR),
            updated: Some(NOW - 30 * HOUR),
            ..issue(
                "harbor-api",
                16,
                "Search answers slowly for short queries",
                "alex-rivera",
                vec![tag("api", 0x000e_8a16)],
            )
        },
        Issue {
            assignees: vec!["alex-rivera".into()],
            created: Some(NOW - 60 * HOUR),
            updated: Some(NOW - 50 * HOUR),
            ..issue(
                "harbor",
                37,
                "Checkout test fails once in ten runs",
                "sam-okafor",
                vec![tag("bug", 0xd7_3a_4a)],
            )
        },
    ]
}

fn view(app: &mut App, number: u64) -> ProjectId {
    let project = app.state.projects.values().find(|it| it.name == "harbor").expect("it is there").id;
    app.view_issue(project, number);
    project
}

fn notes(app: &mut App) {
    listed(app);
    view(app, 44);
    lost(app);
}

/// The list and one of them as tabs beside a thread of the project.
fn beside(app: &mut App) {
    show(app, "Sync offline edits on reconnect");
    app.show_beside(Tab::Issues);
    answer(app, &all(), false);
}

/// The thread is linked to two pull requests and to an issue.
fn linked(app: &mut App) {
    show(app, "Sync offline edits on reconnect");
    let project = app.project().expect("it has one");
    let pulls = super::pulls::all().into_iter().filter(|it| [42, 38].contains(&it.number));
    let issues = all().into_iter().filter(|it| it.number == 44);
    let pulls = pulls.map(|it| LinkedItem::Pull(Box::new(it)));
    let items = pulls.chain(issues.map(|it| LinkedItem::Issue(Box::new(it))));
    let links: Vec<_> = items.map(|item| Linked { project, item, at: NOW - HOUR }).collect();
    let thread = app.open.and_then(|it| app.state.threads.get_mut(&it)).expect("one is open");
    thread.links = links;
    app.show_beside(Tab::Links);
}

/// What is known of the one that is in sight.
fn lost(app: &mut App) {
    let of = app.issues_of(app.issues.viewing.expect("it is in sight").0);
    app.hear(News::IssueDetail(of, 44, Ok(detail())));
}

fn detail() -> IssueDetail {
    let remark = |id: &str, author: &str, body: &str, hours| Remark {
        author: author.into(),
        at: NOW - hours * HOUR,
        body: body.into(),
        id: id.into(),
        url: Some(format!("https://github.harbor.test/harbor-notes/harbor/issues/44#{id}")),
        can_react: true,
        ..Remark::default()
    };
    let issue = all().into_iter().find(|it| it.number == 44).expect("it is there");
    IssueDetail {
        issue: Some(Box::new(issue)),
        body: "1. Turn the network off\n2. Type a note\n3. Reload the page\n\n\
            The note is gone. It should stay and sync later."
            .into(),
        remarks: vec![
            remark("c1", "mia-lindqvist", "I can confirm this on Firefox too.", 4),
            remark("c2", "alex-rivera", "I have a branch that queues edits in IndexedDB.", 3),
        ],
        about: Some(Box::new(Remark { can_react: true, ..Remark::default() })),
        can: IssueCan { duplicate: true, describe: true, give: true, ..IssueCan::default() },
        ..IssueDetail::default()
    }
}

/// The same with all that can belong to one.
fn happened(app: &mut App) {
    notes(app);
    let event = |kind, by: &str, hours, what: &str| IssueEvent {
        kind,
        by: by.into(),
        at: NOW - hours * HOUR,
        what: what.into(),
        url: None,
    };
    let link = |number, title: &str, closed| IssueLink {
        number,
        title: title.into(),
        closed,
        ..IssueLink::default()
    };
    let pull = |number, title: &str, state, closes| IssuePull {
        number,
        title: title.into(),
        url: format!("https://github.harbor.test/harbor-notes/harbor/pull/{number}"),
        repository: "harbor-notes/harbor".into(),
        state,
        closes,
    };
    let mut detail = detail();
    detail.kind = Some("Bug".into());
    detail.pulls = vec![
        pull(45, "Queue edits while offline", PullState::Draft, true),
        pull(40, "Keep the service worker alive", PullState::Merged, false),
    ];
    detail.parent = Some(link(30, "Work without a network", false));
    detail.parts = vec![
        link(46, "Store edits in IndexedDB", true),
        link(47, "Say when notes are not synced yet", false),
    ];
    detail.events = vec![
        event(Happened::Labeled, "sam-okafor", 25, "bug"),
        event(Happened::Assigned, "sam-okafor", 24, "alex-rivera"),
        event(Happened::Renamed, "mia-lindqvist", 20, "Notes typed offline are lost on reload"),
        event(Happened::Closed, "sam-okafor", 10, "not planned"),
        event(Happened::Reopened, "sam-okafor", 9, ""),
        IssueEvent {
            url: Some("https://github.harbor.test/harbor-notes/harbor/pull/45".into()),
            ..event(Happened::Referenced, "alex-rivera", 2, "harbor#45")
        },
    ];
    let of = app.issues_of(app.issues.viewing.expect("it is open").0);
    app.hear(News::IssueDetail(of, 44, Ok(detail)));
}
