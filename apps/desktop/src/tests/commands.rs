//! Commands of the palette that are nowhere else, or do the same as keys.

use super::*;
use crate::link::News;
use crate::palette::View;

fn choose(window: &mut Window, name: &str) {
    window.command('k');
    window.settle();
    window.press(Key::Text(name.into()));
    window.press(Key::Enter);
    window.settle();
    assert!(window.rt.state.palette.is_none(), "{name}");
}

#[test]
fn the_palette_goes_on_from_where_the_keyboard_was() {
    let mut window = Window::new(|app| *app = scene("changes"));
    window.rt.update(|app, tx| app.write(tx));
    window.settle();
    let within = |window: &mut Window, area| {
        let mut is = false;
        window.rt.update(|_, tx| is = tx.focus_within(area));
        is
    };
    assert!(within(&mut window, "composer"));
    choose(&mut window, texts().focus_next_area);
    assert!(within(&mut window, "panel"));
    choose(&mut window, texts().focus_previous_area);
    assert!(within(&mut window, "composer"));
}

#[test]
fn a_session_is_started_again_and_lists_open_beside_the_chat() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    choose(&mut window, texts().show_issues_beside);
    assert_eq!(window.rt.state.panel.shown, Tab::Issues);
    choose(&mut window, texts().show_pulls_beside);
    assert_eq!(window.rt.state.panel.shown, Tab::Pulls);
    choose(&mut window, texts().restart_session);
    assert!(window.shows(texts().session_restarts) && window.shows(texts().session_restarts_detail));
}

#[test]
fn words_are_looked_for_in_the_page_that_is_shown() {
    let mut window = Window::new(|app| *app = scene("browser"));
    window.settle();
    choose(&mut window, texts().find_in_browser);
    assert!(window.rt.elements().iter().any(|it| it.path.contains("page-finding")));
}

#[test]
fn a_new_thread_begins_where_another_one_works() {
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    window.settle();
    let of = window.rt.state.thread().unwrap().clone();
    let name = texts().new_thread_on.replacen("{}", &of.branch.unwrap(), 1);
    choose(&mut window, &name);
    let app = &window.rt.state;
    assert_eq!((app.open, app.shared_tree().map(|it| it.id)), (None, Some(of.id)));
    assert!(window.rt.elements().iter().any(|it| it.path.ends_with("/where/shared-branch")));
}

#[test]
fn the_subagents_open_beside_the_chat_if_there_are_any() {
    let off = |window: &mut Window| {
        window.command('k');
        window.press(Key::Text(texts().show_agents.into()));
        window.settle();
        let line = window.rt.elements().into_iter().find(|it| it.path.ends_with("/subagents")).unwrap();
        window.press(Key::Enter);
        window.settle();
        line.path
    };
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor-subagents"));
    window.rt.state.panel.shown = Tab::Changes;
    off(&mut window);
    assert_eq!(window.rt.state.panel.shown, Tab::Subagents);
    let mut window = Window::sized((1440.0, 900.0), |app| *app = scene("harbor"));
    off(&mut window);
    assert!(window.rt.state.palette.is_some(), "there are none");
}

#[test]
fn a_new_project_gets_a_private_repository_if_its_box_is_ticked() {
    let mut window = Window::new(|app| *app = scene("harbor-add-private"));
    window.settle();
    let hosted = |window: &Window| window.rt.state.palette.as_ref().unwrap().hosted();
    let on = |host: &str| texts().create_private_on.replacen("{}", host, 1);
    assert!(window.shows(&on("GitHub")) && window.shows(&on("GitLab")));
    assert!(window.shows("mira/lighthouse"));
    assert_eq!(hosted(&window), None);
    window.press(Key::Down);
    window.press(Key::Enter);
    window.settle();
    let wished = hosted(&window).unwrap();
    assert_eq!((wished.host.kind, wished.repository.as_str()), (HostKind::Github, "mira/lighthouse"));
    assert!(wished.private);
    // Only one of them has it.
    window.press(Key::Down);
    window.press(Key::Enter);
    assert_eq!(hosted(&window).unwrap().host.kind, HostKind::Gitlab);
    window.press(Key::Enter);
    assert_eq!(hosted(&window), None);
}

#[test]
fn a_server_is_asked_for_a_repository_before_it_is_cloned() {
    const ADDRESS: &str = "https://github.com/team/tool.git";
    let mut window = Window::new(|app| {
        *app = scene("harbor");
        app.language = rune::system_languages().first().cloned();
    });
    let texts = texts();
    let begin = |window: &mut Window, typed: &'static str| {
        window.rt.update(move |app, tx| {
            app.open_palette(Some(View::Address(Some(HostKind::Github))), tx);
            app.palette.as_mut().unwrap().search = TextEdit::new(typed);
        });
        window.settle();
    };
    let view = |window: &Window| window.rt.state.palette.as_ref().and_then(|it| it.view());
    begin(&mut window, "team/");
    window.click_text(texts.look_up);
    window.settle();
    assert!(window.shows(texts.name_incomplete) && !window.shows(texts.not_reached));
    begin(&mut window, "team/tool");
    let answer = |window: &mut Window, result: Result<(), Failure>| {
        window.rt.update(move |app, _| {
            app.palette.as_mut().unwrap().adding.reaching = Some(ADDRESS.into());
            app.hear(News::Reached("https://github.com/other/tool.git".into(), Ok(())));
            assert!(!app.can_submit(), "it waits for this one");
            app.hear(News::Reached(ADDRESS.into(), result));
        });
        window.settle();
    };
    answer(&mut window, Err(Reason::Unknown.into()));
    assert!(window.shows(texts.not_reached));
    assert_eq!(view(&window), Some(View::Address(Some(HostKind::Github))));
    answer(&mut window, Ok(()));
    assert_eq!(view(&window), Some(View::Target));
}

#[test]
fn held_keys_do_most_things_once() {
    let mut window = Window::new(|app| {
        *app = scene("files");
        app.language = rune::system_languages().first().cloned();
    });
    let clipboard = rune::clipboard::memory();
    window.rt.use_clipboard(&clipboard);
    window.settle();
    let mods = Mods { cmd: true, ctrl: cfg!(not(target_os = "macos")), ..Mods::default() };
    let hold = |window: &mut Window, key: char, mods: Mods| {
        window.rt.key(KeyEvent { key: Key::Command(key), mods });
        for _ in 0..3 {
            window.rt.repeat_key(KeyEvent { key: Key::Command(key), mods });
        }
        window.settle();
    };
    // Back where it was after an even number of times.
    let shown = window.rt.state.sidebar;
    hold(&mut window, 'b', mods);
    assert_ne!(window.rt.state.sidebar, shown);
    window.rt.state.settings.size = 125;
    hold(&mut window, '-', mods);
    assert_eq!(window.rt.state.settings.size, 90, "the size of text goes on");

    // What the keys copied is said.
    window.rt.update(|app, _| app.toasts = crate::toasts::Toasts::default());
    hold(&mut window, 'c', Mods { shift: true, ..mods });
    assert!(!clipboard.text().unwrap().is_empty());
    let said = [texts().file_path_copied, texts().folder_path_copied, texts().thread_copied];
    assert!(said.iter().any(|it| window.shows(it)));
}
