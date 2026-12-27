//! One repository on two computers, which is one project.

use crucible_proto::{FolderState, IgnoredFile, Load, ProjectFolder, ProjectId, Repository, TurnState};

use super::Scene;
use crate::app::App;
use crate::link::News;
use crate::others::Thing;
use crate::settings::Page;

pub const SCENES: &[Scene] = &[
    ("joined", |app| {
        joined(app);
    }),
    ("joined-scope", |app| {
        joined(app);
        app.list.only.without = vec![None];
        app.toggle_scope(&mut rune::Tx::default());
    }),
    ("joined-new", |app| {
        let (here, _) = joined(app);
        app.new_thread(Some(here));
    }),
    ("joined-run-on", |app| {
        let (here, _) = joined(app);
        app.new_thread(Some(here));
        app.choosing_place = Some("run-on");
    }),
    ("joined-auto", |app| {
        let (here, _) = joined(app);
        app.environments.kept.balanced = true;
        app.new_thread(Some(here));
        let load = |cpu| Load { cpus: 8, cpu, memory_used: 20, memory_total: 100, ..Load::default() };
        for address in app.others.all.iter().map(|it| it.address.clone()).collect::<Vec<_>>() {
            app.hear(News::OtherLoad(address, Ok(load(10))));
        }
        app.hear(News::Load(Ok(load(80))));
        app.choosing_place = Some("run-on");
    }),
    ("place-menu", |app| {
        let project = alone(app);
        app.new_thread(Some(project));
        app.choosing_place = Some("run-on");
    }),
    ("place", |app| {
        let project = alone(app);
        app.new_thread(Some(project));
        app.ask_to_place(project, &mut rune::Tx::default());
        let file = |path: &str, bytes| IgnoredFile { path: path.into(), bytes };
        let files = vec![
            file(".env", 412),
            file("apps/web/.env.local", 96),
            file("crash.log", 48_200),
            file("notes/todo.txt", 1_310),
            file("trace.bin", 9_400_000),
        ];
        app.hear(News::Ignored(project, String::new(), Ok((files, false))));
        let root = app.state.projects[&project].root.clone();
        let folder = |path: String, name: &str, found, address: Option<&str>| ProjectFolder {
            path,
            name: name.into(),
            found,
            state: FolderState::Git,
            address: address.map(str::to_owned),
        };
        app.hear(News::Clonable(
            project,
            vec![
                folder("/srv/notizen".into(), "notizen", false, None),
                folder("/srv/docs".into(), "docs", false, Some("git@github.com:example/docs.git")),
                folder(
                    format!("{root}/packages/tools"),
                    "tools",
                    true,
                    Some("https://github.com/example/tools.git"),
                ),
            ],
        ));
    }),
    ("hand-over-bring", |app| {
        let project = alone(app);
        let thread = app
            .state
            .threads
            .values()
            .find(|it| it.project == Some(project) && app.state.active_turn(it.id).is_none());
        let Some(thread) = thread.map(|it| it.id) else { return };
        app.open(thread);
        app.ask_to_hand_over(thread);
    }),
    ("hand-over-trust", |app| {
        let (here, there) = joined(app);
        let to = app.home_of(Thing::Project(there));
        app.state.projects.get_mut(&there).into_iter().for_each(|it| it.trusted = false);
        let thread = app
            .state
            .threads
            .values()
            .find(|it| it.project == Some(here) && app.state.active_turn(it.id).is_none());
        let Some(thread) = thread.map(|it| it.id) else { return };
        app.open(thread);
        app.hand_over_to(thread, to);
    }),
    ("ports", |app| {
        serving(app);
    }),
    ("ports-palette", |app| {
        serving(app);
        app.open_palette(Some(crate::palette::View::Ports), &mut rune::Tx::default());
    }),
    ("joined-details", |app| {
        let (here, _) = joined(app);
        app.new_thread(Some(here));
        app.details.folders = true;
    }),
    ("joined-settings", |app| {
        let (here, _) = joined(app);
        app.show_scope(Some(here));
        app.page = Some(Page::Projects);
    }),
];

/// A thread on another computer with two servers, one of them reached from here.
fn serving(app: &mut App) {
    super::conversation(app, TurnState::Running);
    super::work(app);
    super::machines(app);
    let server = app.others.all[0].address.clone();
    let open = app.open.expect("a conversation is open");
    app.others.homes.put(Thing::Thread(open), &server);
    app.forwards.pretend(&server, 5173, 5173);
}

/// The project here and the one on the server, once both were looked at.
pub fn joined(app: &mut App) -> (ProjectId, ProjectId) {
    super::machines(app);
    let all: Vec<_> = app.state.projects.keys().copied().collect();
    let place = |away: bool| {
        let found = all.iter().find(|it| app.home_of(Thing::Project(**it)).is_some() == away);
        *found.expect("there is a project on both")
    };
    let (here, there) = (place(false), place(true));
    // A pinned one would stand above all folders.
    for thread in app.state.threads.values_mut().filter(|it| it.project == Some(there)) {
        thread.pinned = false;
    }
    for id in all {
        let home = [here, there].contains(&id).then(|| "github.com/example/crucible".to_owned());
        let repository = Repository {
            branch: Some("main".into()),
            branches: vec!["main".into()],
            servers: vec!["origin".into()],
            usual: Some("main".into()),
            home,
            within: Some(String::new()),
            address: None,
        };
        app.hear(News::Repository(id, Some(repository), false));
    }
    (here, there)
}

/// A project of this computer that no other one has.
fn alone(app: &mut App) -> ProjectId {
    super::machines(app);
    let here = app.state.projects.keys().find(|it| app.home_of(Thing::Project(**it)).is_none());
    let project = *here.expect("there is a project here");
    let repository = Repository {
        branch: Some("main".into()),
        branches: vec!["main".into()],
        servers: vec!["origin".into()],
        usual: Some("main".into()),
        home: Some("github.com/example/crucible".into()),
        within: Some(String::new()),
        address: Some("git@github.com:example/crucible.git".into()),
    };
    app.hear(News::Repository(project, Some(repository), false));
    project
}
