//! The look of every tree of files, and the pane at the right that one stands in.

use crucible_theme::{Theme, file_icon, font, icons};
use rune::El;
use rune_kit::{FileNode, SplitPane, TreeItem, TreeStyle};

use crate::{Look, split_path};

/// How wide the pane may get, and how wide it is at first where there is room.
const NARROWEST: f32 = 160.0;
const WIDEST: f32 = 560.0;
const USUAL: f32 = 256.0;
/// What stays for the files.
const REST: f32 = 256.0;

pub fn tree_style(theme: &Theme) -> TreeStyle {
    let mut style = TreeStyle::from_kit(&theme.kit)
        .label(font::SMALL, theme.text, theme.text)
        .chevron_colors(theme.muted, theme.muted)
        .radius(6.0)
        .gap(4.8)
        .hover(theme.text.alpha(0.07))
        .chevron(&icons::LINES_BELOW)
        .chevron_only_folders(true)
        .guides_on_hover(0.75);
    (style.row_height, style.indent, style.padding) = (24.0, 18.7, 6.4);
    style.guide = theme.muted.alpha(0.25);
    style.selected = theme.text.alpha(0.12);
    style
}

/// A file or folder of a tree, with the sign of its kind.
pub fn tree_item<D>(theme: &Theme, node: &FileNode<D>) -> TreeItem {
    let item = TreeItem::new(node.name.clone());
    if node.dir {
        return item;
    }
    let sign = file_icon(split_path(&node.path).1);
    item.icon(&sign.icon).icon_color(sign.color(theme.dark))
}

/// How wide the tree is.
fn beside(room: f32, wide: Option<f32>, share: f32) -> (f32, f32) {
    let usual = (room * share).clamp(NARROWEST, USUAL);
    let most = (room - REST).max(usual).min(WIDEST);
    (wide.unwrap_or(usual).clamp(NARROWEST, most), most)
}

/// What [`explorer`] leaves for the files.
pub fn left_for_files(room: f32, wide: Option<f32>, share: f32) -> f32 {
    room - beside(room, wide, share).0
}

/// The files at the left and the tree at the right, `wide` if the user made it so. `share` is how much of the room
/// it takes at most until then.
pub fn explorer<S: 'static>(
    look: &Look,
    room: f32,
    (wide, share): (Option<f32>, f32),
    files: El,
    tree: El,
    resize: impl Fn(&mut S, Option<f32>) + Clone + 'static,
) -> El {
    let (wide, most) = beside(room, wide, share);
    let again = resize.clone();
    SplitPane::horizontal(1.0 - wide / room.max(1.0), files, tree)
        .key("beside")
        .min_sizes(room - most, NARROWEST)
        .divider_color(look.theme.line.alpha(look.theme.line.a * 0.6))
        .label(look.texts.resize_files)
        .on_change(move |state: &mut S, ratio| resize(state, Some((1.0 - ratio) * room)))
        .on_double_press(move |state: &mut S| again(state, None))
        .build(&look.theme.kit)
}
