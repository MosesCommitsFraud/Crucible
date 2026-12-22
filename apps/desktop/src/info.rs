//! What there is to know about the open thread, or the one that is being written: where it works, its branch and what
//! else the user wants to see. A card beside the chat, or a menu where there is no room for one. It is that of
//! DevBench, see THIRD_PARTY_NOTICES.md.

mod git;
mod going;
pub mod items;
mod lineage;
pub mod lines;
mod meters;
pub mod place;
mod tasks;

use std::cell::Cell;

use crucible_chat::GUTTER;
use crucible_kit::{Look, Texts};
use crucible_proto::Time;
use crucible_theme::size;
use rune::{El, PointerPress, ScrollSpec, col, el};
use rune_kit::{MenuState, Placement, Popover};

use crate::app::App;
use crate::header;
use items::Item;

/// What stays free between the lines of the chat and the card.
const CLEAR: f32 = 32.0;
/// The lines of the chat get no narrower beside it.
const LINES: f32 = 640.0;

/// What is open in the card, and where.
#[derive(Default)]
pub struct Details {
    /// Where the menu was opened that says what the card shows.
    choosing: Option<PointerPress>,
    /// And the one with the path of the folder.
    path: Option<PointerPress>,
    /// Where the line stands that opens the first of them.
    at: Cell<[f32; 4]>,
    /// The menu with what Git can do.
    pub git: MenuState,
    /// Where a new thread works is being chosen here.
    pub folders: bool,
    /// The whole list of what is to do is shown, and the agents that are done.
    all_tasks: bool,
    previous: bool,
    /// How high the card is.
    high: Cell<f32>,
    /// There is no card while a new thread is written.
    pub away: bool,
    /// When a computer was asked last how busy it is.
    pub load_at: Option<Time>,
}

/// Whether the card fits beside the lines of a chat this wide.
pub fn fits(pane: f32) -> bool {
    lines_end(pane) - GUTTER >= LINES
}

/// Whether there is a thread it can be about.
pub fn is_there(app: &App) -> bool {
    app.open.is_some() || header::starts(app)
}

/// Whether the user wants it beside the open thread.
pub fn shown(app: &App) -> bool {
    match &app.open {
        Some(thread) => !app.bare.contains(thread),
        None => !app.details.away,
    }
}

fn lines_end(pane: f32) -> f32 {
    pane - size::INFO - size::INFO_GAP - CLEAR
}

/// How much of the pane the chat is centred in, so that its lines, at most `most` wide, end before the card. That is
/// all of it as long as they do anyway.
pub fn lane(pane: f32, most: f32) -> f32 {
    let end = lines_end(pane);
    let lines = most.min(end - GUTTER);
    2.0 * ((pane - lines) / 2.0).min(end - lines) + lines
}

/// How high the card beside the open thread was drawn.
pub fn high(app: &App) -> f32 {
    app.details.high.get()
}

/// The card above the right side of a chat this wide and high, as high as what is in it.
pub fn column(app: &App, look: &Look, pane: f32, high: f32, layer: &mut Vec<El>) -> El {
    let t = &look.theme.t;
    let glass = look.theme.kit.metrics.popup_backdrop;
    let (blur, share) = glass.map_or((0.0, 1.0), |it| (it.sigma, it.fill_alpha));
    let content = col().key("scroll").w_full().min_h(0.0).shrink().scroll(ScrollSpec::default());
    let card = col()
        .key("info")
        .w(size::INFO)
        .min_h(0.0)
        .shrink()
        // The edge is drawn on it.
        .padding(1.0)
        .radius(size::BOX_RADIUS)
        .clip_rounded(size::BOX_RADIUS)
        .fill(t.popover.alpha(t.popover.a * share))
        .backdrop_blur(blur)
        .border(1.0, t.foreground.alpha(t.foreground.a * 0.1))
        .role("region")
        .label(look.texts.info)
        .child(content.child(sections(app, look, layer)));
    col()
        .key("info-side")
        .absolute(pane - size::INFO - size::INFO_GAP, size::INFO_GAP)
        .w(size::INFO)
        .h((high - 2.0 * size::INFO_GAP).max(0.0))
        .child(items::chosen_on(card.on_layout_tx(|app: &mut App, [_, _, _, high], tx| {
            if app.details.high.replace(high) == high {
                tx.live_only();
            }
        })))
}

/// The same as a menu at `button`, where there is no room beside the chat.
pub fn menu(app: &App, look: &Look, button: El, layer: &mut Vec<El>) -> El {
    // What it opens in turn lies above it.
    let mut above = Vec::new();
    let mut menu = Popover::new("info-menu")
        .label(look.texts.info)
        .trigger(button)
        .open(app.info)
        .on_close(|app: &mut App| app.info = false)
        .close_on_escape(true)
        .placement(Placement::BottomEnd)
        .padding(0.0)
        .width(size::INFO);
    if app.info {
        let content = col()
            .key("info")
            .w_full()
            .max_h(480.0)
            .min_h(0.0)
            .shrink()
            .scroll(ScrollSpec::default())
            .child(sections(app, look, &mut above));
        menu = menu.child(items::chosen_on(content));
    }
    let menu = menu.build(&look.theme.kit, layer);
    layer.extend(above);
    menu
}

fn sections(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let wants = |item| app.settings.details.has(item);
    let mut parts = vec![
        lines::section("place", place::lines(app, look, layer)),
        lines::section("git", git::lines(app, look, layer)),
    ];
    if app.open.is_some() {
        if wants(Item::Servers) {
            parts.extend(going::sections(app, look));
        }
        if wants(Item::Lineage) {
            parts.push(lineage::threads(app, look));
        }
        if wants(Item::Team) {
            parts.push(lineage::team(app, look, layer));
        }
        if wants(Item::Tasks) {
            parts.push(tasks::part(app, look));
        }
    }
    if wants(Item::Usage) {
        parts.push(meters::usage(app, look));
    }
    if wants(Item::Context) {
        parts.push(meters::context(app, look));
    }
    if wants(Item::MachineLoad) {
        parts.push(meters::load(app, look));
    }
    if parts.iter().all(Option::is_none) {
        parts.push(lines::section("nothing", vec![items::nothing(look)]));
    }
    place::path_menu(app, look, layer);
    items::menu(app, look, layer);
    let edge = look.theme.t.border;
    let edge = edge.alpha(edge.a * 0.65);
    let line = |at: usize| el().key(format!("line-{at}")).w_full().h(1.0).fill(edge);
    let parts = parts.into_iter().flatten().enumerate();
    let parts = parts.flat_map(|(at, part)| (at > 0).then(|| line(at)).into_iter().chain([part]));
    col().key("sections").w_full().children(parts)
}

/// As short as it can be said: `950`, `123k` or `1.2M`.
pub fn tokens(count: u64, texts: &Texts) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..9_950 => {
            let tenths = (count + 50) / 100;
            match tenths % 10 {
                0 => format!("{}k", tenths / 10),
                rest => format!("{}{}{rest}k", tenths / 10, texts.decimal_point),
            }
        }
        9_950..999_500 => format!("{}k", (count + 500) / 1_000),
        _ => {
            let tenths = (count + 50_000) / 100_000;
            match tenths % 10 {
                0 => format!("{}M", tenths / 10),
                rest => format!("{}{}{rest}M", tenths / 10, texts.decimal_point),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_said_in_short() {
        let german = Texts::of(Some("de"));
        let cases = [
            (950, "950"),
            (1_499, "1,5k"),
            (1_020, "1k"),
            (9_960, "10k"),
            (123_456, "123k"),
            (999_500, "1M"),
            (1_240_000, "1,2M"),
        ];
        for (count, said) in cases {
            assert_eq!(tokens(count, german), said);
        }
    }
}
