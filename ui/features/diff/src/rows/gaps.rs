//! What stands for the unchanged lines between two changes, and opens them.

use crucible_kit::Look;
use crucible_theme::{font, icons};
use rune::{Cursor, El, Icon, Tx, col, icon, row, text};
use rune_kit::diff::{DiffState, Expand, FileStatus};

use super::{EDGE, Paper};
use crate::Review;
use crate::view::Access;
use crate::whole::ends;

pub(crate) const HIGH: f32 = 24.0;
/// Between it and the edges of the list.
const INSET: f32 = 8.0;
/// Of more lines than these a press shows some at one end.
const FEW: u32 = 20;

/// Which lines a press on one of its buttons shows, and what that button is called.
type Way = (Expand, &'static Icon, String);

/// Whether there may be lines after the last change that nobody asked for yet.
pub(crate) fn may_go_on<S>(review: &Review, file: usize, access: Access<S>) -> bool {
    let Some(it) = review.diff.files().get(file).filter(|_| access.fetch.is_some()) else { return false };
    let both = matches!(it.status, FileStatus::Modified | FileStatus::Renamed);
    both && !it.hunks.is_empty() && !ends(it) && review.diff.hidden(file, it.hunks.len()).is_none()
}

/// What stands below the last line then.
pub(crate) fn end<S: 'static>(
    review: &Review,
    file: usize,
    look: &Look,
    paper: &Paper,
    access: Access<S>,
) -> El {
    let hunks = review.diff.files().get(file).map_or(0, |it| it.hunks.len());
    gap(review, file, hunks, look, paper, access)
}

/// Asks for the whole file, whose lines show once they are there.
fn fetch<S>(state: &mut S, file: usize, access: Access<S>) {
    let path = access.shown(state).diff.files().get(file).map(|it| it.path().to_owned());
    if let (Some(ask), Some(path)) = (access.fetch, path) {
        ask(state, &path);
    }
}

pub(crate) fn gap<S: 'static>(
    review: &Review,
    file: usize,
    gap: usize,
    look: &Look,
    paper: &Paper,
    access: Access<S>,
) -> El {
    let (shades, texts, diff) = (&paper.shades, look.texts, &review.diff);
    let known = diff.hidden(file, gap);
    let hidden = known.unwrap_or(FEW);
    let hunks = diff.files().get(file).map_or(0, |it| it.hunks.len());
    // Above it is nothing, or an empty hunk that only counts lines.
    let first = move |diff: &DiffState| {
        gap == 0 || diff.files().get(file).is_some_and(|it| it.hunks[gap - 1].lines.is_empty())
    };
    let words = known.map_or(texts.more_context.to_owned(), |it| (texts.unchanged_lines)(it as usize));
    let some = hidden.min(FEW) as usize;
    let above = || (Expand::Up, &icons::LINES_ABOVE, (texts.lines_above)(some));
    let below = || (Expand::Down, &icons::LINES_BELOW, (texts.lines_below)(some));
    let ways: Vec<Way> = match gap {
        _ if !diff.can_expand(file) && access.fetch.is_none() => Vec::new(),
        _ if first(diff) => vec![above()],
        _ if gap == hunks => vec![below()],
        _ if hidden <= FEW => vec![(Expand::All, &icons::LINES_ALL, texts.lines_all.to_owned())],
        _ => vec![below(), above()],
    };
    let opens = !ways.is_empty();
    let wide = paper.side(review.digits(file)) - INSET - EDGE;
    let high = if ways.len() > 1 { (HIGH - 1.0) / 2.0 } else { HIGH };
    let ways = ways.into_iter().enumerate().map(|(at, (how, glyph, said))| {
        row()
            .key(format!("way-{at}"))
            .size(wide, high)
            .center()
            .fill(shades.gap)
            .hover_fill(shades.gap_on)
            .hover_group()
            .cursor(Cursor::Pointer)
            .role("button")
            .label(said.clone())
            .help(said)
            .child(icon(glyph, 16.0).key("sign").color(shades.gap_text).group_color(shades.gap_text_on))
            .on_press(move |state: &mut S, tx: &mut Tx| {
                let how = if tx.mods().shift { Expand::All } else { how };
                if access.shown_mut(state).diff.request_expand(file, gap, how) {
                    fetch(state, file, access);
                }
            })
    });
    let ways = opens.then(|| col().key("ways").w(wide).h_full().gap(1.0).children(ways.collect::<Vec<_>>()));
    let said = text(words.clone()).key("said").font(font::TINY).color(shades.gap_text);
    let said = row().key("words").h_full().grow(1.0).px(paper.ch).center_y().fill(shades.gap).child(said);
    let said = if opens {
        said.cursor(Cursor::Pointer).role("button").label(words).on_press(
            move |state: &mut S, tx: &mut Tx| {
                let diff = &mut access.shown_mut(state).diff;
                let lacks = if tx.mods().shift {
                    diff.request_expand(file, gap, Expand::All)
                } else if first(diff) {
                    diff.request_expand(file, gap, Expand::Up)
                } else {
                    diff.request_expand_around(file, gap)
                };
                if lacks {
                    fetch(state, file, access);
                }
            },
        )
    } else {
        said
    };
    let body = row()
        .key("body")
        .h_full()
        .grow(1.0)
        .gap(EDGE)
        .radius(6.0)
        .clip_rounded(6.0)
        .children(ways)
        .child(said);
    let gap = row().key("gap").h(HIGH).px(INSET).child(body);
    if paper.wide > 0.0 { gap.w(paper.wide).sticky_left(0.0) } else { gap.w_full() }
}
