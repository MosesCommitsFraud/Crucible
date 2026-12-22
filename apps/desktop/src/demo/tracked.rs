//! Projects with more than one repository.

use crucible_proto::{
    Changes, Compared, Folder, FolderState, Outgoing, ProjectFolder, ProjectId, Touched, TrackedFolder,
    TurnState,
};
use rune::Tx;

use super::overview;
use crate::app::App;
use crate::commit::Leaving;
use crate::link::News;
use crate::settings::Page;
use crate::tabs::Tab;
use crate::tracked::Listed;

/// Two in the project's folder, two from elsewhere of which one is gone, and one that could be added.
fn several(app: &mut App) -> ProjectId {
    overview(app);
    app.page = Some(Page::Projects);
    let project = app.state.projects.values_mut().find(|it| it.name == "website").expect("it is there");
    let (id, root) = (project.id, project.root.clone());
    let near = root.trim_end_matches("website").to_owned();
    let folder = |name: &str, found: bool, state: FolderState| ProjectFolder {
        path: if found { format!("{root}/{name}") } else { format!("{near}{name}") },
        name: name.rsplit('/').next().unwrap_or(name).into(),
        found,
        state,
        address: None,
    };
    let folders = vec![
        folder("docs", false, FolderState::Git),
        folder("notes", false, FolderState::Plain),
        folder("old-api", false, FolderState::Missing),
        folder("api", true, FolderState::Git),
        folder("packages/theme", true, FolderState::Git),
    ];
    let added = folders.iter().filter(|it| !it.found);
    project.tracked =
        added.map(|it| TrackedFolder { path: it.path.clone(), name: it.name.clone() }).collect();
    let offered = vec![TrackedFolder { path: format!("{near}design"), name: "Design".into() }];
    app.show_scope(Some(id));
    app.tracked_known(id, Listed { folders, offered });
    id
}

pub fn settings(app: &mut App) {
    several(app);
}

pub fn adding(app: &mut App) {
    let id = several(app);
    app.add_tracked(id, &mut Tx::default());
    let path = app.tracked.adding.as_ref().map(|it| it.path.text.clone()).unwrap_or_default();
    let folders = ["api", "design", "docs", "website"].map(str::to_owned).to_vec();
    let found = Folder { path: path.trim_end_matches(['/', '\\']).into(), above: Some("/".into()), folders };
    app.tracked_folder_known(&path, &Ok(found));
}

/// A thread in the project's folder that changed one of the other repositories and was given two more.
pub fn beside(app: &mut App, open: bool) {
    super::conversation(app, TurnState::Finished);
    let thread = app.open.and_then(|it| app.state.threads.get_mut(&it)).expect("it is shown");
    (thread.branch, thread.base) = (None, None);
    let (thread, project) = (thread.id, thread.project.expect("it is in one"));
    let known = app.state.projects.get_mut(&project).expect("it is there");
    let near = format!("{}-", known.root);
    let folder = |name: &str| TrackedFolder { path: format!("{near}{name}"), name: name.into() };
    let all = ["docs", "website", "billing", "design-system"].map(folder);
    known.tracked = all.to_vec();
    let folders = all.iter().map(|it| ProjectFolder {
        path: it.path.clone(),
        name: it.name.clone(),
        found: false,
        state: FolderState::Git,
        address: None,
    });
    app.tracked_known(project, Listed { folders: folders.collect(), offered: Vec::new() });
    let own = Outgoing { branch: Some("main".into()), onto: None, ..super::outgoing(false) };
    app.leaving = Some(Leaving { found: own, ..Leaving::default() });
    let at = |app: &mut App, name: &str, news: News| {
        app.hear(News::Within(folder(name).path, Box::new(news)));
    };
    for (name, branch, lines) in [
        ("website", "feature/pricing-table", (48, 12)),
        ("docs", "main", (3, 0)),
        ("billing", "main", (0, 0)),
    ] {
        app.pin_repository(folder(name));
        let found = Outgoing {
            branch: Some(branch.into()),
            uncommitted: lines != (0, 0),
            commits: Vec::new(),
            ..super::outgoing(false)
        };
        at(app, name, News::Outgoing(thread, 1, Some(found)));
        let files = vec![Touched { path: "README.md".into(), lines: Some(lines) }];
        at(app, name, News::Uncommitted(thread, Ok(files)));
    }
    at(app, "website", News::Pull(thread, Some(super::pull()), false));
    app.unfold_repository(&folder(if open { "website" } else { "billing" }).path);
}

/// What is changed in one of them, beside the chat.
pub fn changes(app: &mut App) {
    beside(app, true);
    app.show_beside(Tab::Changes);
    let thread = app.open.expect("it is shown");
    let website = app.beyond.unfolded().expect("one is").to_owned();
    app.look_into(Some(TrackedFolder { path: website.clone(), name: "website".into() }));
    let compared = Compared {
        head: Some("feature/pricing-table".into()),
        base: Some("origin/main".into()),
        ..Compared::default()
    };
    let changes = Changes { patch: super::CHANGES.into(), ..Changes::default() };
    for news in [News::Compared(thread, Ok(Some(compared))), News::Changes(thread, Ok(Some(changes)))] {
        app.hear(News::Within(website.clone(), Box::new(news)));
    }
}
