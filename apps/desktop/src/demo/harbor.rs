//! Four made-up projects with a thread in every state. `cargo xtask bilder` holds each of these scenes against
//! the picture of the same content in the app it is modelled on, so words and times are the same there.

use crucible_proto::*;
use rune::{Mods, PointerPress, TextEdit, Tx};

use super::{MINUTE, NOW, Scene, overview, picture, plain};
use crate::app::{App, Setup};
use crate::choice::Of;
use crate::link::{News, PullsAsked, PullsFound};
use crate::palette::View;
use crate::reviews::Weight;
use crate::settings::Page;
use crate::sidebar::Submenu;
use crate::stash::Stashed;
use crate::tabs::Tab;
use crate::terminals::{Group, Rack};
use crucible_client::Update;

pub const HOUR: Time = 60 * MINUTE;
const DAY: Time = 24 * HOUR;

/// What the thread that syncs edits has changed.
pub(super) const PATCH: &str = include_str!("harbor.patch");

fn at_page(app: &mut App, page: Page) {
    seed(app);
    app.page = Some(page);
}

pub const SCENES: &[Scene] = &[
    ("harbor", |app| show(app, "Sync offline edits on reconnect")),
    ("harbor-rail", |app| {
        show(app, "Sync offline edits on reconnect");
        app.go_in_rail(app.project());
    }),
    ("harbor-rail-icons", |app| {
        show(app, "Sync offline edits on reconnect");
        app.go_in_rail(app.project());
        let icons = [
            r##"<rect width="64" height="64" rx="14" fill="#f3f2ec"/><circle cx="25" cy="32" r="13" fill="#2455e6"/>
                <circle cx="39" cy="32" r="13" fill="#2fd5c0" fill-opacity=".85"/>"##,
            r##"<linearGradient id="a" x2="0" y2="1"><stop stop-color="#3a3f4a"/><stop offset="1" stop-color="#0c0d11"/>
                </linearGradient><rect x="1" y="1" width="62" height="62" rx="14" fill="url(#a)" stroke="#8a8f99"/>
                <rect x="13" y="28" width="38" height="22" rx="5" fill="#eceef2"/>
                <rect x="19" y="17" width="26" height="8" rx="3" fill="#9aa0ac"/>"##,
            r##"<linearGradient id="a" x2="0" y2="1"><stop stop-color="#ff8a5c"/><stop offset="1" stop-color="#d13a00"/>
                </linearGradient><rect width="64" height="64" fill="url(#a)"/><path d="M8 0v64M24 0v64M40 0v64M56 0v64
                M0 8h64M0 24h64M0 40h64M0 56h64" stroke="#ffc49a" stroke-opacity=".5"/>
                <path d="M17 12h30v40H17z M26 22v20h12V22z" fill="#fff" fill-rule="evenodd"/>"##,
            r##"<path d="M32 6 58 54H6z" fill="#8b5cf6"/>"##,
        ];
        let roots: Vec<_> = app.state.projects.values().map(|it| it.root.clone()).collect();
        for (at, (root, icon)) in roots.iter().zip(icons).enumerate() {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{icon}</svg>"#);
            app.emblems.show(root, Some(super::previews::kept(&format!("icon-{at}.svg"), svg.as_bytes())));
        }
    }),
    ("harbor-rail-alone", |app| {
        show(app, "Sync offline edits on reconnect");
        app.go_in_rail(app.project());
        app.sidebar = false;
    }),
    ("harbor-work", |app| {
        show(app, "Sync offline edits on reconnect");
        app.chat.open_all();
    }),
    ("harbor-strain", |app| {
        show(app, "Sync offline edits on reconnect");
        super::full(app);
        app.strains.open = true;
    }),
    ("harbor-code", |app| show(app, "Fix the flaky checkout test")),
    ("harbor-subagents", |app| {
        show(app, "Sync offline edits on reconnect");
        let open = app.open.expect("just shown");
        let named = |app: &App, title: &str| {
            app.state.threads.values().find(|it| it.title == title).expect("it is one of the threads").id
        };
        for title in ["Dark mode for the notes editor", "Upgrade to Node 24", "Rewrite the quickstart guide"]
        {
            app.tasks.insert(named(app, title), open);
        }
        let node = named(app, "Upgrade to Node 24");
        app.tasks.insert(named(app, "Rate limit the public search endpoint"), node);
        app.show_beside(crate::tabs::Tab::Subagents);
    }),
    ("harbor-diagram", diagram),
    ("harbor-diagram-large", |app| {
        diagram(app);
        app.enlarged_diagram = Some(SYNC_DRAWN.into());
    }),
    ("harbor-math", formulas),
    ("harbor-callouts", callouts),
    ("harbor-side", |app| side_chat(app, false)),
    ("harbor-side-asked", |app| side_chat(app, true)),
    ("harbor-quote", quoted),
    ("harbor-quote-comment", |app| {
        quoted(app);
        app.comment_on(app.open, 0);
    }),
    ("harbor-approval", |app| show(app, "Rate limit the public search endpoint")),
    ("harbor-question", |app| show(app, "Speed up zsh startup")),
    ("harbor-plan", |app| show(app, "Cache search results")),
    ("harbor-drop", |app| {
        show(app, "Sync offline edits on reconnect");
        app.dropping = true;
    }),
    ("harbor-naming", |app| {
        show(app, "Sync offline edits on reconnect");
        app.mentioning = true;
    }),
    ("harbor-plan-save", |app| {
        show(app, "Cache search results");
        let id = app.asked().map(|it| it.id);
        id.into_iter().for_each(|it| app.ask_where_to_save(it));
    }),
    ("harbor-working", |app| show(app, "Dark mode for the notes editor")),
    ("harbor-failed", |app| show(app, "Upgrade to Node 24")),
    ("harbor-beneath", |app| {
        show(app, "Dark mode for the notes editor");
        let open = app.open.expect("it is shown");
        for title in ["Rate limit the public search endpoint", "Speed up zsh startup"] {
            let child = app.state.threads.values().find(|it| it.title == title).map(|it| it.id);
            app.tasks.extend(child.map(|it| (it, open)));
        }
    }),
    ("harbor-drifted", |app| {
        show(app, "Sync offline edits on reconnect");
        let open = app.open.expect("it is shown");
        let project = app.thread().and_then(|it| it.project).expect("it belongs to a project");
        let root = app.state.projects[&project].root.clone();
        let thread = app.state.threads.get_mut(&open).expect("it is shown");
        (thread.branch, thread.workdir, thread.ran_on) = (None, root, Some("crucible/offline-sync".into()));
        app.draft_mut().insert("Go on with the next step");
    }),
    ("harbor-background", |app| background(app, 1)),
    ("harbor-backgrounds", |app| background(app, 3)),
    ("harbor-pill-commands", |app| {
        background(app, 3);
        let tasks =
            &mut app.open.and_then(|it| app.state.threads.get_mut(&it)).expect("it is shown").background;
        tasks.remove(1);
        tasks[0].title = "Wait until the staging database has taken every migration".into();
        tasks[1].title = "Install the browsers for the tests".into();
        app.pill_open = true;
    }),
    ("harbor-pill", |app| {
        background(app, 3);
        let tasks = app.thread().map(|it| it.background.clone()).unwrap_or_default();
        show(app, "Dark mode for the notes editor");
        let thread = app.open.and_then(|it| app.state.threads.get_mut(&it)).expect("it is shown");
        thread.background = tasks;
        app.pill_open = true;
    }),
    ("harbor-pill-agents", |app| {
        show(app, "Dark mode for the notes editor");
        let open = app.open.expect("it is shown");
        let titles = [
            "Sync offline edits on reconnect",
            "Upgrade to Node 24",
            "Rewrite the quickstart guide",
            "Rate limit the public search endpoint",
            "Cache search results",
        ];
        for title in titles {
            let child = app.state.threads.values().find(|it| it.title == title).map(|it| it.id);
            if let Some(turn) = child.and_then(|it| app.state.turns.get_mut(&it)) {
                (turn.started, turn.ended) = (NOW - 90_000, turn.ended.map(|_| NOW - 20_000));
            }
            app.tasks.extend(child.map(|it| (it, open)));
        }
        app.state.requests.clear();
        app.pill_open = true;
    }),
    ("harbor-short-answers", |app| {
        show(app, "Speed up zsh startup");
        let request = app.asked().map(|it| it.id).expect("it asks something");
        if let Some(RequestKind::Question { questions }) =
            app.state.requests.get_mut(&request).map(|it| &mut it.kind)
        {
            questions.truncate(1);
            questions[0].text = "Shall I keep the old completion cache?".into();
            questions[0].options = ["Yes", "No", "Only today"].map(|it| choice(it, "")).to_vec();
        }
    }),
    ("harbor-turn-done", |app| {
        show(app, "Sync offline edits on reconnect");
        app.end_seen();
    }),
    ("harbor-too-long", |app| {
        show(app, "Sync offline edits on reconnect");
        app.rewrite("All of the log. ".repeat(8_000));
    }),
    ("harbor-pasted-file", |app| {
        show(app, "Sync offline edits on reconnect");
        app.attached.entry(app.open).or_default().files =
            vec![crate::attach::plain("pasted-text.txt".as_ref())];
        app.became_file = Some((app.open, "pasted-text.txt".into()));
    }),
    ("harbor-ending", super::usage::ending),
    ("harbor-expects", |app| {
        background(app, 3);
        // The list says it of a thread that is not open.
        app.open =
            app.state.threads.values().find(|it| it.title == "Fix the flaky checkout test").map(|it| it.id);
    }),
    ("harbor-goal", goal),
    ("harbor-page", |app| drop(page(app))),
    ("harbor-page-coming", |app| drop(page_on_its_way(app))),
    ("harbor-page-full", |app| {
        let page = page(app);
        app.enlarged_page = Some(crate::html::Enlarged { page, zoom: 100 });
    }),
    ("harbor-clear", |app| {
        show(app, "Dark mode for the notes editor");
        app.clear_session();
    }),
    ("harbor-sent", sent),
    ("harbor-pictured", pictured),
    ("harbor-given", given),
    ("harbor-played", played),
    ("harbor-played-large", played_large),
    ("harbor-new", |app| seed(app)),
    ("harbor-empty", |app| {
        seed(app);
        (app.state.threads, app.state.projects, app.project) = Default::default();
    }),
    ("harbor-new-project", |app| {
        seed(app);
        app.offer(Of::Projects, &mut Tx::default());
    }),
    ("harbor-new-folder", |app| {
        seed(app);
        app.folders = true;
    }),
    ("harbor-new-shared", |app| {
        seed(app);
        app.share_tree();
        app.folders = true;
    }),
    ("harbor-new-branch", |app| {
        seed(app);
        app.offer(Of::Branches, &mut Tx::default());
    }),
    ("harbor-new-pull", |app| {
        seed(app);
        app.offer(Of::Branches, &mut Tx::default());
        app.search_choices("#41");
    }),
    ("harbor-checkout", |app| {
        seed(app);
        app.start_checkout("41", &mut Tx::default());
        super::pulls::tell(app, 41);
    }),
    ("harbor-checkout-waits", |app| {
        seed(app);
        app.start_checkout("41", &mut Tx::default());
    }),
    ("harbor-palette", |app| {
        show(app, "Sync offline edits on reconnect");
        app.toggle_palette(&mut Tx::default());
    }),
    ("harbor-recent", |app| {
        show(app, "Sync offline edits on reconnect");
        app.show_recent();
    }),
    ("harbor-palette-search", |app| {
        show(app, "Sync offline edits on reconnect");
        super::looking_for(app, "sync");
        let line = |title, own, text: &str| {
            Some(SaidLine { thread: titled(app, title)?, item: ItemId::new(), text: text.into(), own })
        };
        let lines = [
            line("Publish the handbook", true, "…the handbook once the sync page is ready."),
            line("Fix the flaky checkout test", false, "…Nothing in total is asynchronous. The wait can go."),
        ];
        let lines = lines.into_iter().flatten().collect();
        app.palette_found("sync".into(), crucible_proto::Said { lines, cut: false });
    }),
    ("harbor-palette-projects", |app| {
        seed(app);
        app.open_palette(Some(View::Where), &mut Tx::default());
    }),
    ("harbor-welcome", super::welcome),
    ("harbor-add-project", |app| {
        show(app, "Sync offline edits on reconnect");
        app.add_project_from(&mut Tx::default());
    }),
    ("harbor-add-hosts", |app| {
        show(app, "Sync offline edits on reconnect");
        app.state.repos.offered = HostKind::ALL.into_iter().map(|it| (it, true)).collect();
        app.add_project_from(&mut Tx::default());
    }),
    ("harbor-add-folder", |app| {
        show(app, "Sync offline edits on reconnect");
        app.state.defaults.folder = super::PROJECTS.into();
        app.open_palette(Some(View::Folder), &mut Tx::default());
        super::listed(app, ["fieldnotes", "harbor", "harbor-api"]);
    }),
    ("harbor-add-name", |app| {
        show(app, "Sync offline edits on reconnect");
        app.state.defaults.folder = super::PROJECTS.into();
        app.open_palette(Some(View::Name), &mut Tx::default());
        if let Some(palette) = &mut app.palette {
            palette.search = TextEdit::new("lighthouse");
        }
    }),
    ("harbor-add-private", |app| {
        show(app, "Sync offline edits on reconnect");
        app.state.defaults.folder = super::PROJECTS.into();
        app.state.repos.offered = HostKind::ALL.into_iter().map(|it| (it, true)).collect();
        app.open_palette(Some(View::Name), &mut Tx::default());
        let host = |kind, name: &str, account: Option<&str>| ForgeHost {
            kind,
            name: name.into(),
            account: account.map(str::to_owned),
        };
        app.hosts_for_project(&[
            host(HostKind::Github, "github.com", Some("mira")),
            host(HostKind::Gitlab, "gitlab.com", Some("mira")),
        ]);
        if let Some(palette) = &mut app.palette {
            palette.search = TextEdit::new("lighthouse");
        }
    }),
    ("harbor-add-lookup", |app| {
        show(app, "Sync offline edits on reconnect");
        app.open_palette(Some(View::Address(Some(HostKind::Github))), &mut Tx::default());
        if let Some(palette) = &mut app.palette {
            palette.search = TextEdit::new("harbor/docs");
            palette.adding.reaching = Some("https://github.com/harbor/docs.git".into());
        }
    }),
    ("harbor-add-copy", |app| {
        show(app, "Sync offline edits on reconnect");
        super::copying(app, "https://github.com/harbor/docs.git", ["fieldnotes", "harbor", "harbor-api"]);
    }),
    ("harbor-go-to-file", |app| {
        show(app, "Sync offline edits on reconnect");
        app.go_to_file(&mut Tx::default());
        let place = TerminalPlace::Thread { thread: app.open.expect("just shown") };
        app.mentionable(place, PATHS.map(str::to_owned).to_vec());
        if let Some(palette) = &mut app.palette {
            palette.search = TextEdit::new("src");
        }
    }),
    ("harbor-palette-themes", |app| {
        show(app, "Sync offline edits on reconnect");
        app.open_palette(Some(View::Themes), &mut Tx::default());
    }),
    ("harbor-diff", |app| diff(app, false)),
    ("harbor-diff-open", |app| diff(app, true)),
    ("harbor-diff-tree", |app| {
        diff(app, true);
        app.review.set_aside(crucible_diff::Aside { tree: true, ..Default::default() });
    }),
    ("harbor-diff-split", |app| {
        diff(app, false);
        app.panel.maximized = true;
        app.review.set_split(true);
        app.review.go_to(1, &mut Tx::default());
    }),
    ("harbor-files-tab", |app| files(app, None)),
    ("harbor-file", |app| files(app, Some("src/queue.ts"))),
    ("harbor-terminal", |app| {
        let id = one_terminal(app);
        app.type_in(id, &mut Tx::default());
        super::write(app, id, PROMPT);
    }),
    ("harbor-panel", |app| {
        show(app, "Sync offline edits on reconnect");
        app.toggle_beside();
    }),
    ("harbor-panel-terminal", |app| {
        let id = one_terminal(app);
        let beside = vec![Group { ids: vec![id], active: id, stacked: false }];
        let place = app.terminal_place().expect("it was shown");
        app.racks = vec![Rack::of_groups(place, Vec::new(), beside)];
        app.look_at_terminal();
        app.type_in(id, &mut Tx::default());
        super::write(app, id, PROMPT);
    }),
    ("harbor-settings", |app| {
        seed(app);
        app.page = Some(Page::Appearance);
    }),
    ("harbor-general", |app| at_page(app, Page::General)),
    ("harbor-chat", |app| at_page(app, Page::Chat)),
    ("harbor-diffs", |app| at_page(app, Page::Diffs)),
    ("harbor-keys", |app| at_page(app, Page::Shortcuts)),
    ("harbor-threads", |app| at_page(app, Page::Threads)),
    ("harbor-browser", |app| at_page(app, Page::Browser)),
    ("harbor-machines", |app| at_page(app, Page::Machines)),
    ("harbor-projects", |app| {
        at_page(app, Page::Projects);
        let project = app.state.projects.values().find(|it| it.name == "harbor-api").map(|it| it.id);
        app.show_scope(project);
    }),
    ("harbor-source-control", |app| at_page(app, Page::SourceControl)),
    ("harbor-worktrees", |app| at_page(app, Page::Storage)),
    ("harbor-archived", |app| at_page(app, Page::Archive)),
    ("harbor-about", |app| at_page(app, Page::About)),
    ("harbor-settings-rows", |app| {
        seed(app);
        app.page = Some(Page::Appearance);
        app.arrange_rows();
    }),
    ("harbor-settings-details", |app| {
        seed(app);
        app.page = Some(Page::Appearance);
        app.add_program("Windows Terminal", "wt -d .");
        app.shape_details();
    }),
    ("harbor-details-own", |app| {
        show(app, "Sync offline edits on reconnect");
        app.settings.face = crate::info::face::Face {
            width: crate::info::face::Width::Wide,
            bare: true,
            signs: true,
            ..Default::default()
        };
    }),
    ("harbor-environments", |app| {
        seed(app);
        app.page = Some(crate::settings::Page::Environments);
    }),
    ("harbor-access", |app| {
        seed(app);
        app.daemon.version = Some("0.1.13".into());
        app.page = Some(crate::settings::Page::Access);
    }),
    ("harbor-details", |app| {
        show(app, "Sync offline edits on reconnect");
        super::branches::all_details(app);
    }),
    ("harbor-details-git", |app| {
        show(app, "Sync offline edits on reconnect");
        app.details.git.open();
    }),
    ("harbor-details-checks", |app| {
        show(app, "Fix the flaky checkout test");
        super::pull::fails(app);
        app.details.own.list();
    }),
    ("harbor-details-resolve", |app| {
        show(app, "Fix the flaky checkout test");
        super::pull::fails(app);
        app.pull.as_mut().expect("it has one").1.conflicts = true;
    }),
    ("harbor-details-open", |app| {
        show(app, "Sync offline edits on reconnect");
        app.editor_menu.open();
    }),
    ("harbor-details-script", |app| {
        show(app, "Sync offline edits on reconnect");
        app.action_menu.open();
    }),
    ("harbor-details-branch", |app| {
        show(app, "Sync offline edits on reconnect");
        app.offer(Of::Beside, &mut Tx::default());
    }),
    ("harbor-writing", |app| writing(app, Page::Threads, |_| {})),
    ("harbor-commits", |app| writing(app, Page::SourceControl, |_| {})),
    ("harbor-commits-own", |app| {
        writing(app, Page::SourceControl, |it| {
            (it.style, it.forge_writer) = (Style::Own, super::writes().writer);
        });
    }),
    ("harbor-commits-project", |app| {
        writing(app, Page::SourceControl, |_| {});
        app.scope = crate::overview::projects(app).first().map(|it| it.id);
        app.change_own_writing(|it| {
            it.style = Some(Style::Own);
            it.style_words = Some("One line, in the present tense.".into());
        });
    }),
    ("harbor-commits-guides", |app| {
        writing(app, Page::SourceControl, |it| {
            (it.guides, it.guide_writer) = (true, super::writes().writer);
        });
    }),
    ("harbor-branches", |app| writing(app, Page::Storage, |_| {})),
    ("harbor-branches-kind", |app| writing(app, Page::Storage, |it| it.naming = Naming::Kind)),
    ("harbor-branches-own", |app| writing(app, Page::Storage, |it| it.naming = Naming::Own)),
    ("harbor-trees", |app| {
        writing(app, Page::Storage, |_| {});
        (app.folds.creation, app.folds.clearing) = (true, true);
        let news = |name: &str, bytes, kept: Option<Reason>| Tidied {
            at: NOW - 5 * HOUR,
            path: format!("/data/worktrees/harbor/{name}"),
            bytes,
            kept: kept.map(Failure::from),
        };
        app.storage.tidied =
            vec![news("export-csv", 0, Some(Reason::Unsaved)), news("dark-mode", 812_000_000, None)];
        app.storage.cleared = Some(Cleared { at: NOW - 5 * HOUR, removed: 1, kept: 1, bytes: 812_000_000 });
        app.folds.last_run = true;
        app.state.trees.clearing = Clearing { deleted: true, idle: Some(14), ..Clearing::default() };
    }),
    ("harbor-trees-project", |app| {
        writing(app, Page::Storage, |_| {});
        let project = app.state.projects.values().find(|it| it.name == "harbor").map(|it| it.id);
        app.show_scope(project);
        let rules = Clearing { merged: true, ..Clearing::default() };
        if let Some(project) = project {
            app.change_own_trees(project, |it| {
                (it.remote, it.clearing) = (Some(false), Some(OwnClearing::Rules(rules)));
            });
        }
    }),
    ("harbor-hover", |app| {
        show(app, "Sync offline edits on reconnect");
        app.list.pointed = titled(app, "Fix the flaky checkout test");
    }),
    // The pointer rests on the number of a pull request, and in the other on that of an issue.
    ("harbor-number", |app| numbered(app, "#41")),
    ("harbor-number-issue", |app| numbered(app, "#44")),
    ("harbor-number-full", |app| {
        numbered(app, "#41");
        let project = app.project().expect("it has one");
        let pull = crucible_proto::Pull {
            number: 90,
            title: "Count what goes on in whole seconds".into(),
            state: PullState::Merged,
            author: "a-contributor-with-a-long-name-that-goes-on".into(),
            branch: "look/whole-seconds-in-every-single-row-of-the-list".into(),
            checks: crucible_proto::Checks { passed: 3, ..Default::default() },
            added: 44,
            removed: 31,
            updated: app.now.saturating_sub(6 * 3_600_000),
            ..Default::default()
        };
        let detail = crucible_proto::PullDetail { pull: Some(Box::new(pull)), ..Default::default() };
        app.hear(News::PullDetail(project, 90, Ok(detail)));
        app.peek_at(crucible_kit::Link::Number("#90".into()), [560.0, 400.0, 28.0, 20.0]);
    }),
    ("harbor-hover-warns", |app| {
        one_terminal(app);
        let open = app.open.expect("it is shown");
        let project = app.thread().and_then(|it| it.project).expect("it belongs to a project");
        let root = app.state.projects[&project].root.clone();
        let thread = app.state.threads.get_mut(&open).expect("it is shown");
        (thread.branch, thread.workdir, thread.ran_on) = (None, root, Some("feat/offline-sync".into()));
        let turn = app.state.turns.get_mut(&open).expect("it worked");
        turn.state = TurnState::Failed;
        app.list.pointed = Some(open);
    }),
    ("harbor-colors", |app| {
        show(app, "Sync offline edits on reconnect");
        app.list.pointed = titled(app, "Fix the flaky checkout test");
        colored(app);
    }),
    ("harbor-menu", |app| thread_menu(app, None)),
    ("harbor-unsent", |app| {
        show(app, "Sync offline edits on reconnect");
        app.clock = || NOW;
        let open = app.open;
        let projects = overview::projects(app).iter().map(|it| it.id).take(2).collect::<Vec<_>>();
        for (project, text) in projects.into_iter().zip(["Compare the two export formats", ""]) {
            app.new_thread(Some(project));
            app.rewrite(text);
            if text.is_empty() {
                app.add(None, crate::attach::plain(std::path::Path::new("/data/notes/export.pdf")));
            }
        }
        let other = titled(app, "Fix the flaky checkout test");
        if let (Some(open), Some(other)) = (open, other) {
            app.open(other);
            app.rewrite("Try it with one worker");
            app.open(open);
        }
    }),
    // What there is to say at the foot of the list, and parts of it that are folded.
    ("harbor-notices", |app| {
        show(app, "Sync offline edits on reconnect");
        app.go_in_rail(app.project());
        app.daemon.version = Some("0.0.0".into());
        app.storage.free = Some(6_000_000_000);
        app.list.folded.insert(overview::Section::Working);
    }),
    ("harbor-search", |app| {
        show(app, "Sync offline edits on reconnect");
        app.go_in_rail(app.project());
        app.list.searching = true;
        app.list.searched = vec!["csv export".into()];
    }),
    ("harbor-flat", |app| {
        show(app, "Sync offline edits on reconnect");
        app.list.grouping = overview::Grouping::State;
    }),
    ("harbor-output", |app| {
        show(app, "Sync offline edits on reconnect");
        let last = app.chat.items().last().expect("it was answered").clone();
        let lines: Vec<_> = (1..=40).map(|it| format!("ok {it} - keeps edit {it} in order")).collect();
        let kind = command(1, 1, "pnpm test sync --reporter=tap", &lines.join("\n")).2;
        let item = Item { id: ItemId::new(), kind, ..last };
        app.hear(Update::Event { seq: 9, event: Event::Item(item) }.into());
        app.chat.open_all();
    }),
    ("harbor-retries", |app| {
        show(app, "Sync offline edits on reconnect");
        let last = app.chat.items().last().expect("it was answered").clone();
        let states = [
            (ToolState::Done, 2, false),
            (ToolState::Failed, 10, false),
            (ToolState::Failed, 10, true),
            (ToolState::Cancelled, 4, false),
            (ToolState::Running, 3, false),
        ];
        for (seq, (state, attempt, limited)) in (9..).zip(states) {
            let why = if limited { "Claude API rate limit." } else { "Claude API overloaded." }.into();
            let retry = Retry { attempt, most: Some(10), wait: Some(4_300), why, limited, state };
            let item = Item { id: ItemId::new(), kind: ItemKind::Retry(retry), ..last.clone() };
            app.hear(Update::Event { seq, event: Event::Item(item) }.into());
        }
    }),
    ("harbor-settled", |app| {
        show(app, "Sync offline edits on reconnect");
        app.show_settled();
    }),
    ("harbor-reviews", |app| {
        show(app, "Sync offline edits on reconnect");
        app.show_reviews();
        let of = |it: &Thread| Some((it.id, app.state.turns.get(&it.id)?.id, it.title.len()));
        let turns: Vec<_> = app.state.threads.values().filter_map(of).collect();
        for (thread, turn, much) in turns {
            let weight = Weight { files: 1 + much % 7, added: much * 9, removed: much * 5 % 83 };
            app.reviews_weighed(thread, turn, Some(weight));
        }
    }),
    ("harbor-snooze", |app| thread_menu(app, Some(Submenu::Snooze))),
    ("harbor-relocate", |app| {
        show(app, "Sync offline edits on reconnect");
        if let Some(thread) = app.open {
            app.ask_to_relocate(thread);
        }
    }),
    ("harbor-steered", steered),
    ("harbor-in-a-row", in_a_row),
    ("harbor-long", long),
    ("harbor-senders", senders),
    ("harbor-held", |app| {
        show(app, "Sync offline edits on reconnect");
        app.draft_mut().insert("The banner should look like this.");
        app.attached.entry(app.open).or_default().pending = 2;
        app.send();
    }),
    ("harbor-background-details", |app| {
        background(app, 3);
        helped(app);
        app.background = true;
        let said = "  VITE v7.3.1  ready in 412 ms\n\n  ➜  Local:   http://localhost:5173/\n\
            09:41:07 [vite] hmr update /src/queue.ts";
        app.written.insert("b3".into(), said.into());
    }),
    ("harbor-workflow", |app| {
        background(app, 1);
        flow(app);
        app.chat.open_all();
    }),
    ("harbor-helper", |app| {
        background(app, 3);
        let item = helped(app);
        app.open_helper(item);
    }),
    ("harbor-left-behind", |app| {
        left_behind(app);
        app.show_beside(Tab::Subagents);
    }),
    ("harbor-stopped", |app| {
        show(app, "Sync offline edits on reconnect");
        let Some(id) = app.open else { return };
        if let (Some(thread), Some(turn)) = (app.state.threads.get_mut(&id), app.state.turns.get_mut(&id)) {
            thread.native = Some("it had begun".into());
            turn.state = TurnState::Stopped;
        }
    }),
    ("harbor-folder-gone", |app| {
        show(app, "Sync offline edits on reconnect");
        // One without a worktree, which would be made anew.
        if let Some(thread) = app.open.and_then(|it| app.state.threads.get_mut(&it)) {
            thread.branch = None;
            app.lost.gone = Some((thread.id, thread.workdir.clone()));
        }
    }),
    ("harbor-leave-project", |app| {
        show(app, "Sync offline edits on reconnect");
        if let Some(thread) = app.open {
            app.ask_to_leave_project(thread);
        }
    }),
    ("harbor-snooze-custom", |app| {
        thread_menu(app, None);
        let thread = app.list.menu.take().map(|it| it.0);
        app.choose_snooze(thread.into_iter().collect(), &mut Tx::default());
    }),
    ("harbor-marks", |app| {
        thread_menu(app, None);
        let threads = overview::listed(app).into_iter().skip(1).take(4).map(|it| it.id).collect::<Vec<_>>();
        let mods = Mods { ctrl: true, cmd: true, ..Mods::default() };
        for thread in threads {
            app.press_thread(thread, mods);
        }
    }),
    ("harbor-rename", |app| {
        show(app, "Sync offline edits on reconnect");
        if let Some(thread) = titled(app, "Fix the flaky checkout test") {
            app.rename_in_sidebar(thread, &mut Tx::default());
        }
    }),
    ("harbor-delete", |app| {
        show(app, "Sync offline edits on reconnect");
        app.ask_to_delete(titled(app, "Fix the flaky checkout test").into_iter().collect());
    }),
    ("harbor-stash", stashed),
    ("harbor-stash-open", |app| {
        stashed(app);
        app.toggle_stash();
    }),
    ("harbor-models", |app| {
        show(app, "Sync offline edits on reconnect");
        app.pick(&mut Tx::default());
    }),
    ("harbor-efforts", |app| {
        show(app, "Sync offline edits on reconnect");
        app.pick_effort(&mut Tx::default());
    }),
    ("harbor-rights", |app| {
        show(app, "Sync offline edits on reconnect");
        app.open_modes(&mut Tx::default());
    }),
    ("harbor-draft", |app| {
        show(app, "Sync offline edits on reconnect");
        *app.draft_mut() = TextEdit::new("Open a pull request.\nMention that the last write wins.");
    }),
    ("harbor-written", |app| writes(app, WRITTEN)),
    ("harbor-written-lists", |app| writes(app, WRITTEN_LISTS)),
    ("harbor-written-code", |app| writes(app, WRITTEN_CODE)),
    ("harbor-written-names", |app| writes(app, WRITTEN_NAMES)),
    ("harbor-language", |app| {
        writes(app, "```ts\nconst last = edits.at(-1);");
        app.offer(Of::Language(0), &mut Tx::default());
    }),
    ("harbor-commands", |app| asks(app, "/")),
    ("harbor-files", |app| asks(app, "@")),
    ("harbor-threads", |app| asks(app, "@note")),
    ("harbor-names", |app| named(app, "Compare it with @op")),
    ("harbor-name-machine", |app| named(app, "@h")),
    ("harbor-skills", |app| asks(app, "$")),
    ("harbor-pulls", |app| asks(app, "#")),
];

/// A message that is being written.
fn writes(app: &mut App, words: &str) {
    asks(app, "");
    app.rewrite(words);
    app.draft_mut().focused = true;
}

/// What the agent of the open thread can do.
fn skills(app: &mut App) {
    let skill = |name: &str, detail: &str, source| Skill {
        name: name.into(),
        detail: detail.into(),
        text: format!("/{name}"),
        switched_off: false,
        source,
    };
    let own = Some(SkillSource::Personal);
    let skills = vec![
        skill("review", "Review the current diff", None),
        skill("init", "Write a CLAUDE.md for this repository", None),
        skill("security-review", "Look for security problems in the diff", None),
        skill("check-contrast", "Check text contrast in both colour schemes.", own),
        skill("db-migration", "Write and test a database migration.", own),
        skill("release-notes", "Write release notes from the merged pull requests.", own),
    ];
    let of = app.thread().map(|it| (it.account.clone(), it.project)).expect("a thread is open");
    app.skills.insert(of, skills);
}

/// What the agent can do and which files there are, with a sign that asks for some of it.
fn asks(app: &mut App, sign: &str) {
    show(app, "Sync offline edits on reconnect");
    skills(app);
    let project = app.thread().and_then(|it| it.project).expect("it belongs to a project");
    let files = [
        ".gitignore",
        "README.md",
        "index.html",
        "package.json",
        "docs/architecture.md",
        "src/editor.ts",
        "src/main.ts",
        "src/sync.ts",
        "src/theme.css",
        "src/checkout/checkout.ts",
        "src/checkout/total.ts",
        "src/offline/queue.ts",
    ];
    let place = app.open.map(|thread| TerminalPlace::Thread { thread }).expect("a thread is open");
    app.mentionable(place, files.map(str::to_owned).into());
    let pull = |number, title: &str, state| Pull {
        number,
        title: title.into(),
        url: format!("https://github.com/harbor-dev/harbor/pull/{number}"),
        state,
        ..super::pull()
    };
    let pulls = vec![
        pull(42, "Rebuild the settings page", PullState::Open),
        pull(41, "Cache the bundle in CI", PullState::Draft),
        pull(38, "Keep the caret in place while syncing", PullState::Merged),
    ];
    let asked = PullsAsked { query: PullQuery::open(), most: 50 };
    app.hear(News::Pulls(project, asked, Ok(PullsFound { pulls, more: false })));
    *app.draft_mut() = TextEdit::new(sign);
}

/// What one thread holds, before it gets its ids.
struct Told {
    thread: Thread,
    turns: Vec<Said>,
}

struct Said {
    state: TurnState,
    /// When it began, before now, and how long it took or has taken.
    ago: Time,
    took: Time,
    user: &'static str,
    /// Each with the second it began in and how long it took.
    items: Vec<(Time, Time, ItemKind)>,
    asks: Option<RequestKind>,
    error: Option<&'static str>,
}

impl Said {
    fn new(ago: Time, took: Time, user: &'static str, items: Vec<(Time, Time, ItemKind)>) -> Self {
        Self { state: TurnState::Finished, ago, took: took * 1000, user, items, asks: None, error: None }
    }

    fn state(self, state: TurnState) -> Self {
        Self { state, ..self }
    }
}

fn words(at: Time, text: &str) -> (Time, Time, ItemKind) {
    (at, 2, ItemKind::Text { text: text.into() })
}

fn tool(at: Time, took: Time, class: ToolClass, title: &str, output: &str) -> (Time, Time, ItemKind) {
    let tool = Tool {
        call: format!("{title}-{at}"),
        name: "Tool".into(),
        class,
        title: title.into(),
        input: Default::default(),
        output: output.into(),
        diff: None,
        state: ToolState::Done,
        parent: None,
        images: Vec::new(),
    };
    (at, took, ItemKind::Tool(tool))
}

fn read(at: Time, file: &str) -> (Time, Time, ItemKind) {
    tool(at, 1, ToolClass::Read, file, "")
}

fn command(at: Time, took: Time, line: &str, output: &str) -> (Time, Time, ItemKind) {
    tool(at, took, ToolClass::Command, line, output)
}

fn edit(at: Time, file: &str, old: &str, new: &str) -> (Time, Time, ItemKind) {
    let (from, was) = if old.is_empty() { ("/dev/null".to_owned(), 0) } else { (format!("a/{file}"), 1) };
    let marked = |sign: char, text: &str| text.lines().map(|it| format!("{sign}{it}\n")).collect::<String>();
    let (gone, come) = (old.lines().count(), new.lines().count());
    let diff = format!(
        "--- {from}\n+++ b/{file}\n@@ -{was},{gone} +1,{come} @@\n{}{}",
        marked('-', old),
        marked('+', new)
    );
    let (at, took, mut kind) = tool(at, 1, ToolClass::Edit, file, "");
    if let ItemKind::Tool(tool) = &mut kind {
        tool.diff = Some(diff);
    }
    (at, took, kind)
}

fn with_state(mut item: (Time, Time, ItemKind), state: ToolState) -> (Time, Time, ItemKind) {
    if let ItemKind::Tool(tool) = &mut item.2 {
        tool.state = state;
    }
    item
}

fn choice(label: &str, description: &str) -> Choice {
    Choice { label: label.into(), description: description.into() }
}

const WRITTEN: &str = "## Reconnect
Keep **the last write**, *never* ~~drop~~ a row of `edits`.

- Queue edits
- Replay them

Then:";

const WRITTEN_LISTS: &str = "1. Read the log
2. Write it

- [ ] Tests
- [ ] Notes

Then **open";

const WRITTEN_CODE: &str = "As the issue says:
> The last edit is lost

```ts
const last = edits.at(-1);
```
Then **open";

const WRITTEN_NAMES: &str =
    "Look at @src/queue.ts and @src/sync.ts first, then $check-contrast it, `src/a.ts` too.";

const SYNC_DRAWN: &str = "flowchart LR
  A[Edit a note] --> B{Online?}
  B -->|Yes| C[Send it]
  B -->|No| D[(IndexedDB)]
  D -->|Reconnect| C
  C --> E[Saved]
";

const SYNCED: &str = "Offline edits now survive a reload and sync when the connection returns.

- **Queue first.** Every edit is written to IndexedDB before it is sent, in [queue.ts](src/queue.ts).
- **Replay in order.** On reconnect the queue drains oldest first and stops at the first failure.
- **Conflicts.** Last write wins per note. The server timestamp breaks ties.

| Check | Result |
| --- | --- |
| Unit tests | 14 passed |
| Typecheck | Clean |
| Bundle size | +1.2 kB |

I tested it by hand too: typed with the network off, reloaded, went back online, and the note saved. Want me to open a pull request?";

const PLAN: &str = "# Cache search results in memory

Keep the 500 most recent queries in the process and drop them when a note changes.

## Steps

1. Add `src/cache.ts` with a map that evicts the oldest entry.
2. Read the cache in `search()` before the database.
3. Clear matching entries in the write path.
4. Add a counter for hits and misses.

## Not included

- A cache shared between processes
- Caching of empty results

## Checks

- `pnpm test`
- 95th percentile below 40 ms with 200 requests per second";

fn told(projects: &[Project]) -> Vec<Told> {
    let thread = |project: usize, title: &str, account: &str, branch: &str, ago: Time| {
        let project = &projects[project];
        Thread {
            project: Some(project.id),
            account: account.into(),
            branch: Some(branch.to_owned()).filter(|it| !it.is_empty()),
            base: (!branch.is_empty()).then(|| "origin/main".into()),
            workdir: if branch.is_empty() {
                project.root.clone()
            } else {
                format!("/work/worktrees/{}/{}", project.name, branch.replace('/', "-"))
            },
            effort: Some("medium".into()),
            mode: Mode::Full,
            created: NOW - ago,
            updated: NOW - ago,
            ..super::thread(project.id, title)
        }
    };
    let (claude, codex) = ("claude", "codex");
    let (harbor, api, notes, dot) = (0, 1, 2, 3);
    let limit = Said {
        asks: Some(RequestKind::Permission {
            tool: "Bash".into(),
            class: ToolClass::Command,
            title: "pnpm db:migrate".into(),
            input: serde_json::json!({
                "description": "Creates the table search_rate_limits in the development database."
            }),
            lasting: true,
            always: None,
        }),
        ..Said::new(
            4 * MINUTE,
            90,
            "Add a rate limit to the public search endpoint. 60 requests per minute per API key.",
            vec![
                read(8, "src/search.ts"),
                words(
                    20,
                    "Search has no limit today. I added a sliding window of 60 requests per minute per API key. The counters need a new table, so I have to run the migration.",
                ),
                with_state(command(60, 1, "pnpm db:migrate", ""), ToolState::Running),
            ],
        )
    };
    let sync = Said::new(
        26 * MINUTE,
        134,
        "Notes typed offline are lost on reload. Queue edits locally and sync them when we reconnect.",
        vec![
            words(4, "I'll look at how notes are saved today."),
            read(6, "src/sync.ts"),
            read(8, "src/editor.ts"),
            tool(11, 1, ToolClass::Search, "saveNote", ""),
            words(
                16,
                "Every edit goes straight to the server, so nothing survives a reload. I'll write edits to IndexedDB first.",
            ),
            edit(
                40,
                "src/queue.ts",
                "",
                "export async function enqueue(note: Note) {\n  const database = await open();\n  const store = database.transaction(STORE, \"readwrite\").objectStore(STORE);\n  store.add({ note, editedAt: Date.now() });\n}",
            ),
            edit(
                62,
                "src/sync.ts",
                "  window.addEventListener(\"online\", () => location.reload());",
                "  window.addEventListener(\"online\", () => void drain(send));\n  void drain(send);",
            ),
            command(
                80,
                12,
                "pnpm test",
                " ✓ tests/queue.test.ts (6 tests)\n ✓ tests/checkout.test.ts (8 tests)\n\n Test Files  2 passed (2)\n      Tests  14 passed (14)\n",
            ),
            command(100, 9, "pnpm typecheck", ""),
            words(130, SYNCED),
        ],
    );
    let flaky = vec![
        Said::new(
            48 * MINUTE,
            71,
            "tests/checkout.test.ts fails about once in ten runs. Why?",
            vec![
                read(4, "tests/checkout.test.ts"),
                tool(9, 1, ToolClass::Search, "setTimeout", ""),
                with_state(
                    command(
                        14,
                        31,
                        "pnpm test tests/checkout.test.ts --repeat 20",
                        " ✓ 18 passed\n ✗ 2 failed\n   Error: Test timed out in 45ms.\n",
                    ),
                    ToolState::Failed,
                ),
                tool(50, 2, ToolClass::Web, "vitest test timeout fake timers", ""),
                words(
                    68,
                    "The test sleeps for 50 ms while its time limit is 45 ms, so a busy machine fails it.\n\n```ts\nawait new Promise((resolve) => setTimeout(resolve, 50));\n```\n\nNothing in `total` is asynchronous. The wait can go.",
                ),
            ],
        ),
        Said::new(
            43 * MINUTE,
            52,
            "Remove it then.",
            vec![
                edit(
                    6,
                    "tests/checkout.test.ts",
                    "test(\"adds the prices\", async () => {\n  await new Promise((resolve) => setTimeout(resolve, 50));",
                    "test(\"adds the prices\", () => {",
                ),
                command(12, 30, "pnpm test tests/checkout.test.ts --repeat 200", " ✓ 200 passed\n"),
                words(
                    50,
                    "Gone. The test now passes 200 times in a row and takes 2 ms:\n\n```ts\ntest(\"adds the prices\", () => {\n  expect(total([4, 8])).toBe(12);\n});\n```",
                ),
            ],
        ),
    ];
    let todo = "- [x] Collect the editor colours\n- [x] Add dark values for the page and the ink\n- [~] Check the contrast in both modes\n- [ ] Add a setting to override the system";
    let dark = Said::new(95_000, 95, "Give the editor a dark mode that follows the system.", vec![
        read(5, "src/theme.css"),
        read(7, "src/editor.ts"),
        tool(12, 1, ToolClass::Todo, "", todo),
        words(20, "The editor uses two colours. `light-dark()` covers both without a second stylesheet."),
        edit(34, "src/theme.css", "  --page: #ffffff;\n  --ink: #17181c;", "  color-scheme: light dark;\n  --page: light-dark(#ffffff, #101114);\n  --ink: light-dark(#17181c, #e8e9ec);"),
        with_state(command(60, 1, "pnpm exec playwright test contrast", "Running 6 tests using 2 workers\n"), ToolState::Running),
    ])
    .state(TurnState::Running);
    let shell = Said {
        asks: Some(RequestKind::Question {
            questions: vec![
                Question {
                    header: "Node versions".into(),
                    text: "How should the shell load nvm?".into(),
                    multiple: false,
                    options: vec![
                        choice(
                            "Load on first use",
                            "Startup drops to 90 ms. The first node command is slower.",
                        ),
                        choice("Switch to fnm", "Startup drops to 80 ms. Needs a new tool."),
                        choice("Keep it as it is", "Only compinit gets faster."),
                    ],
                },
                Question {
                    header: "Cache".into(),
                    text: "Which caches may I keep between shells?".into(),
                    multiple: true,
                    options: vec![
                        choice("Completions", "Rebuilt once a day."),
                        choice("Prompt", "Rebuilt when the prompt changes."),
                    ],
                },
            ],
        }),
        ..Said::new(
            5 * HOUR,
            40,
            "A new shell takes 900 ms. Make it fast.",
            vec![
                command(
                    6,
                    2,
                    "time zsh -i -c exit",
                    "zsh -i -c exit  0.61s user 0.27s system 98% cpu 0.893 total\n",
                ),
                words(24, "Two things cost the most: `nvm.sh` takes 640 ms and `compinit` takes 180 ms."),
            ],
        )
    };
    let cache = Said {
        asks: Some(RequestKind::Plan { plan: PLAN.into() }),
        ..Said::new(
            7 * HOUR,
            96,
            "Plan a cache for the search results. No new services.",
            vec![read(6, "src/search.ts"), read(9, "src/server.ts")],
        )
    };
    let node = Said {
        error: Some("The connection to the model was lost. Check the network and send the message again."),
        ..Said::new(
            2 * HOUR,
            33,
            "Move the service to Node 24.",
            vec![
                edit(9, ".node-version", "22", "24"),
                command(14, 6, "pnpm install", "Lockfile is up to date\n"),
            ],
        )
        .state(TurnState::Failed)
    };
    let guide = Said::new(
        58 * MINUTE,
        184,
        "Rewrite the quickstart so that a new user has a note on two devices in five minutes.",
        vec![
            read(5, "docs/quickstart.md"),
            words(
                180,
                "The guide now has four steps and ends with the same note on two devices.\n\n1. Install Harbor.\n2. Write a note.\n3. Pair the second device.\n4. Check that the note arrives.",
            ),
        ],
    );
    let csv = Said::new(
        DAY + HOUR,
        64,
        "Add an export of all notes as CSV.",
        vec![
            edit(
                20,
                "src/export.ts",
                "",
                "export const toCsv = (rows: string[][]) => rows.map((row) => row.join(\",\")).join(\"\\n\");",
            ),
            words(60, "`toCsv` turns the notes into one line each. The button comes next."),
        ],
    );
    let short =
        |days: Time, user, answer: &str| vec![Said::new(days * DAY, 48, user, vec![words(40, answer)])];
    let settled = |project, title: &str, account: &str, days: Time| Thread {
        state: ThreadState::Settled,
        ..thread(project, title, account, "", days * DAY)
    };
    let queue = vec![Queued {
        turn: TurnId::new(),
        text: "Also check the selection colour while you are there.".into(),
        attachments: Vec::new(),
        fresh: false,
    }];
    let waits = TurnState::Waiting;
    let one = |thread, said| Told { thread, turns: vec![said] };
    vec![
        one(
            Thread {
                mode: Mode::Supervised,
                ..thread(
                    api,
                    "Rate limit the public search endpoint",
                    codex,
                    "feat/search-rate-limit",
                    4 * MINUTE,
                )
            },
            limit.state(waits),
        ),
        one(
            thread(harbor, "Sync offline edits on reconnect", claude, "feat/offline-sync", 24 * MINUTE),
            sync,
        ),
        Told {
            thread: thread(
                harbor,
                "Fix the flaky checkout test",
                codex,
                "fix/flaky-checkout-test",
                42 * MINUTE,
            ),
            turns: flaky,
        },
        one(
            Thread { unread: true, ..thread(notes, "Rewrite the quickstart guide", codex, "", 55 * MINUTE) },
            guide,
        ),
        one(
            Thread {
                queue,
                ..thread(
                    harbor,
                    "Dark mode for the notes editor",
                    claude,
                    "feat/editor-dark-mode",
                    2 * MINUTE,
                )
            },
            dark,
        ),
        one(thread(dot, "Speed up zsh startup", claude, "", 5 * HOUR), shell.state(waits)),
        one(thread(api, "Cache search results", claude, "perf/search-cache", 7 * HOUR), cache.state(waits)),
        one(thread(api, "Upgrade to Node 24", codex, "chore/node-24", 2 * HOUR), node),
        one(
            Thread {
                pinned: true,
                ..thread(harbor, "Export notes as CSV", claude, "feat/csv-export", DAY + HOUR)
            },
            csv,
        ),
        Told {
            thread: Thread {
                snoozed_until: Some(NOW + 17 * HOUR),
                ..thread(notes, "Publish the handbook", claude, "", 2 * DAY)
            },
            turns: short(
                2,
                "Publish the handbook once the sync page is ready.",
                "The sync page still has two open sections. I'll publish after that.",
            ),
        },
        Told {
            thread: settled(notes, "Fix the broken links", codex, 3),
            turns: short(
                3,
                "Find and fix broken links in the handbook.",
                "Three links pointed to moved pages. All of them work again.",
            ),
        },
        Told {
            thread: settled(api, "Describe the API with OpenAPI", claude, 4),
            turns: short(
                4,
                "Write an OpenAPI file for the service.",
                "`openapi.yaml` covers both endpoints.",
            ),
        },
        Told {
            thread: settled(harbor, "Replace the toolbar icons", claude, 5),
            turns: short(5, "Use one icon set in the toolbar.", "The toolbar uses Lucide everywhere."),
        },
    ]
}

/// Fills the app with the projects and says what each thread holds.
/// What the agents have at hand here, with one older model that is not shown at first.
fn models(app: &mut App) {
    let all: [(&str, &[&str]); 2] = [
        ("claude", &["Opus 5.6", "Sonnet 5.6", "Opus 5.5", "Sonnet 5.5", "Fable 5.2", "Haiku 5.5", "Opus 5"]),
        ("codex", &["6.3 Astra", "6.2 Sol"]),
    ];
    for (id, names) in all {
        let family = if id == "claude" { "Claude " } else { "GPT-" };
        let models = names.iter().map(|it| Model::new(it.to_lowercase(), format!("{family}{it}"))).collect();
        if let Some(account) = app.accounts.iter_mut().find(|it| it.id == id) {
            account.models = models;
        }
    }
    app.hidden.insert(("claude".into(), "opus 5".into()));
}

/// An id tells when it was made, and a row says since when it waits.
fn asked(at: Time) -> RequestId {
    format!("{at:012x}7000800000{:010x}", at % 9973).parse().expect("an id")
}

fn fill(app: &mut App) -> Vec<(ThreadId, Conversation)> {
    overview(app);
    models(app);
    let project = |name: &str| Project {
        id: ProjectId::new(),
        name: name.into(),
        root: format!("/work/{name}"),
        trusted: true,
        icon: None,
        pinned: false,
        archived: false,
        own_actions: false,
        setup: None,
        folder: None,
        keep_builds: false,
        tracked: Vec::new(),
        actions: (name == "harbor")
            .then(|| ProjectAction {
                name: "Dev server".into(),
                command: "pnpm dev".into(),
                ..ProjectAction::default()
            })
            .into_iter()
            .collect(),
    };
    let projects = ["harbor", "harbor-api", "fieldnotes", "dotfiles"].map(project).to_vec();
    let (mut threads, mut turns, mut requests, mut held) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for told in told(&projects) {
        let id = told.thread.id;
        let (mut own, mut items) = (Vec::new(), Vec::new());
        for said in told.turns {
            let began = NOW - said.ago;
            let over = matches!(said.state, TurnState::Finished | TurnState::Failed);
            let turn = Turn {
                started: began,
                ended: over.then_some(began + said.took),
                error: said.error.map(str::to_owned),
                usage: Some(Usage {
                    context: Some(Context { used: 48_000, size: Some(200_000), compacts: Some(167_000) }),
                    ..Usage::default()
                }),
                ..super::turn(id, said.state)
            };
            let item = |started, ended, kind| Item {
                id: ItemId::new(),
                thread: id,
                turn: turn.id,
                started,
                ended,
                kind,
            };
            items.push(item(None, None, ItemKind::User { text: said.user.into(), attachments: Vec::new() }));
            for (at, took, kind) in said.items {
                let runs = matches!(&kind, ItemKind::Tool(it) if it.state == ToolState::Running);
                let from = began + at * 1000;
                items.push(item(Some(from), (!runs).then_some(from + took * 1000), kind));
            }
            requests.extend(said.asks.map(|kind| Request {
                id: asked(began + said.took),
                thread: id,
                turn: turn.id,
                generation: 1,
                native: "1".into(),
                kind,
            }));
            own.push(turn);
        }
        turns.extend(own.last().cloned());
        held.push((id, Conversation { seq: 1, turns: own, items, ..Conversation::default() }));
        threads.push(told.thread);
    }
    app.project = Some(projects[0].id);
    for (at, project) in projects.iter().enumerate() {
        let own: &[&str] = if at == 0 {
            &["feat/csv-export", "feat/editor-dark-mode", "feat/offline-sync", "fix/flaky-checkout-test"]
        } else {
            &[]
        };
        let branches = ["main"].iter().chain(own).chain(&["origin/main"]).map(|it| (*it).to_owned());
        let found = Repository {
            branch: Some("main".into()),
            branches: branches.collect(),
            servers: vec!["origin".into()],
            usual: Some("main".into()),
            home: (at == 0).then(|| "github.harbor.test/harbor-notes/harbor".into()),
            within: None,
            address: None,
        };
        app.repositories.insert(project.id, Some(found));
    }
    let overview = Overview { projects, threads, turns, requests, ..Overview::default() };
    app.hear(News::from(Update::Snapshot { seq: 0, overview }));
    app.state.defaults.start.mode = Some(Mode::Full);
    // Drawn without the buttons of a window, as the pictures are.
    app.buttons = Some(0.0);
    let known = [
        ("Export notes as CSV", 38, PullState::Open),
        ("Dark mode for the notes editor", 42, PullState::Draft),
        ("Fix the flaky checkout test", 41, PullState::Open),
        ("Upgrade to Node 24", 17, PullState::Open),
    ];
    for (title, number, state) in known {
        let thread = app.state.threads.values().find(|it| it.title == title).expect("it is listed").id;
        let url = format!("https://example.org/pull/{number}");
        let pull = Pull { number, title: title.into(), url, state, base: "main".into(), ..Pull::default() };
        app.list.pulls.insert(thread, pull);
    }
    held
}

pub fn seed(app: &mut App) {
    fill(app);
    app.account = Some("codex".into());
    app.configure(Setup { effort: Some("medium".into()), mode: Mode::Full, ..app.setup() });
}

const PROMPT: &str = "PS C:\\DEV\\harbor\\worktrees\\feat-offline-sync> ";

/// The thread that syncs edits has a terminal.
fn one_terminal(app: &mut App) -> TerminalId {
    show(app, "Sync offline edits on reconnect");
    let place = app.terminal_place().expect("it was shown");
    let terminal = Terminal { id: TerminalId::new(), place, title: String::new(), ended: false, code: None };
    let id = terminal.id;
    app.terminals_of(None, vec![terminal]);
    id
}

/// The changes beside the thread that made them.
fn diff(app: &mut App, open: bool) {
    app.review.fold_new(!open);
    show(app, "Sync offline edits on reconnect");
    app.show_beside(Tab::Changes);
    app.panel.maximized = open;
    let compared = Compared {
        head: Some("feat/offline-sync".into()),
        base: Some("origin/main".into()),
        ..Compared::default()
    };
    app.compared_known(app.open.expect("just shown"), Ok(Some(compared)));
}

/// The files of the project, and one of them open as the changes made it.
const PATHS: [&str; 14] = [
    "docs/architecture.md",
    "docs/sync.md",
    "src/checkout/checkout.ts",
    "src/editor.ts",
    "src/main.ts",
    "src/queue.ts",
    "src/sync.ts",
    "src/theme.css",
    "tests/checkout.test.ts",
    "tests/queue.test.ts",
    ".gitignore",
    "index.html",
    "package.json",
    "README.md",
];

fn files(app: &mut App, open: Option<&str>) {
    show(app, "Sync offline edits on reconnect");
    app.show_beside(Tab::Files);
    app.files.list(Files { paths: PATHS.map(str::to_owned).to_vec(), cut: false });
    let Some(path) = open else { return };
    app.open_file(path, None, &mut Tx::default());
    let new = PATCH.split("diff --git").find(|it| it.contains(&format!("b/{path}"))).unwrap_or_default();
    let text: String = new
        .lines()
        .skip_while(|it| !it.starts_with("@@"))
        .filter_map(|it| it.strip_prefix('+'))
        .flat_map(|it| [it, "\n"])
        .collect();
    let content = Content::Text { text, version: "1".into() };
    app.hear(News::File(app.open.expect("just shown"), path.into(), 0, Ok(content)));
}

pub fn show(app: &mut App, title: &str) {
    let held = fill(app);
    let named =
        |it: &&(ThreadId, Conversation)| app.state.threads.get(&it.0).is_some_and(|it| it.title == title);
    let (id, conversation) = held.iter().find(named).expect("it is one of the threads").clone();
    app.open(id);
    app.hear(News::Conversation(id, conversation));
    super::branches::fill(app, title);
    *app.draft_mut() = TextEdit::new("");
}

/// An answer with formulas, which are drawn.
fn formulas(app: &mut App) {
    const ANSWER: &str = "The retries wait longer each time: $t_n = t_0 \\cdot 2^n$, up to \\(t_{max}\\) and never \
        for more than $5 of traffic.\n\nWith jitter $j \\in [0, 1)$ the whole wait is\n\n$$\nT = \\sum_{n=0}^{k} \
        \\min\\left(t_{max}, \\frac{t_0 \\, 2^n}{1 + j}\\right)\n$$\n\nThe script takes it from `$BACKOFF`.";
    app.settings.math = true;
    answered(app, ANSWER.into());
}

fn callouts(app: &mut App) {
    const ANSWER: &str = "The queue keeps its order now.\n\n\
        `★ Insight ─────────────────────────────────────`\n\
        - A `BTreeMap` keeps the edits by time, so a late one still lands in its place.\n\
        - The old `HashMap` only looked ordered while it was small.\n\
        `─────────────────────────────────────────────────`\n\n\
        > [!NOTE]\n> Edits from before the update are sorted once when the app starts.\n\n\
        > [!TIP]\n> Run `pnpm test sync` to see both cases.\n\n\
        > [!IMPORTANT]\n> The server has to know version 3 of the format.\n\n\
        > [!WARNING]\n> Two devices with different clocks still disagree.\n\n\
        > [!CAUTION]\n> Clearing the queue cannot be undone:\n>\n> ```sh\n> pnpm sync:clear\n> ```";
    answered(app, ANSWER.into());
}

/// A message that refers to a part of an answer, and one more that is being written.
fn quoted(app: &mut App) {
    show(app, "Sync offline edits on reconnect");
    let items = app.chat.items();
    let answer = items.iter().rev().find_map(|it| match &it.kind {
        ItemKind::Text { text } => Some((it.id, text.clone())),
        _ => None,
    });
    let (item, text) = answer.expect("it was answered");
    let text: String = text.lines().next().unwrap_or_default().chars().filter(|it| *it != '`').collect();
    let quote = Quote::new(item, text);
    let comment = "This only holds while one device is offline, right?".to_owned();
    let said = Quote { comment, ..quote.clone() }.written();
    let quote = quote.written();
    let asked =
        items.iter().find(|it| matches!(it.kind, ItemKind::User { .. })).expect("it was asked").clone();
    let text = format!("{said} Does that also hold when two devices come back at the same time?");
    let kind = ItemKind::User { text, attachments: Vec::new() };
    let (thread, turn) = (asked.thread, items[items.len() - 1].turn);
    let more = Item { id: ItemId::new(), thread, turn, kind, ..asked };
    app.hear(Update::Event { seq: 9, event: Event::Item(more) }.into());
    app.rewrite(format!("And what about {quote} on a slow line?"));
}

/// A message with a computer, a model and a project in it, all of which can be named again.
fn named(app: &mut App, sign: &str) {
    asks(app, sign);
    let agents = machine::AgentAccess { run: true, ..machine::AgentAccess::default() };
    let machine = |id: &str, name: &str| machine::MachineNow {
        machine: machine::Machine { id: id.into(), name: name.into(), agents, ..machine::Machine::default() },
        ..machine::MachineNow::default()
    };
    app.hosts.known.insert(None, vec![machine("hetzner", "Hetzner"), machine("nas", "NAS")]);
    let asked = app.chat.items().iter().find(|it| matches!(it.kind, ItemKind::User { .. }));
    let asked = asked.expect("it was asked").clone();
    let turn = app.chat.items().last().expect("it was answered").turn;
    let text = "Build it on [Hetzner](machine:hetzner) and have [Opus 5.6](model:claude/claude-opus-5-6) \
                review it against @C:/code/harbor-api/ first.";
    let kind = ItemKind::User { text: text.into(), attachments: Vec::new() };
    let more = Item { id: ItemId::new(), turn, kind, ..asked };
    app.hear(Update::Event { seq: 9, event: Event::Item(more) }.into());
}

/// What another agent and Crucible itself sent, and one that still waits.
fn senders(app: &mut App) {
    show(app, "Dark mode for the notes editor");
    let last = app.chat.items().last().expect("it was asked").clone();
    let other = app.state.threads.values().find(|it| it.title.starts_with("Sync offline"));
    let (other, title) = other.map(|it| (it.id, it.title.clone())).expect("it is there");
    let asked =
        "The editor keeps its colours in `theme.css` now.\n\nPlease use those for the selection, too.";
    let news =
        "Pull request #42 has conflicts with main. Bring the branch up to date with it and resolve them.";
    let said = [from_agent(&title, other, asked), from_crucible(news)];
    for (at, text) in said.into_iter().enumerate() {
        let kind = ItemKind::User { text, attachments: Vec::new() };
        let more = Item { id: ItemId::new(), kind, started: Some(NOW), ended: Some(NOW), ..last };
        app.hear(Update::Event { seq: 90 + at as u64, event: Event::Item(more) }.into());
    }
    let thread = app.open.and_then(|it| app.state.threads.get_mut(&it)).expect("it is open");
    let text = from_agent(&title, other, "The migration is through, so go on.");
    thread.queue = vec![Queued { turn: TurnId::new(), text, attachments: Vec::new(), fresh: false }];
}

/// Asked for with much text, which the timeline folds.
fn long(app: &mut App) {
    show(app, "Dark mode for the notes editor");
    let last = app.chat.items().last().expect("it was asked").clone();
    let line =
        |at| format!("{at}. The border of a note has to keep its contrast, also while it is selected.");
    let text = (1..=24).map(line).collect::<Vec<_>>().join("\n");
    let kind = ItemKind::User { text, attachments: Vec::new() };
    let more = Item { id: ItemId::new(), kind, started: Some(NOW), ended: Some(NOW), ..last };
    app.hear(Update::Event { seq: 90, event: Event::Item(more) }.into());
}

/// Two messages into a turn under way, of which the agent has read the first one.
fn steered(app: &mut App) {
    show(app, "Dark mode for the notes editor");
    let last = app.chat.items().last().expect("it was asked").clone();
    let user = |text: &str| ItemKind::User { text: text.into(), attachments: Vec::new() };
    let answer = "The contrast is at AA everywhere now. The selection was the only place below it.";
    let said = [
        (user("Keep the contrast at AA."), Some(NOW), Some(NOW)),
        (ItemKind::Text { text: answer.into() }, None, None),
        (user("And leave the charts for later."), Some(NOW), None),
    ];
    for (at, (kind, started, ended)) in said.into_iter().enumerate() {
        let more = Item { id: ItemId::new(), kind, started, ended, ..last };
        app.hear(Update::Event { seq: 90 + at as u64, event: Event::Item(more) }.into());
    }
}

/// Three messages of the user right after each other, which name what there is in a project.
fn in_a_row(app: &mut App) {
    show(app, "Dark mode for the notes editor");
    skills(app);
    let last = app.chat.items().last().expect("it was asked").clone();
    let said = [
        "Use $check-contrast on @src/editor/theme.css and @src/editor/ once more, then look at #42.",
        "The charts can wait.",
        "Have [Opus 5.6](model:claude/claude-opus-5-6) review it on [Hetzner](machine:hetzner) when you are done.",
    ];
    for (at, text) in said.into_iter().enumerate() {
        let kind = ItemKind::User { text: text.into(), attachments: Vec::new() };
        let more = Item { id: ItemId::new(), kind, started: Some(NOW), ended: Some(NOW), ..last };
        app.hear(Update::Event { seq: 90 + at as u64, event: Event::Item(more) }.into());
    }
}

/// A side chat in its tab, new or with a question in it.
fn side_chat(app: &mut App, asked: bool) {
    show(app, "Sync offline edits on reconnect");
    let open = app.thread().expect("it is shown").clone();
    let id = ThreadId::new();
    let title = if asked { "What if the clocks differ?".into() } else { String::new() };
    let aside = Thread { id, title, side: Some(open.id), created: NOW - 60_000, unread: false, ..open };
    let mut conversation = Conversation::default();
    if asked {
        let (turn, thread) = (TurnId::new(), id);
        conversation.turns.push(Turn {
            id: turn,
            thread,
            state: TurnState::Finished,
            started: NOW - 50_000,
            ended: Some(NOW - 41_000),
            usage: None,
            error: None,
            on_its_own: false,
            shared: false,
            at: None,
            compacts: false,
            fresh: false,
            using: None,
        });
        let said = [
            ItemKind::User { text: aside.title.clone(), attachments: Vec::new() },
            ItemKind::Text { text: "The server decides: it stamps every write when it arrives, so a wrong clock on one device changes nothing.".into() },
        ];
        conversation.items.extend(said.map(|kind| Item {
            id: ItemId::new(),
            thread,
            turn,
            started: None,
            ended: None,
            kind,
        }));
    }
    app.hear(Update::Event { seq: 9, event: Event::Thread(aside) }.into());
    app.show_aside(id);
    app.hear(News::Conversation(id, conversation));
}

/// Goes on by itself after the agent has answered.
fn background(app: &mut App, count: usize) {
    show(app, "Sync offline edits on reconnect");
    let thread = app.open.and_then(|it| app.state.threads.get_mut(&it)).expect("it is shown");
    let task = |(id, title, class, since): (&str, &str, ToolClass, Time)| Background {
        id: id.into(),
        call: None,
        file: None,
        title: title.into(),
        class,
        since: NOW - since,
    };
    let tasks = [
        ("b1", "npm run test -- --watch", ToolClass::Command, 291_000),
        ("b2", "Review the queue for races", ToolClass::Task, 64_000),
        ("b3", "npm run dev", ToolClass::Command, 720_000),
    ];
    thread.background = tasks.into_iter().take(count).map(task).collect();
}

/// A thread that rests before its goal is reached, and one that works toward its own.
fn goal(app: &mut App) {
    show(app, "Sync offline edits on reconnect");
    let set = |app: &mut App, title: &str, state, seconds| {
        let objective =
            "Every offline edit reaches the server once, and the checkout tests pass three times in a row";
        let thread = app.state.threads.values_mut().find(|it| it.title == title).expect("it is there");
        thread.account = "codex".into();
        thread.model = Some("6.3 astra".into());
        let (tokens, budget) = (Some(184_200), Some(500_000));
        thread.goal = Some(Goal {
            objective: objective.into(),
            state,
            tokens,
            budget,
            seconds: Some(seconds),
            checks: None,
        });
    };
    set(app, "Dark mode for the notes editor", GoalState::Active, 300);
    set(app, "Sync offline edits on reconnect", GoalState::Paused, 1_260);
}

/// The subagent among what goes on, with what it did so far.
fn helped(app: &mut App) -> ItemId {
    let last = app.chat.items().last().expect("it was asked").clone();
    let task = "toolu_review";
    let tool = |call: &str, class, title: &str, input, state| Tool {
        call: call.into(),
        name: "Agent".into(),
        class,
        title: title.into(),
        input,
        output: String::new(),
        diff: None,
        state,
        parent: (call != task).then(|| task.to_owned()),
        images: Vec::new(),
    };
    let said = |text: &str| ItemKind::Said { text: text.into(), parent: task.into() };
    let prompt = "Read `src/queue.ts` and look for edits that can overtake each other on reconnect.";
    let asked = serde_json::json!({ "description": "Review the queue for races", "prompt": prompt });
    let (run, done) = (ToolState::Running, ToolState::Done);
    let nothing = serde_json::Value::Null;
    let steps = [
        ItemKind::Tool(tool(task, ToolClass::Task, "Review the queue for races", asked, run)),
        said("I start with the place where the queue is drained."),
        ItemKind::Tool(tool("r1", ToolClass::Read, "src/queue.ts", nothing.clone(), done)),
        said(
            "`drain` awaits each edit, so they keep their order. What is left is a second `drain` that begins \
              before the first one ends.",
        ),
        ItemKind::Tool(tool("r2", ToolClass::Search, "drain( in src", nothing, run)),
    ];
    let first = ItemId::new();
    for (at, kind) in steps.into_iter().enumerate() {
        let id = if at == 0 { first } else { ItemId::new() };
        let more = Item { id, kind, started: Some(NOW - 64_000), ended: None, ..last };
        app.hear(Update::Event { seq: 90 + at as u64, event: Event::Item(more) }.into());
    }
    let works = app.open.and_then(|it| app.state.threads.get_mut(&it)).into_iter();
    for it in works.flat_map(|it| &mut it.background).filter(|it| it.class == ToolClass::Task) {
        it.call = Some(task.into());
    }
    first
}

/// The next turn has begun while the subagent still works, and what it does stands with it.
fn left_behind(app: &mut App) {
    background(app, 3);
    let task = helped(app);
    let thread = app.open.expect("it is shown");
    let began = app.chat.items().iter().find(|it| it.id == task).expect("it is there").clone();
    let step = app.chat.items().last().expect("it is there").clone();
    let turn = app.state.turns[&thread].clone();
    let mut done = began.clone();
    let mut found = step.clone();
    if let (ItemKind::Tool(task), ItemKind::Tool(step)) = (&mut done.kind, &mut found.kind) {
        (task.state, step.state) = (ToolState::Done, ToolState::Failed);
        task.output = "It works in the background.".into();
        step.output = "rg: src: No such file".into();
    }
    (done.ended, found.ended) = (Some(NOW - 60_000), Some(NOW - 8_000));
    let next = TurnId::new();
    let say = |turn, kind| Item { id: ItemId::new(), thread, turn, started: None, ended: None, kind };
    let user = ItemKind::User { text: "Is the banner translated?".into(), attachments: Vec::new() };
    let call = |call: &str, title: &str, parent: Option<String>| match step.kind.clone() {
        ItemKind::Tool(it) => ItemKind::Tool(Tool { call: call.into(), title: title.into(), parent, ..it }),
        other => other,
    };
    let late = call("r3", "drain( in packages", Some("toolu_review".into()));
    let events = [
        Event::Item(done),
        Event::Turn(Turn { state: TurnState::Finished, ended: Some(NOW - 50_000), ..turn.clone() }),
        Event::Turn(Turn { id: next, state: TurnState::Running, started: NOW - 20_000, ended: None, ..turn }),
        Event::Item(say(next, user)),
        Event::Item(say(next, ItemKind::Text { text: "I look for its words.".into() })),
        Event::Item(Item { started: Some(NOW - 9_000), ..say(next, call("n1", "banner in locales", None)) }),
        Event::Item(found),
        Event::Item(Item { started: Some(NOW - 7_000), ..say(began.turn, late) }),
    ];
    for (at, event) in events.into_iter().enumerate() {
        app.hear(Update::Event { seq: 200 + at as u64, event }.into());
    }
}

/// A workflow in its second phase.
fn flow(app: &mut App) {
    let last = app.chat.items().last().expect("it was asked").clone();
    let agent = |index, phase, name: &str, state, times: (Option<u64>, Option<u64>), said: &str| FlowAgent {
        index,
        name: name.into(),
        phase: Some(phase),
        model: Some("claude-sonnet-5-6".into()),
        attempt: 1,
        state,
        started: times.0.map(|it| NOW - it),
        ended: times.1.map(|it| NOW - it),
        task: said.into(),
        result: String::new(),
    };
    let (run, done, failed) = (ToolState::Running, ToolState::Done, ToolState::Failed);
    let phases = ["Read", "Check"].into_iter().zip(1..);
    let script = "export const meta = {\n  name: 'audit-queue',\n  description: 'Look for lost edits',\n};\n\n\
        phase('Read');\nconst places = await parallel([\n  () => agent('Read src/queue.ts'),\n  \
        () => agent('Read src/sync.ts'),\n  () => agent('Read the tests'),\n]);\n\nphase('Check');\n\
        return await pipeline(places.filter(Boolean), (it) => agent(`Check ${it}`));\n";
    let flow = Flow {
        call: "toolu_flow".into(),
        name: "audit-queue".into(),
        about: "Look for edits that get lost on reconnect".into(),
        script: script.into(),
        phases: phases.map(|(title, index)| FlowPhase { index, title: title.into() }).collect(),
        agents: vec![
            agent(1, 1, "queue", Some(done), (Some(190_000), Some(121_000)), "`drain` keeps the order."),
            agent(2, 1, "sync", Some(done), (Some(190_000), Some(96_000)), "Two places write to the queue."),
            agent(3, 1, "tests", Some(failed), (Some(190_000), Some(150_000)), "The model did not answer."),
            agent(
                4,
                2,
                "check:queue",
                Some(run),
                (Some(64_000), None),
                "Check that no edit overtakes another.",
            ),
            agent(5, 2, "check:sync", None, (None, None), "Check both places that write."),
        ],
        state: run,
    };
    let item = Item {
        id: ItemId::new(),
        kind: ItemKind::Flow(flow),
        started: Some(NOW - 192_000),
        ended: None,
        ..last
    };
    app.hear(Update::Event { seq: 90, event: Event::Item(item) }.into());
}

/// An answer with a diagram and a command to run.
fn diagram(app: &mut App) {
    answered(
        app,
        format!(
            "The queue works like this:\n\n```mermaid\n{SYNC_DRAWN}```\n\nTry it:\n\n```sh\npnpm test\n```"
        ),
    );
}

/// A thread whose agent ended with this.
fn answered(app: &mut App, answer: String) {
    let held = fill(app);
    let id = titled(app, "Fix the flaky checkout test").expect("it is one of the threads");
    let conversation = held.iter().find(|it| it.0 == id).map(|it| it.1.clone());
    let mut conversation = conversation.expect("it was said");
    if let Some(ItemKind::Text { text }) = conversation.items.iter_mut().map(|it| &mut it.kind).next_back() {
        *text = answer;
    }
    app.open(id);
    app.hear(News::Conversation(id, conversation));
}

/// A chart the agent drew above its answer.
/// The page is there, but not its picture.
fn page_on_its_way(app: &mut App) -> HtmlPage {
    let held = fill(app);
    let id = titled(app, "Fix the flaky checkout test").expect("it is one of the threads");
    let conversation = held.iter().find(|it| it.0 == id).map(|it| it.1.clone());
    let mut conversation = conversation.expect("it was said");
    let page = HtmlPage { title: "Runs of the checkout test".into(), path: "chart.html".into(), height: 240 };
    let last = conversation.items.last().expect("there is an answer").clone();
    let drawn = Item { id: ItemId::new(), kind: ItemKind::Page(page.clone()), ..last };
    conversation.items.insert(conversation.items.len() - 1, drawn);
    app.open(id);
    app.hear(News::Conversation(id, conversation));
    page
}

fn page(app: &mut App) -> HtmlPage {
    let page = page_on_its_way(app);
    let (wide, high) = (1456, 480);
    let shade = |(x, y): (u32, u32)| {
        let (bar, inside) = (x / 182, (24..158).contains(&(x % 182)));
        let top = high - 40 - [60, 110, 90, 200, 260, 220, 330, 400][bar as usize % 8];
        match (inside && (top..high - 40).contains(&y), y == high - 40) {
            (true, _) => [52, 107, 241, 255],
            (_, true) => [130, 130, 130, 255],
            _ => [0; 4],
        }
    };
    let pixels: Vec<u8> = (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))).flat_map(shade).collect();
    let image = rune::ClipboardImage::from_rgba(wide, high, &pixels).expect("it has a size");
    app.pictures.start(std::sync::Arc::new(|| {}));
    let asked = crate::html::Asked {
        path: page.path.clone(),
        width: 728,
        colors: Default::default(),
        dark: true,
        file: false,
        mark: 1,
    };
    let bytes = image.png().to_vec();
    let _ = app.pictures.part("1-0", &bytes.clone().into()).map(|it| it.wait().is_ok());
    app.page_drawn(asked, Ok((vec![Blob(bytes)], 240)));
    page
}

/// Two drafts put aside, one of them with files.
fn stashed(app: &mut App) {
    show(app, "Sync offline edits on reconnect");
    let texts = ["Add a test for two tabs", "Open a pull request and mention that the last write wins."];
    let kept = texts.map(|text| Stashed { text: text.into(), at: NOW, ..Stashed::default() });
    app.stash.kept = kept.to_vec();
}

/// Messages with images, files and names of files and skills.
fn sent(app: &mut App) {
    let held = fill(app);
    let id = titled(app, "Fix the flaky checkout test").expect("it is one of the threads");
    let conversation = held.iter().find(|it| it.0 == id).map(|it| it.1.clone());
    let mut conversation = conversation.expect("it was said");
    let images = [
        picture("before.png", (960, 600)),
        picture("after.png", (600, 600)),
        picture("phone.png", (360, 640)),
    ];
    app.pictures.start(std::sync::Arc::new(|| {}));
    for image in &images {
        let _ = app.pictures.get(&image.path).map(|it| it.wait().is_ok());
    }
    let plan = plain(std::path::Path::new("docs/checkout-plan.pdf"));
    let [one, two, three] = images;
    let mut messages = [
        ("$review what @tests/checkout.test.ts waits for.", vec![one.clone(), two, three]),
        ("", vec![one, plan]),
    ]
    .into_iter();
    for item in &mut conversation.items {
        if let ItemKind::User { text, attachments } = &mut item.kind
            && let Some((said, files)) = messages.next()
        {
            (*text, *attachments) = (said.into(), files);
        }
    }
    app.open(id);
    app.hear(News::Conversation(id, conversation));
    app.draft_mut().clear();
    skills(app);
}

fn titled(app: &App, title: &str) -> Option<ThreadId> {
    app.state.threads.values().find(|it| it.title == title).map(|it| it.id)
}

/// The menu of a thread that is not open, where a press on its row opens it.
pub fn thread_menu(app: &mut App, submenu: Option<Submenu>) {
    show(app, "Sync offline edits on reconnect");
    app.list.menu =
        titled(app, "Fix the flaky checkout test").map(|it| (it, PointerPress { x: 119.0, y: 352.0 }));
    app.list.submenu = submenu;
}

/// One of the pages about short texts, with everything on it open.
fn writing(app: &mut App, page: Page, change: fn(&mut Writing)) {
    seed(app);
    if let Some(account) = app.accounts.iter_mut().find(|it| it.id == "codex") {
        account.models.push(Model::new("gpt-6-luna", "GPT-6 Luna"));
    }
    app.writing_known(super::writes());
    app.set_writing(change);
    (app.folds.writing, app.folds.commits) = (true, true);
    app.page = Some(page);
}

/// Every account has a color of its own.
pub fn colored(app: &mut App) {
    for (account, color) in app.accounts.iter_mut().zip(["#16a34a", "#db2777", "#2563eb"]) {
        account.setup.get_or_insert_default().color = color.into();
    }
}

/// A film and a sound that the user sent, and others in the answer.
fn played(app: &mut App) {
    use super::previews::{FILM, kept, silence};
    let held = fill(app);
    let id = titled(app, "Fix the flaky checkout test").expect("it is one of the threads");
    let conversation = held.iter().find(|it| it.0 == id).map(|it| it.1.clone());
    let mut conversation = conversation.expect("it was said");
    let film = kept("checkout.mp4", FILM);
    let (sound, own) = (kept("interview.wav", &silence(83)), kept("question.wav", &silence(12)));
    let asked = conversation.items.iter_mut().rev().find_map(|it| match &mut it.kind {
        ItemKind::User { attachments, .. } => Some(attachments),
        _ => None,
    });
    *asked.expect("it was asked") = [&film, &own].map(|it| crate::attach::plain(it)).to_vec();
    if let Some(ItemKind::Text { text }) = conversation.items.last_mut().map(|it| &mut it.kind) {
        let [film, sound] = [&film, &sound].map(|it| it.display());
        *text = format!(
            "This is how it looks now:\n\n![The checkout](<{film}>)\n\nAnd what the customer said:\n\n![The interview](<{sound}>)"
        );
    }
    app.open(id);
    let files = vec![crate::attach::plain(&film)];
    app.attached.insert(app.open, crate::attach::Attached { files, pending: 0 });
    app.previews.wait_for(&film);
    app.hear(News::Conversation(id, conversation));
}

/// An answer that names pull requests and issues, with the pointer on one of them.
fn numbered(app: &mut App, on: &str) {
    let held = fill(app);
    let id = titled(app, "Sync offline edits on reconnect").expect("it is one of the threads");
    let conversation = held.iter().find(|it| it.0 == id).map(|it| it.1.clone());
    let mut conversation = conversation.expect("it was said");
    if let Some(ItemKind::Text { text }) = conversation.items.last_mut().map(|it| &mut it.kind) {
        *text =
            "The queue is in place. #41 has to go in first, since both change the checkout test, and then \
                 this closes #44."
                .into();
    }
    app.open(id);
    app.hear(News::Conversation(id, conversation));
    let project = app.project().expect("it has one");
    let issue = super::issues::all().into_iter().find(|it| it.number == 44).map(Box::new);
    let detail = crucible_proto::IssueDetail { issue, ..Default::default() };
    app.hear(News::IssueDetail(project, 44, Ok(detail)));
    let link = crucible_kit::Link::Number(on.into());
    app.peek_at(link, [560.0, 400.0, 28.0, 20.0]);
}

/// The film the user sent, over the whole window.
fn played_large(app: &mut App) {
    played(app);
    let film = app.attached().first().expect("it was attached").clone();
    app.enlarge(film);
}

/// A tool that gave back pictures, in its open step.
fn given(app: &mut App) {
    let held = fill(app);
    let id = titled(app, "Fix the flaky checkout test").expect("it is one of the threads");
    let conversation = held.iter().find(|it| it.0 == id).map(|it| it.1.clone());
    let mut conversation = conversation.expect("it was said");
    let images = vec![picture("image-1", (960, 600)), picture("image-2", (360, 640))];
    app.pictures.start(std::sync::Arc::new(|| {}));
    let tool = conversation.items.iter_mut().rev().find_map(|it| match &mut it.kind {
        ItemKind::Tool(tool) if tool.diff.is_none() => Some(tool),
        _ => None,
    });
    if let Some(tool) = tool {
        let title = "Take a picture of the page".into();
        (tool.class, tool.title, tool.output) = (ToolClass::Other, title, String::new());
        tool.images.clone_from(&images);
    }
    app.open(id);
    for image in &images {
        let _ = app.pictures.get(&image.path).map(|it| it.wait().is_ok());
    }
    app.hear(News::Conversation(id, conversation));
    app.chat.open_all();
}

/// An answer that shows a picture among its words.
fn pictured(app: &mut App) {
    let held = fill(app);
    let id = titled(app, "Fix the flaky checkout test").expect("it is one of the threads");
    let conversation = held.iter().find(|it| it.0 == id).map(|it| it.1.clone());
    let mut conversation = conversation.expect("it was said");
    let image = picture("checkout.png", (960, 600));
    app.pictures.start(std::sync::Arc::new(|| {}));
    if let Some(ItemKind::Text { text }) = conversation.items.last_mut().map(|it| &mut it.kind) {
        *text =
            format!("The total is shown now:\n\n![The checkout](<{}>)\n\nNothing else moved.", image.path);
    }
    app.open(id);
    let _ = app.pictures.get(&image.path).map(|it| it.wait().is_ok());
    app.hear(News::Conversation(id, conversation));
}
