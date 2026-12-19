//! The Crucible window. Everything it shows comes from the daemon, which keeps working without it.

mod app;
mod attach;
mod branch;
mod commit;
mod composer;
mod confirm;
#[cfg(debug_assertions)]
mod demo;
mod info;
mod link;
mod memory;
mod overview;
mod palette;
mod picker;
mod reason;
mod restore;
mod settings;
mod sidebar;
mod storage;
mod terminals;
#[cfg(test)]
mod tests;
mod themes;
mod view;
mod worktree;

use crucible_client::{Profile, launch};
use crucible_theme::fonts;
use rune::{App as Window, AppSpec, Chrome, Key, KeyEvent, Tx};

use app::App;
use link::Link;

/// The window without a connection, as tests and stills use it.
fn window() -> Window<App> {
    let spec = AppSpec {
        min_size: Some((720.0, 480.0)),
        fonts: fonts::FILES,
        families: fonts::FAMILIES,
        on_key: Some(on_key),
        poll: Some(App::tick),
        setup: Some(|app: &mut App, waker| app.pictures.start(waker)),
        #[cfg(debug_assertions)]
        scenes: demo::SCENES,
        ..AppSpec::new("Crucible", (1280.0, 820.0), App::new, view::view)
    };
    let window = Window::new(spec).on_ime(App::compose);
    let window = window.on_close(|app, _| app.save()).on_quit(|app, _| app.save());
    window.transparent(true).chrome(Chrome {
        full_size_content: true,
        traffic_lights: Some((18.0, 30.0)),
        drag_regions: true,
    })
}

fn on_key(app: &mut App, key: &KeyEvent, tx: &mut Tx) -> bool {
    if key.is_command('b') {
        app.sidebar = !app.sidebar;
    } else if key.is_command('n') {
        app.new_thread(None);
    } else if key.is_command('d') && app.open.is_some() {
        app.toggle_changes();
    } else if key.is_command('j') && app.open.is_some() {
        app.toggle_terminal(tx);
    } else if key.is_command('f') && app.finds_changes() {
        app.review.find(tx);
    } else if key.is_command(',') {
        app.toggle_settings();
    } else if key.is_command('+') || key.is_command('=') {
        app.settings.resize(true);
    } else if key.is_command('-') {
        app.settings.resize(false);
    } else if key.is_command('0') {
        app.settings.size = 100;
    } else if key.key == Key::Escape && app.page.is_some() && app.palette.is_none() {
        app.page = None;
    } else if key.is_command('k') {
        app.toggle_palette(tx);
    } else {
        return false;
    }
    true
}

fn main() {
    let window = window();
    let handle = window.handle();
    window
        .on_ready(move |_| {
            let news = handle.clone();
            handle.update(move |app, tx| {
                let link = Profile::from_environment().and_then(|profile| {
                    if let Err(error) = app.remember(profile.data()) {
                        app.problem = Some(reason::own(&error));
                    }
                    tx.set_color_scheme(app.settings.scheme());
                    Link::start(profile, launch, move |it| news.update(move |app, _| app.hear(it)))
                });
                match link {
                    Ok(link) => app.link = Some(link),
                    Err(error) => app.problem = Some(reason::own(&error)),
                }
            });
        })
        .run();
}
