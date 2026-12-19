//! The Crucible window. Everything it shows comes from the daemon, which keeps working without it.

// Without a console of its own. Tests and development builds keep theirs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actions;
mod agents;
mod app;
mod attach;
mod branch;
mod broken;
mod commit;
mod composer;
mod confirm;
mod daemon;
#[cfg(debug_assertions)]
mod demo;
mod files;
mod info;
mod link;
mod making;
mod marks;
mod memory;
mod notices;
mod overview;
mod palette;
mod picker;
mod reason;
mod restore;
mod said;
mod settings;
mod sidebar;
mod sorting;
mod storage;
mod tabs;
mod terminals;
#[cfg(test)]
mod tests;
mod themes;
mod view;
mod worktree;

use crucible_client::{Profile, launch};
use crucible_kit::Texts;
use crucible_proto::ThreadId;
use crucible_theme::fonts;
use rune::{App as Window, AppHandle, AppSpec, Chrome, Key, KeyEvent, Tx};

use rune_notify::{Identity, Notification};

use app::App;
use link::Link;
use notices::Told;

/// What systems know the app by. The packages say the same.
const ID: &str = "io.github.mosescommitsfraud.crucible";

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
    let window = Window::new(spec).on_ime(App::compose).on_modifiers(|app, mods, _| {
        for (_, pane) in app.panes() {
            pane.link_with(mods.cmd);
        }
    });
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
    } else if key.is_command('d') && key.mods.shift && app.can_split() {
        app.split_terminal(tx);
    } else if key.is_command('d') && app.open.is_some() {
        app.toggle_changes();
    } else if key.is_command('j') && app.open.is_some() {
        app.toggle_terminal(tx);
    } else if key.is_command('e') && app.open.is_some() {
        app.toggle_files();
    } else if key.is_command('s') && app.tab == tabs::Tab::Files {
        app.save_file();
    } else if key.is_command('f') && key.mods.shift && app.open.is_some() {
        app.find_contents(tx);
    } else if key.is_command('f') && app.looks_beside() {
        app.find_beside(tx);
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
    } else if key.key == Key::Escape && app.palette.is_none() && app.list.marks.any() {
        app.list.marks.clear();
    } else if key.is_command('k') {
        app.toggle_palette(tx);
    } else {
        return app.action_key(key, tx);
    }
    true
}

/// A click on a notification leads to the thread it is about. The system only takes them from an installed app.
fn hear_clicks(window: AppHandle<App>) {
    let identity = Identity::new(ID, "Crucible");
    if let Err(error) = rune_notify::register(&identity) {
        eprintln!("no notifications: {error}");
    }
    rune_notify::on_click(move |click| {
        let Ok(thread) = click.id.parse::<ThreadId>() else { return };
        match click.activation_token() {
            Some(token) => window.activate(token),
            None => window.open(),
        }
        window.update(move |app, _| app.open_told(thread));
    });
}

/// A newer one about the same thread takes the place of this one.
fn tell(Told { thread, title, why }: Told) {
    let languages = rune::system_languages();
    let text = why.text(Texts::of(languages.first().map(String::as_str)));
    rune_notify::post(&Notification::new(thread.to_string(), title).body(text));
}

/// The program is also what installs and uninstalls it on Windows. Both end it here.
#[cfg(windows)]
fn install() {
    use rune_update::win_install::{cli, product::ProductSpec};
    let data = || Profile::from_environment().ok().map(|it| it.data().to_owned());
    let product = || {
        let programs = ["crucible.exe", "crucibled.exe"].map(str::to_owned);
        ProductSpec::new("Crucible", ID, "crucible-desktop.exe", env!("CARGO_PKG_VERSION"))
            .with_scheme("")
            .with_homepage(env!("CARGO_PKG_REPOSITORY"))
            .with_allowed_existing_exes(programs.to_vec())
            .with_protected_data_dirs(data().into_iter().collect())
    };
    cli::run_if_asked_with_product(|| Some(product()), data);
}

fn main() {
    #[cfg(windows)]
    install();
    rune::set_app_id(ID);
    let window = window();
    let handle = window.handle();
    hear_clicks(handle.clone());
    window
        .on_ready(move |_| {
            let news = handle.clone();
            handle.update(move |app, tx| {
                let link = Profile::from_environment().and_then(|profile| {
                    if let Err(error) = app.remember(profile.data()) {
                        app.problem = Some(reason::own(&error));
                    }
                    tx.set_color_scheme(app.settings.scheme());
                    Link::start(profile, launch, move |it| news.update(move |app, tx| app.hear_in(it, tx)))
                });
                app.teller = Some(Box::new(tell));
                app.editors = files::editors();
                match link {
                    Ok(link) => app.link = Some(link),
                    Err(error) => app.problem = Some(reason::own(&error)),
                }
            });
        })
        .run();
}
