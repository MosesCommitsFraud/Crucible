//! Pages of HTML as a browser shows them. The daemon draws them, and the thread's own browser shows them alive.

use crucible_chat::Page;
use crucible_kit::{Look, spinner, split_path};
use crucible_proto::HtmlPage;
use crucible_theme::font;
use rune::{Color, El, ScrollSpec, Tx, col, text};

use crate::app::App;

pub fn is_page(path: &str) -> bool {
    let end = path.rsplit_once('.').map(|it| it.1.to_ascii_lowercase());
    matches!(end.as_deref(), Some("html" | "htm"))
}

/// The full path of a file on the computer the thread works on.
fn there(app: &App, path: &str) -> String {
    let foreign = path.starts_with('/') || path.get(1..2) == Some(":");
    match app.thread().filter(|_| !foreign) {
        Some(thread) => format!("{}/{path}", thread.workdir),
        None => path.to_owned(),
    }
}

/// Shows a file in the thread's own browser.
pub fn browse(app: &mut App, path: &str, tx: &mut Tx) {
    let path = there(app, path);
    app.open_in_browser(path, tx);
}

pub fn view(app: &App, look: &Look, path: &str, version: &str, room: f32) -> El {
    let t = &look.theme.t;
    let page = HtmlPage { title: split_path(path).1.to_owned(), path: there(app, path), height: 0 };
    let all = col().key("html").w_full().grow(1.0).min_h(0.0);
    match app.page_of_file(look, &page, version, room) {
        Page::Waiting => all.center().child(spinner(look, 20.0, t.muted_foreground)),
        Page::Failed => {
            let said = text(look.texts.page_unloaded).font(font::SMALL).color(t.destructive).wrap();
            all.center().px(24.0).role("alert").child(said)
        }
        shown => all
            .fill(Color::WHITE)
            .scroll(ScrollSpec::default())
            .child(crucible_chat::page(look, &page, shown, room)),
    }
}
