//! What there is to know about the open thread, or the one that is being written: where it works, its branch and what
//! else the user wants to see. A card beside the chat, or a menu where there is no room for one. It is that of
//! DevBench, see tools/licenses.toml.

mod blocks;
pub mod face;
mod fit;
mod git;
mod going;
pub mod items;
mod lineage;
pub mod lines;
mod links;
mod meters;
pub mod order;
pub mod place;
pub mod pull;
mod repositories;
mod tasks;

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;

use crucible_chat::GUTTER;
use crucible_kit::{Look, Texts};
use crucible_proto::Time;
use crucible_theme::size;
use rune::{El, PointerPress, ScrollSpec, col};
use rune_kit::{MenuState, Placement, Popover};

use crate::app::App;
use crate::header;
use fit::Density;
use items::Item;
use order::{Beside, Block};

/// What stays free between the lines of the chat and the card.
const CLEAR: f32 = 32.0;
/// The lines of the chat get no narrower beside it.
const LINES: f32 = 640.0;
const ROUND: f32 = size::CARD_RADIUS;
/// What a menu leaves free of the height of the chat.
const ABOVE_MENU: f32 = 52.0;

/// What is open in the card, and where.
#[derive(Default)]
pub struct Details {
    /// In which order it shows what it does.
    pub order: order::Order,
    /// What it opens the folder in.
    pub programs: face::Programs,
    moving: blocks::Moving,
    /// Where the menu was opened that says what the card shows.
    choosing: Option<PointerPress>,
    /// The same menu in the settings.
    pub chooser: MenuState,
    /// And the one with the path of the folder.
    path: Option<PointerPress>,
    /// Where the line stands that opens the first of them.
    at: Cell<[f32; 4]>,
    /// The menu with what Git can do.
    pub git: MenuState,
    /// Where a new thread works is being chosen here.
    pub folders: bool,
    /// The parts that are folded away or open, other than at first.
    pub turned: BTreeSet<lines::Part>,
    /// The whole list of what is to do is shown, and the agents that are done.
    all_tasks: bool,
    previous: bool,
    /// The pull request of the thread, with its checks.
    pub own: pull::Own,
    /// What fills the memory of the open thread.
    filled: RefCell<Option<meters::Filled>>,
    /// How much of it there is height for.
    fit: fit::Fit,
    /// How much height there is for the card.
    pub room: Cell<f32>,
    /// How high the card is.
    high: Cell<f32>,
    /// There is no card while a new thread is written.
    pub away: bool,
    /// When a computer was asked last how busy it is.
    pub load_at: Option<Time>,
}

/// Whether a card this wide fits beside the lines of a chat.
pub fn fits(pane: f32, card: f32) -> bool {
    lines_end(pane, card) - GUTTER >= LINES
}

/// Whether a chat this high has room for it.
pub fn has_height(high: f32) -> bool {
    high - 2.0 * size::INFO_GAP >= fit::LEAST
}

/// Whether there is a thread it can be about.
pub fn is_there(app: &App) -> bool {
    app.open.is_some() || header::starts(app)
}

/// Whether the user wants it beside the open thread.
pub fn shown(app: &App) -> bool {
    match &app.open {
        Some(thread) => app.settings.opens_details != app.bare.contains(thread),
        None => app.settings.opens_details != app.details.away,
    }
}

/// Whether it stands beside the messages now.
pub fn is_beside(app: &App) -> bool {
    app.roomy.get() && is_there(app) && shown(app)
}

/// What stays free on both sides of the field for messages. A page without a thread is wider, unless the card is
/// beside it.
pub fn side(app: &App) -> f32 {
    if app.open.is_some() || is_beside(app) { GUTTER } else { size::PAGE_SIDE }
}

fn lines_end(pane: f32, card: f32) -> f32 {
    pane - card - size::INFO_GAP - CLEAR
}

/// How much of the pane the chat is centred in, so that its lines, at most `most` wide, end before the card. That is
/// all of it as long as they do anyway.
pub fn lane(pane: f32, most: f32, card: f32) -> f32 {
    let end = lines_end(pane, card);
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
    let room = (high - 2.0 * size::INFO_GAP).max(0.0);
    let glass = look.theme.kit.metrics.popup_backdrop;
    let (blur, share) = glass.map_or((0.0, 1.0), |it| (it.sigma, it.fill_alpha));
    let content = col().key("scroll").w_full().min_h(0.0).shrink().scroll(ScrollSpec::default());
    let card = col()
        .key("info")
        .w(look.info)
        .min_h(0.0)
        .shrink()
        // The edge is drawn on it.
        .padding(1.0)
        .role("region")
        .label(look.texts.info)
        .child(content.child(sections(app, look, room - 2.0, layer)));
    let card = if app.settings.face.bare {
        card
    } else {
        card.radius(ROUND)
            .clip_rounded(ROUND)
            .fill(t.popover.alpha(t.popover.a * share))
            .backdrop_blur(blur)
            .border(1.0, t.foreground.alpha(t.foreground.a * 0.07))
    };
    col()
        .key("info-side")
        .absolute(pane - look.info - size::INFO_GAP, size::INFO_GAP)
        .w(look.info)
        .h(room)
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
        .width(look.info);
    if app.info {
        let room = (app.details.room.get() - ABOVE_MENU).max(0.0);
        let content = col()
            .key("info")
            .w_full()
            .max_h(room)
            .min_h(0.0)
            .shrink()
            .scroll(ScrollSpec::default())
            .child(sections(app, look, room, &mut above));
        menu = menu.child(items::chosen_on(content));
    }
    let menu = menu.build(&look.theme.kit, layer);
    layer.extend(above);
    menu
}

/// What is only signs at the end of the line of another block, as it follows that one.
fn beside(app: &App) -> Vec<Beside> {
    let (order, wants) = (&app.details.order, |item| app.settings.details.has(item));
    let place = app.details.fit.density() != Density::Essential;
    let opens = place && !app.settings.face.signs && wants(Item::Environment) && wants(Item::OpenIn);
    let opens = opens && app.own_folder().is_some();
    let steps = wants(Item::GitActions) || wants(Item::Changes);
    let steps = steps && wants(Item::Branch) && git::has_branch(app);
    [(opens, (Block::Environment, Block::OpenIn)), (steps, (Block::Branch, Block::Git))]
        .into_iter()
        .filter(|(shown, (block, next))| *shown && order.follows(*block, *next))
        .map(|it| it.1)
        .collect()
}

fn sections(app: &App, look: &Look, high: f32, layer: &mut Vec<El>) -> El {
    let details = &app.details;
    let face = app.settings.face;
    details.fit.choose(high, face.extent, (app.open, details.order.clone(), app.settings.details, face));
    let beside = beside(app);
    let blocks = details.order.all().into_iter().filter(|it| !beside.iter().any(|(_, next)| next == it));
    let blocks: Vec<_> = blocks
        .map(|it| (it, content(app, it, beside.iter().any(|(block, _)| *block == it), look, layer)))
        .filter(|it| !it.1.is_empty())
        .collect();
    items::menu(app, look, layer);
    if blocks.is_empty() {
        let nothing = lines::section("nothing", vec![items::nothing(look)]);
        return col().key("sections").w_full().children(nothing);
    }
    place::path_menu(app, look, layer);
    fit::whole(app, blocks::sections(app, blocks, look))
}

/// What a block shows, if there is anything. `both` is for one that has the next one at the end of its line.
fn content(app: &App, block: Block, both: bool, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let density = app.details.fit.density();
    let (full, essential) = (density == Density::Full, density == Density::Essential);
    let wants = |item| app.settings.details.has(item);
    let open = app.open.is_some();
    let part = match block {
        // The line of the programs is no lower than the one that has both.
        Block::Environment if (full || both) && wants(Item::Environment) => {
            return place::whereabouts(app, both, look, layer);
        }
        Block::Branch if both => return git::whole(app, look, layer),
        Block::Branch if wants(Item::Branch) => return git::about_branch(app, look, layer),
        Block::Git => return git::steps(app, !full, look, layer),
        Block::Repositories if !essential && wants(Item::GitActions) => {
            return repositories::part(app, look, layer);
        }
        Block::OpenIn if !essential && wants(Item::OpenIn) && app.own_folder().is_some() => {
            Some(place::open_in(app, look, layer))
        }
        Block::Scripts if wants(Item::Scripts) && app.acts_in().is_some() => {
            Some(place::scripts(app, look, layer))
        }
        Block::Servers if full && open && wants(Item::Servers) => going::part(app, look),
        Block::Lineage if full && open && wants(Item::Lineage) => {
            lineage::threads(app, look).map(|it| fit::list(app, "lineage", it))
        }
        Block::Team if full && open && wants(Item::Team) => lineage::team(app, look, layer),
        Block::Tasks if open && wants(Item::Tasks) => tasks::part(app, !full, look),
        Block::Usage if wants(Item::Usage) => return meters::usage(app, look),
        Block::Course if full && wants(Item::Course) => crate::usage::glance::in_details(app, look),
        Block::Context if wants(Item::Context) => meters::context(app, look),
        Block::MachineLoad if wants(Item::MachineLoad) => return meters::load(app, look),
        _ => None,
    };
    part.into_iter().collect()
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
