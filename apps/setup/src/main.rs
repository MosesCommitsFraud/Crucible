//! The setup of Crucible for Windows. It is a program of its own, small beside the one that it brings, and shows the
//! sign being cast while it works. Asked for anything on the command line, as by an update from within Crucible, it does
//! that without a window. Without a package, as `cargo run -p crucible-setup` starts it, it only plays.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

extern crate rune_small as rune;

mod mark;
mod metal;
#[cfg(windows)]
mod package;
mod texts;
mod window;
mod work;

use rune::{
    AppSpec, CloseResponse, ColorScheme, Key, KeyEvent, Titlebar, Tx, WindowOptions, set_app_id,
    system_languages,
};

use texts::Texts;
use window::{Phase, Setup};
use work::{Plan, Source};

/// Not that of Crucible, so that the taskbar keeps them apart.
const ID: &str = "io.github.mosescommitsfraud.crucible.setup";

fn texts() -> &'static Texts {
    texts::of(system_languages().first().map(String::as_str))
}

/// Does what the command line asks for, or installs everything if it asks for nothing, and ends the program then.
#[cfg(windows)]
fn work_unseen() {
    rune_update::win_install::run_if_asked_with_product(|| Some(package::product()), package::data);
}

fn source() -> Source {
    #[cfg(windows)]
    {
        let asked = std::env::args_os().len() > 1;
        if asked {
            work_unseen();
        }
        match package::Package::of_this() {
            Ok(Some(package)) => return Source::Package(package),
            Ok(None) if cfg!(any(debug_assertions, feature = "stills")) => {}
            Ok(None) | Err(_) => return Source::Broken,
        }
    }
    Source::Played(Plan::New)
}

fn on_key(setup: &mut Setup, key: &KeyEvent, tx: &mut Tx) -> bool {
    if tx.key_repeat() {
        return false;
    }
    match key.key {
        Key::Enter => setup.go_on(tx),
        Key::Escape if setup.phase != Phase::Works => tx.quit(),
        _ => return false,
    }
    true
}

fn main() {
    let source = source();
    set_app_id(ID);
    let spec = AppSpec {
        on_key: Some(on_key),
        poll: Some(Setup::tick),
        #[cfg(feature = "stills")]
        scenes: window::SCENES,
        ..AppSpec::without_init("Crucible Setup", window::SIZE, window::view)
    };
    spec.with_state(Setup::new(source, texts()))
        .window_options(WindowOptions::default().resizable(false))
        .titlebar(Titlebar::new(window::BAR).controls(false))
        .color_scheme(ColorScheme::Dark)
        .on_close_request(|setup, _| match setup.phase {
            Phase::Works => CloseResponse::Defer,
            _ => CloseResponse::Close,
        })
        .on_open_failed(|_, why, tx| {
            eprintln!("no window: {why}");
            #[cfg(windows)]
            work_unseen();
            tx.quit();
        })
        .run();
}
