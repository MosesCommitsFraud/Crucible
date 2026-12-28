//! The Crucible window. Everything it shows comes from the daemon, which keeps working without it.

// Without a console of its own. Tests and development builds keep theirs.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod about;
mod access;
mod actions;
mod afar;
mod against;
mod agents;
mod ahead;
mod alike;
mod aloud;
mod app;
mod approval;
mod areas;
mod artifacts;
mod aside;
mod asks;
mod attach;
mod away;
mod background;
mod banner;
mod beginnings;
mod begun;
mod beneath;
mod beyond;
mod bookmarks;
mod branch;
mod bringing_back;
mod broken;
mod browser;
mod carry;
mod checkout;
mod choice;
mod cite;
mod clear;
mod commit;
mod compact;
mod composer;
mod confirm;
mod context;
mod daemon;
mod defaults;
mod deleting;
#[cfg(debug_assertions)]
mod demo;
mod desk;
mod dragged;
mod drawings;
mod drifted;
mod emblem;
mod enlarged;
mod environments;
mod everything;
mod faces;
mod field;
mod files;
mod first;
mod floating;
mod forwards;
#[cfg(debug_assertions)]
mod gallery;
mod generators;
mod goal;
mod graph;
mod guides;
mod handing;
mod header;
mod heard;
mod held;
mod helper;
mod hero;
mod history;
mod hosts;
mod html;
mod inbox;
mod info;
mod issue_list;
mod issue_page;
mod issues;
mod licenses;
mod limited;
mod link;
mod link_menu;
mod links;
mod local;
mod lost;
mod machine;
mod making;
mod marks;
mod mcp;
mod memory;
mod menus;
mod merge_queue;
mod modes;
mod moving;
mod next;
mod notices;
mod others;
mod outputs;
mod outside;
mod overview;
mod palette;
mod pasted;
mod peek;
mod picker;
mod picture_menu;
mod pill;
mod place;
mod placing;
mod plan;
mod point;
mod prefetch;
mod preparing;
mod previews;
mod project;
mod publish;
mod pull;
mod pull_list;
mod pull_page;
mod pulls;
mod question;
mod queue;
mod quitting;
mod ready;
mod reason;
mod recall;
mod recent;
mod reference;
mod releases;
mod reply;
mod repos;
mod restore;
mod reviews;
mod rewind;
mod rules;
mod run_on;
mod runs;
mod said;
mod scene;
mod screen;
mod secrets;
mod sending;
mod services;
mod settings;
mod settled;
mod sheet;
mod shifts;
mod shortcuts;
mod sidebar;
mod sliding;
mod snooze;
mod sorting;
mod sounds;
mod stand;
mod start;
mod stash;
mod steps;
mod stirs;
mod storage;
mod strain;
mod strip;
mod subagents;
mod suggest;
mod sure;
mod sweep;
mod sync;
mod table;
mod tabs;
mod templates;
mod terminals;
#[cfg(test)]
mod tests;
mod themes;
mod toasts;
mod tracked;
mod trees;
mod trouble;
mod typefaces;
mod typing;
mod unanswered;
mod unsent;
mod updates;
mod usage;
mod used_up;
mod view;
mod views;
mod vms;
mod voice;
mod watch;
mod way;
mod wishes;
mod work_on;
mod workspace;
mod worktree;
mod writing;

use crucible_client::{Profile, launch};
use crucible_proto::ThreadId;
use crucible_theme::{fonts, size};
use rune::{App as Window, AppHandle, AppSpec, Key, KeyEvent, Titlebar, Tx};

use rune_notify::{Identity, Notification};

use app::App;
use link::Link;
use notices::{Say, Told};

/// What systems know the app by. The packages say the same.
const ID: &str = "io.github.mosescommitsfraud.crucible";

/// The window without a connection, as tests and stills use it.
fn window() -> Window<App> {
    let spec = AppSpec {
        min_size: Some(settings::SMALLEST),
        fonts: fonts::FILES,
        families: fonts::FAMILIES,
        on_key: Some(on_key),
        poll: Some(App::tick),
        setup: Some(|app: &mut App, waker| {
            app.pictures.start(waker.clone());
            app.screens.start(waker.clone());
            app.browser.start(waker.clone());
            app.emblems.start(waker.clone());
            app.math.set_waker(waker.clone());
            app.previews.start(waker.clone());
            app.theme_port.start(waker.clone());
            faces::start(waker);
            app.language = rune::system_languages().into_iter().next();
            #[cfg(debug_assertions)]
            if let Some(language) = demo::language() {
                app.settings.language = language;
            }
            #[cfg(debug_assertions)]
            if let Some(theme) = demo::theme() {
                app.settings.theme = themes::both(theme);
            }
        }),
        #[cfg(debug_assertions)]
        scenes: demo::SCENES,
        ..AppSpec::new("Crucible", (1340.0, 820.0), App::new, view::view)
    };
    let window = Window::new(spec).on_ime(App::compose).on_key_capture(App::first_key);
    let window = window.on_key_up_capture(App::key_let_go).on_quit_key(App::quit_menu_key);
    let window = window.on_modifiers(|app, mods, _| {
        app.number_threads(mods.cmd && !mods.shift && !mods.alt);
        app.pull_list.quick.held = mods.shift && !mods.cmd && !mods.ctrl && !mods.alt && !mods.logo;
        for (_, pane) in app.panes() {
            pane.link_with(mods.cmd);
        }
    });
    let window = window.on_close(|app, _| app.window_closed()).on_quit(|app, _| app.window_closed());
    // Every system draws its own buttons into it: macOS at the left, Windows and Linux at the right.
    window.titlebar(Titlebar::new(size::BAR).traffic_lights(16.0, 19.0))
}

fn on_key(app: &mut App, key: &KeyEvent, tx: &mut Tx) -> bool {
    // Held, it closes one thing and not whatever lies below that as well.
    if app.voice_key(key) || app.shortcut_key(key, tx) || key.key == Key::Escape && tx.key_repeat() {
        return true;
    }
    if key.key == Key::Escape && app.page.is_some() && app.palette.is_none() {
        app.step_back();
    } else if key.key == Key::Escape && app.palette.is_none() && app.list.marks.any() {
        app.list.marks.clear();
    } else if key.key == Key::Escape && app.unpick_tabs() {
        // They are only marked.
    } else if key.key == Key::Escape && app.board.is_some() && app.palette.is_none() && app.doubt.is_none() {
        app.leave_board();
    } else {
        return app.choose_by_key(key, false, tx)
            || app.action_key(key, tx)
            || app.surface_letter(key, tx)
            || app.guide_key(key, tx)
            || app.type_on(key, tx);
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
        let notice = click.id.strip_prefix(NOTICE).map(str::to_owned);
        let thread = click.id.parse::<ThreadId>().ok();
        let guide = click.id.strip_prefix(GUIDE).and_then(|it| it.split_once('/'));
        let guide = guide.and_then(|it| Some((it.0.parse().ok()?, it.1.parse().ok()?)));
        if notice.is_none() && thread.is_none() && guide.is_none() {
            return;
        }
        match click.activation_token() {
            Some(token) => window.activate(token),
            None => window.open(),
        }
        window.update(move |app, _| match (&notice, thread, guide) {
            (Some(id), ..) => app.open_told_notice(id),
            (_, Some(thread), _) => app.open_told(thread),
            (.., Some((project, number))) => app.open_guide(project, number),
            _ => {}
        });
    });
}

/// A newer one about the same thread takes the place of the one before.
fn tell(say: Say) {
    match say {
        Say::Show(Told { thread, title, why }) => {
            let languages = rune::system_languages();
            let what = why.text(settings::spoken(languages.first().map(String::as_str)));
            rune_notify::post(&Notification::new(thread.to_string(), what).body(title));
        }
        Say::Guide { run, failed } => {
            let languages = rune::system_languages();
            let texts = settings::spoken(languages.first().map(String::as_str));
            let (title, about) = run.said(failed, texts);
            let id = format!("{GUIDE}{}/{}", run.project, run.number);
            rune_notify::post(&Notification::new(id, title).body(about));
        }
        Say::Play(sound) => sound.play(),
        Say::Forget(threads) => {
            let threads: Vec<_> = threads.iter().map(ThreadId::to_string).collect();
            rune_notify::remove(&threads.iter().map(String::as_str).collect::<Vec<_>>());
        }
    }
}

/// One about the forge, or how many of those are unread for the sign of the program.
fn herald(heard: inbox::Heard) {
    match heard {
        inbox::Heard::Notice { id, title, why } => {
            let languages = rune::system_languages();
            let text = inbox::why(why, settings::spoken(languages.first().map(String::as_str)));
            rune_notify::post(&Notification::new(format!("{NOTICE}{id}"), title).body(text));
        }
        inbox::Heard::Unread(0) => drop(rune_notify::clear_badge()),
        inbox::Heard::Unread(count) => drop(rune_notify::set_badge(count)),
    }
}

/// Marks a notification about the forge, apart from those about threads.
const NOTICE: &str = "inbox:";
const GUIDE: &str = "guide:";

/// What the window's own buttons are called where the window draws them itself.
fn caption(label: rune::Label<'_>) -> Option<String> {
    let languages = rune::system_languages();
    let texts = settings::spoken(languages.first().map(String::as_str));
    let name = match label {
        rune::Label::Minimize => texts.minimize,
        rune::Label::Maximize => texts.maximize,
        rune::Label::Restore => texts.restore_window,
        rune::Label::Close => texts.close,
        _ => return None,
    };
    Some(name.to_owned())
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

/// A still or a scripted run without a window keeps away from what the user has.
fn profile() -> anyhow::Result<Option<Profile>> {
    if rune::is_headless() { Profile::named() } else { Profile::from_environment().map(Some) }
}

fn main() {
    // The process that turns speech into text is this program as well.
    if std::env::args().nth(1).as_deref() == Some(crucible_voice::worker::ARGUMENT) {
        crucible_voice::worker::main();
    }
    #[cfg(windows)]
    install();
    rune::set_app_id(ID);
    rune::set_labels(caption);
    let mut window = window();
    if place::is_kept() {
        let kept = Profile::from_environment().ok().and_then(|it| memory::place(it.data()));
        window = window.on_placement(App::window_placed);
        if let Some(it) = kept {
            window = window.window_placement(it.opened());
        }
    }
    let handle = window.handle();
    hear_clicks(handle.clone());
    window
        .on_ready(move |_| {
            let profile = match profile() {
                Ok(None) => return,
                Ok(Some(profile)) => Ok(profile),
                Err(error) => Err(error),
            };
            let news = handle.clone();
            let handle_for_updates = handle.clone();
            handle.update(move |app, tx| {
                let link = profile.and_then(|profile| {
                    if let Err(error) = app.remember(profile.data()) {
                        app.problem = Some(reason::own(&error));
                    }
                    tx.set_color_scheme(app.settings.scheme());
                    app.apply_typefaces(tx);
                    app.fit_window(tx);
                    let later = handle_for_updates.clone();
                    let say = move |number, step| later.update(move |app, _| app.update_heard(number, step));
                    app.await_updates(profile.data(), std::sync::Arc::new(say));
                    let later = handle_for_updates.clone();
                    let say =
                        move |number, step| later.update(move |app, tx| app.voice_heard(number, step, tx));
                    if let Some(works) = voice::Real::new(profile.data(), std::sync::Arc::new(say)) {
                        app.await_voice(std::sync::Arc::new(works));
                    }
                    let data = profile.data().to_owned();
                    std::thread::spawn(move || screen::tidy(&data));
                    app.await_programs();
                    Link::start(profile, launch, move |it| news.update(move |app, tx| app.hear_in(it, tx)))
                });
                app.daemon.ours = crucible_client::ours();
                app.teller = Some(Box::new(tell));
                app.herald = Some(Box::new(herald));
                app.hour_cycle = Some(rune::system_hour_cycle());
                app.editors = files::editors();
                match link {
                    Ok(link) => app.connect(link),
                    Err(error) => app.problem = Some(reason::own(&error)),
                }
            });
        })
        .run();
}
