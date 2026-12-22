//! A project goes to another computer.

use crucible_proto::{FolderState, IgnoredFile, ProjectFolder, Reason};

use super::{Window, scene, texts};
use crate::link::News;

#[test]
fn a_project_goes_to_another_computer_with_the_files_the_user_saw() {
    let texts = texts();
    let mut window = Window::sized((1000.0, 900.0), |app| {
        *app = scene("place-menu");
        app.language = rune::system_languages().first().cloned();
    });
    window.settle();
    window.click("/run-on-more");
    window.settle();
    let act = texts.place_act.replacen("{}", "server", 1);
    assert!(window.shows(&act) && window.shows(texts.place_looking));
    let project = window.rt.state.placing.as_ref().unwrap().project;
    let hear = |window: &mut Window, news: News| {
        window.rt.update(|app, _| app.hear(news));
        window.settle();
    };
    // Nothing goes along that was not listed.
    window.rt.update(|app, _| app.clone_there());
    assert!(window.rt.state.clones.is_empty());
    let file = |path: &str, bytes| IgnoredFile { path: path.into(), bytes };
    let files = vec![file(".env", 10), file("big.bin", IgnoredFile::LARGEST + 1), file("crash.log", 20)];
    hear(&mut window, News::Ignored(project, String::new(), Ok((files, false))));
    assert!(window.rt.state.placing.as_ref().is_some_and(|it| !it.is_listed()));
    let folder = |path: &str, address: Option<&str>| ProjectFolder {
        path: path.into(),
        name: path.rsplit('/').next().unwrap().into(),
        found: false,
        state: FolderState::Git,
        address: address.map(str::to_owned),
    };
    let folders = vec![
        folder("/srv/docs", Some("https://github.com/example/docs.git")),
        folder("/srv/tool", Some("https://github.com/example/tool.git")),
        folder("/srv/own", None),
    ];
    hear(&mut window, News::Clonable(project, folders));
    assert!(window.shows(texts.place_no_address));
    window.click("/-srv-tool/take");
    window.settle();
    assert!(window.shows(&texts.place_clones.replacen("{}", "docs", 1)));
    assert!(window.shows("crash.log") && window.shows(texts.place_too_large));
    let taken = |window: &Window| window.rt.state.placing.as_ref().unwrap().taken().into_keys().collect();
    let names: Vec<String> = taken(&window);
    assert_eq!(names, [".env"]);
    window.click("/crash.log/take");
    window.settle();
    window.click("/.env/take");
    window.settle();
    let names: Vec<String> = taken(&window);
    assert_eq!(names, ["crash.log"]);

    window.click("/buttons/act");
    window.settle();
    assert!(window.rt.state.placing.is_none());
    let copy = window.rt.state.clones[0].project;
    // An old list of that computer does not know of it yet.
    hear(&mut window, News::Clones(Some("anna@server".into()), Vec::new()));
    assert_eq!(window.rt.state.clones.len(), 1);
    // What the user chose is still there if it did not work.
    hear(&mut window, News::Placed(copy, Err(Reason::NoSignIn.into())));
    assert!(window.rt.state.clones.is_empty() && has_problem(&window));
    assert_eq!(taken(&window).len(), 1);
    window.click("/buttons/act");
    window.settle();
    let copy = window.rt.state.clones[0].project;
    hear(&mut window, News::Placed(copy, Ok(Vec::new())));
    assert!(window.shows(&texts.placed.replacen("{}", "server", 1)));
    // Now the other repository follows, and is shown until it is there.
    let clones = |window: &Window| window.rt.state.clones.clone();
    let [other] = &clones(&window)[..] else { panic!("one more is wanted") };
    assert_eq!(other.name, "docs");
    hear(&mut window, News::Clones(Some("anna@server".into()), Vec::new()));
    assert_eq!(clones(&window).len(), 1);
    hear(&mut window, News::Beside(other.project, "docs".into(), Err(Reason::NoSignIn.into())));
    assert!(clones(&window).is_empty());
    assert!(window.shows(&texts.place_further_failed.replacen("{}", "docs", 1)));
}

fn has_problem(window: &Window) -> bool {
    window.rt.state.placing.as_ref().is_some_and(|it| it.problem.is_some())
}
