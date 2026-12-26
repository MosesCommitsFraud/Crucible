//! The blocks of the card, each with a grip to move it by.

use std::collections::HashMap;

use crucible_kit::Look;
use crucible_theme::{icons, size};
use rune::{
    Color, Cursor, DragPayload, El, Key, KeyEvent, LiveRegion, PayloadHover, PointerEvent, Shadow, Tx,
};
use rune::{col, el, icon, row, text};

use super::lines::{ENDS, LABEL, SIDE, divider, ink, section};
use super::order::{Block, Group};
use crate::app::App;

const GRIP: f32 = 8.0;
/// Between two lines that say how much is left.
const APART: f32 = 2.0;

/// A block that is being moved, and the one whose place it would take.
#[derive(Default)]
pub struct Moving {
    block: Option<Block>,
    over: Option<Block>,
    /// Where the blocks are in the window, and where what holds them is.
    places: HashMap<Block, [f32; 4]>,
    around: [f32; 4],
}

/// Those that show something, in the order the user chose.
pub fn sections(app: &App, blocks: Vec<(Block, Vec<El>)>, look: &Look) -> El {
    let shown: Vec<Block> = blocks.iter().map(|it| it.0).collect();
    let mut runs: Vec<(Option<Group>, Block, Vec<El>)> = Vec::new();
    for (block, content) in blocks {
        let held = held(app, block, content, &shown, look);
        match runs.last_mut() {
            Some((group, _, run)) if group.is_some() && *group == block.group() => run.push(held),
            _ => runs.push((block.group(), block, vec![held])),
        }
    }
    let line = |at: usize| divider(look).key(format!("line-{at}"));
    let mut met = Vec::new();
    let mut parts = Vec::new();
    for (at, (group, first, mut run)) in runs.into_iter().enumerate() {
        parts.extend((at > 0 && !app.settings.face.unruled).then(|| line(at)));
        let Some(group) = group else {
            parts.append(&mut run);
            continue;
        };
        // The same name while blocks move within it.
        let again = met.iter().filter(|it| **it == group).count();
        met.push(group);
        let name = format!("{group:?}").to_lowercase();
        let name = if again == 0 { name } else { format!("{name}-{first:?}").to_lowercase() };
        // The blocks are as wide as the card, as their grips stand at its edge.
        let apart = if group == Group::Meters { APART } else { 0.0 };
        parts.extend(section(&name, run).map(|it| it.px(0.0).gap(apart)));
    }
    let (hovered, dropped) = (shown.clone(), shown);
    col()
        .key("sections")
        .w_full()
        .children(parts)
        .on_layout_tx(|app: &mut App, at, tx| {
            app.details.moving.around = at;
            tx.live_only();
        })
        .accepts_payload(|_: &App, it: &DragPayload| it.downcast_ref::<Block>().is_some())
        .on_payload_hover(move |app: &mut App, hover: &PayloadHover, _| match hover.point() {
            Some(point) if hover.over() => app.details.moving.drag(point, &hovered),
            _ => app.details.moving.over = None,
        })
        .on_payload_drop(move |app: &mut App, _: &DragPayload, point: PointerEvent, _: &mut Tx| {
            app.details.moving.drag(point, &dropped);
            app.drop_block();
        })
}

/// A block with its grip, and with the line that shows where another one would go.
fn held(app: &App, block: Block, content: Vec<El>, shown: &[Block], look: &Look) -> El {
    let moving = &app.details.moving;
    let (t, top) = (&look.theme.t, if block.group().is_some() { 0.0 } else { ENDS });
    let name = format!("{block:?}").to_lowercase();
    let place = |it: Block| shown.iter().position(|other| *other == it);
    // One that moves down lands after its target, and one that moves up before it.
    let mark = moving.block.filter(|it| moving.over == Some(block) && *it != block).map(|it| {
        let line = el().key("goes-here").w(look.info - 18.0).h(2.0).radius(1.0).fill(t.primary);
        let high = moving.places.get(&block).map_or(0.0, |it| it[3]);
        line.absolute(8.0, if place(it) < place(block) { high - 1.0 } else { -1.0 }).a11y_hidden()
    });
    // A section brings its own room at the sides.
    let content = col().key("shown").w_full().children(content);
    let content = match block.group() {
        Some(Group::Meters) => content.px(SIDE).gap(APART),
        Some(_) => content.px(SIDE),
        None => content,
    };
    let moved = moving.block == Some(block);
    let content = if moved { content.opacity(0.4) } else { content };
    col()
        .key(format!("block-{name}"))
        .w_full()
        .hover_group()
        .on_layout_tx(move |app: &mut App, at, tx| {
            app.details.moving.places.insert(block, at);
            tx.live_only();
        })
        .child(content)
        .child(grip(block, moved, shown, look).key(format!("move-{name}")).absolute(0.0, top))
        .children(mark)
}

fn grip(block: Block, moved: bool, shown: &[Block], look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let lifted = {
        let look = look.clone();
        move |_: &App| lifted(block, &look)
    };
    let shown = shown.to_vec();
    let grip = row()
        .size(GRIP, size::DETAIL)
        .center()
        .radius(size::SMALL_ROW_RADIUS)
        .cursor(Cursor::Grab)
        .role("button")
        .label(texts.row_move.replacen("{}", block.name(texts), 1))
        .description(texts.block_help)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(icon(&icons::GRIP_VERTICAL, 12.0).color(t.muted_foreground).a11y_hidden())
        .on_key(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| app.move_block(block, &shown, key, tx))
        .drag_payload(block)
        .drag_threshold(4.0)
        .drag_preview(lifted)
        .drag_preview_opacity(1.0)
        .on_payload_drag_start(move |app: &mut App, _, _| {
            (app.details.moving.block, app.details.moving.over) = (Some(block), None);
        })
        .on_payload_drag_end(|app: &mut App, _, _| app.details.moving.stop());
    if moved { grip } else { grip.group_opacity(0.0, 1.0) }
}

/// How a block looks at the pointer.
fn lifted(block: Block, look: &Look) -> El {
    let t = &look.theme.t;
    let shadow =
        |y, blur, spread| Shadow { y, blur, spread, color: Color::BLACK.alpha(0.1), ..Shadow::default() };
    row()
        .h(size::DETAIL)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(t.popover)
        .border(1.0, t.border.alpha(t.border.a * 0.65))
        .box_shadow(shadow(4.0, 6.0, -1.0))
        .child(icon(&icons::GRIP_VERTICAL, 12.0).color(t.muted_foreground))
        .child(text(block.name(look.texts)).font(LABEL).color(ink(look)))
}

impl Moving {
    fn stop(&mut self) {
        (self.block, self.over) = (None, None);
    }

    /// The block of those `shown` whose middle is closest to that of the one at the pointer, which holds it by its
    /// grip.
    fn drag(&mut self, point: PointerEvent, shown: &[Block]) {
        let Some(block) = self.block else { return };
        let middle = |it: &[f32; 4]| it[1] + it[3] / 2.0;
        let inset = if block.group().is_some() { 0.0 } else { ENDS };
        let below = self.places.get(&block).map_or(0.0, |it| it[3] / 2.0 - inset - size::DETAIL / 2.0);
        let at = self.around[1] + point.y + below;
        let near = self
            .places
            .iter()
            .filter(|it| shown.contains(it.0))
            .min_by(|one, two| (middle(one.1) - at).abs().total_cmp(&(middle(two.1) - at).abs()));
        self.over = near.map(|it| *it.0).filter(|it| *it != block);
    }
}

impl App {
    fn drop_block(&mut self) {
        if let (Some(block), Some(over)) = (self.details.moving.block, self.details.moving.over) {
            let beside = super::beside(self);
            self.details.order.put(block, over, &beside);
        }
        self.details.moving.stop();
    }

    /// The keys on a grip: one takes the block, the arrows look for its place, and one lets it go there.
    fn move_block(&mut self, block: Block, shown: &[Block], pressed: &KeyEvent, tx: &mut Tx) -> bool {
        let texts = self.spoken();
        let moving = &mut self.details.moving;
        let taken = moving.block == Some(block);
        let name = |line: &str, it: Block| line.replacen("{}", it.name(texts), 1);
        let press = match &pressed.key {
            Key::Text(it) => it == " ",
            it => *it == Key::Enter,
        };
        let said = match pressed.key {
            _ if press && !taken => {
                (moving.block, moving.over) = (Some(block), None);
                name(texts.block_taken, block)
            }
            _ if press => {
                let over = moving.over;
                self.drop_block();
                tx.focus_when_shown(format!("move-{block:?}").to_lowercase(), true);
                match over {
                    Some(over) => name(&name(texts.block_dropped, block), over),
                    None => name(texts.block_back, block),
                }
            }
            Key::Up | Key::Down if taken => {
                let now = shown.iter().position(|it| *it == moving.over.unwrap_or(block)).unwrap_or(0);
                let next = if pressed.key == Key::Up { now.checked_sub(1) } else { Some(now + 1) };
                let Some(next) = next.and_then(|it| shown.get(it)).copied() else { return true };
                moving.over = Some(next).filter(|it| *it != block);
                match moving.over {
                    Some(over) => name(&name(texts.block_over, block), over),
                    None => name(texts.block_in_place, block),
                }
            }
            Key::Escape if taken => {
                moving.stop();
                name(texts.block_back, block)
            }
            _ => return false,
        };
        tx.announce(said, LiveRegion::Polite);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_that_is_no_longer_shown_takes_none() {
        let mut moving = Moving { block: Some(Block::Branch), ..Moving::default() };
        for (block, y) in [(Block::Environment, 0.0), (Block::Branch, 40.0), (Block::Scripts, 80.0)] {
            moving.places.insert(block, [0.0, y, 100.0, 40.0]);
        }
        moving.places.insert(Block::Context, [0.0, 0.0, 100.0, 40.0]);
        moving.places.remove(&Block::Environment);
        moving.drag(PointerEvent::default(), &[Block::Branch, Block::Scripts]);
        assert_ne!(moving.over, Some(Block::Context));
    }
}
