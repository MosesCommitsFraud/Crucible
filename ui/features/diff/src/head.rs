//! What stands above the lines of a file: what happened to it, its path, and what can be done about it.

use std::collections::BTreeSet;

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size};
use crucible_theme::{font, icons};
use rune::{Color, Cursor, El, Icon, PointerPress, Tx, el, icon, row, spacer, text};
use rune_kit::diff::{FileDiff, FileStatus, LineKind};
use rune_kit::{MenuItem, context_menu};

use crate::Review;
use crate::pick::Offered;
use crate::view::Access;

pub(crate) const HIGH: f32 = 32.0;

/// The path of a file; of one that was moved, also where it was.
fn paths(file: &FileDiff) -> (String, Option<String>) {
    let old = file.old_path.clone().filter(|_| file.status == FileStatus::Renamed);
    (file.path().to_owned(), old)
}

/// Every path that has to go back for the file to be as it was. One that was moved has two.
fn touched(file: &FileDiff) -> Vec<String> {
    let paths: BTreeSet<String> = file.old_path.iter().chain(&file.new_path).cloned().collect();
    paths.into_iter().collect()
}

/// The first line that is new, to open the file there.
fn first_change(file: &FileDiff) -> Option<usize> {
    let mut changed = file.hunks.iter().flat_map(|it| &it.lines).filter(|it| it.kind != LineKind::Context);
    changed.find_map(|it| it.new).map(|it| it as usize)
}

/// The sign of what happened to a file and what it says.
pub(crate) fn status(status: FileStatus, look: &Look) -> (&'static Icon, Color, &'static str) {
    let (theme, texts) = (&look.theme, look.texts);
    let t = &theme.t;
    let changed = if theme.dark {
        t.info_foreground.alpha(t.info_foreground.a * 0.65)
    } else {
        t.info_foreground.mix(t.muted_foreground, 0.5)
    };
    match status {
        FileStatus::Added => (&icons::FILE_ADDED, theme.added, texts.file_added),
        FileStatus::Deleted => (&icons::FILE_DELETED, theme.shades.removed.bar, texts.file_deleted),
        FileStatus::Renamed => (&icons::FILE_MOVED, changed, texts.file_renamed),
        _ => (&icons::FILE_MODIFIED, changed, texts.file_modified),
    }
}

pub(crate) fn said_sums(look: &Look, added: usize, removed: usize) -> String {
    let texts = look.texts;
    format!("{}, {}", (texts.additions)(added), (texts.deletions)(removed))
}

/// The lines added and removed, each in a column of its own so that they stand below one another.
pub(crate) fn sums(look: &Look, added: usize, removed: usize) -> El {
    let theme = &look.theme;
    let mono = rune::TextStyle { size: 12.0, line_height: 12.0, ..theme.fonts.code };
    // Room for a sign and three digits.
    let wide = rune::text::measure("0000", &[], mono, None).0.max(30.3);
    let sum = |key: &'static str, words: String, ink: Color| {
        row()
            .key(key)
            .min_w(wide)
            .justify_end()
            .child(text(words).key("sum").font(mono).color(ink).a11y_hidden())
    };
    row()
        .key("sums")
        .gap(8.0)
        .center_y()
        .role("group")
        .label(said_sums(look, added, removed))
        .child(sum("added", format!("+{added}"), theme.added))
        .child(sum("removed", format!("-{removed}"), theme.removed))
}

/// The same, as they stand in front of a [`check`].
pub(crate) fn small_sums(look: &Look, added: usize, removed: usize) -> El {
    let mono = rune::TextStyle { size: 11.0, line_height: 16.0, ..look.theme.fonts.code };
    let sum =
        |key: &'static str, words: String, ink| text(words).key(key).font(mono).color(ink).a11y_hidden();
    row()
        .key("sums")
        .gap(4.0)
        .center_y()
        .role("group")
        .label(said_sums(look, added, removed))
        .child(sum("added", format!("+{added}"), look.theme.added))
        .child(sum("removed", format!("−{removed}"), look.theme.diff_dots.1))
}

/// Says that the user has seen the file.
fn check(on: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let (edge, ground) = match (on, look.theme.dark) {
        (true, _) => (t.primary, t.primary),
        (false, true) => (t.input, t.input.alpha(t.input.a * 0.32)),
        (false, false) => (t.input, t.background),
    };
    let tick = on.then(|| icon(&icons::CHECK, 12.0).color(t.primary_foreground).a11y_hidden());
    let square = row().size(16.0, 16.0).center().radius(4.0).border(1.0, edge).fill(ground).children(tick);
    row()
        .key("viewed")
        .h(24.0)
        .pl(4.0)
        .mr(18.0)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("checkbox")
        .label(look.texts.viewed)
        .checked(on)
        .keeps_focus()
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(square)
        .child(text(look.texts.viewed).font(font::TINY).color(t.muted_foreground).a11y_hidden())
}

/// A picture on a ground of 20 that only shows under the pointer. It is hit in a larger one.
fn sign_button(look: &Look, sign: El, said: &str) -> El {
    let ground =
        row().size(20.0, 20.0).center().radius(4.0).group_fill(look.theme.t.accent).child(sign.a11y_hidden());
    row()
        .size(24.0, 24.0)
        .mx(-2.0)
        .center()
        .hover_group()
        .role("button")
        .label(said.to_owned())
        .help(said.to_owned())
        .cursor(Cursor::Pointer)
        .keeps_focus()
        .child(ground)
}

/// The row itself. It opens and closes the file, wherever it is pressed.
pub(crate) fn head<S: 'static>(
    review: &Review,
    file: usize,
    closed: bool,
    look: &Look,
    access: Access<S>,
    can_discard: bool,
) -> El {
    let (theme, texts, write) = (&look.theme, look.texts, access.write);
    let Some(it) = review.diff.files().get(file) else { return row() };
    let t = &theme.t;
    let (path, before) = paths(it);
    let (glyph, said) = if closed {
        (&icons::CHEVRON_RIGHT, texts.expand_file)
    } else {
        (&icons::CHEVRON_DOWN, texts.collapse_file)
    };
    let fold = sign_button(
        look,
        icon(glyph, 16.0).color(t.muted_foreground.alpha(t.muted_foreground.a * 0.8)),
        said,
    )
    .key("fold")
    .on_press(move |state: &mut S| write(state).fold(file));
    let (sign, ink, said) = status(it.status, look);
    let sign = icon(sign, 16.0).key("status").color(ink).label(said).help(said);
    let line = first_change(it);
    let opens = it.new_path.clone().filter(|_| access.thread);
    let title = text(path.clone()).font(font::SMALL).color(theme.text).truncate().shrink();
    let title = match opens {
        Some(path) => row()
            .key("file-title")
            .h(24.0)
            .min_w(24.0)
            .shrink()
            .center_y()
            .hover_group()
            .cursor(Cursor::Pointer)
            .role("button")
            .label(path.clone())
            .child(title.group_color(theme.text.mix(t.primary, 0.16)))
            .on_press(move |state: &mut S, tx: &mut Tx| (access.open_file)(state, &path, line, tx)),
        None => title.key("file-title"),
    };
    let copied = review.has_copied(file);
    let copy = if copied {
        sign_button(look, icon(&icons::CHECK, 12.0).color(t.success), texts.path_copied)
    } else {
        let sign = icon(&icons::COPY, 12.0).color(t.muted_foreground).group_color(t.foreground);
        sign_button(look, sign, texts.copy_path)
    };
    let copy = copy
        .key("copy")
        .group_opacity(if copied { 1.0 } else { 0.0 }, 1.0)
        .on_press(move |state: &mut S, tx: &mut Tx| write(state).copy_path(file, tx));
    let armed = review.is_armed(file);
    let discard = can_discard.then(|| {
        let paths = touched(it);
        let press = move |state: &mut S, tx: &mut Tx| {
            if write(state).arm(file, tx) {
                (access.discard)(state, paths.clone(), None);
            }
        };
        if armed {
            return Button::new(texts.discard_sure)
                .kind(Kind::DestructiveOutline)
                .size(Size::Xs)
                .said(texts.discard_confirm)
                .build(look, press)
                .key("discard");
        }
        let sign = icon(&icons::UNDO_2, 12.0).color(t.muted_foreground).group_color(t.foreground);
        sign_button(look, sign, texts.discard_changes).key("discard").group_opacity(0.0, 1.0).on_press(press)
    });
    let viewed = review.is_viewed(file);
    let view = move |state: &mut S| mark(state, access, file, !viewed);
    row()
        .w_full()
        .h_full()
        .pl(6.0)
        .pr(12.0)
        .gap(8.0)
        .center_y()
        .fill(theme.shades.ground)
        .hover_group()
        .child(el().key("edge").absolute(0.0, 0.0).w(3.0).h_full().group_fill(theme.text.alpha(0.24)))
        .child(fold)
        .child(sign)
        .children(before.map(|it| {
            text(it).key("before").font(font::SMALL).color(theme.text).opacity(0.7).truncate().shrink()
        }))
        .children(
            (it.status == FileStatus::Renamed).then(|| {
                icon(&icons::ARROW_RIGHT, 12.0).key("to").color(theme.text).opacity(0.7).a11y_hidden()
            }),
        )
        .child(title)
        .child(copy)
        .children(discard)
        .child(spacer())
        .children(access.thread.then(|| sums(look, it.additions(), it.deletions())))
        .children((!access.thread).then(|| small_sums(look, it.additions(), it.deletions())))
        .children((!access.thread).then(|| check(viewed, look).on_press(view)))
        .on_press(move |state: &mut S| write(state).fold(file))
        .on_secondary_press(move |state: &mut S, press: PointerPress, _: &mut Tx| {
            write(state).offer_file(file, press);
        })
}

/// What can be done about the file or the line under the pointer.
pub(crate) fn menu<S: 'static>(
    review: &Review,
    look: &Look,
    access: Access<S>,
    can_discard: bool,
    layer: &mut Vec<El>,
) {
    let (texts, write) = (look.texts, access.write);
    let Some((offered, press)) = &review.offered else { return };
    let file = offered.file();
    let Some(it) = review.diff.files().get(file) else { return };
    let close = move |state: &mut S| write(state).offered = None;
    let mut menu = context_menu("diff-menu", el(), Some(*press)).label(texts.more).on_close(close);
    let mut line = first_change(it);
    if let Offered::Line { row, at } = offered {
        let at = *at;
        line = row.new_line.map(|it| it as usize).or(line);
        if access.can_comment {
            menu = menu.item(
                MenuItem::new(texts.comment).key("comment").icon(&icons::MESSAGE_CIRCLE).on_select_tx(
                    move |state: &mut S, tx: &mut Tx| {
                        close(state);
                        write(state).comment_at(None, file, at, tx);
                    },
                ),
            );
        }
    }
    if let Some(path) = it.new_path.clone().filter(|_| access.thread) {
        menu = menu.item(
            MenuItem::new(texts.open_file).key("open-file").icon(&icons::EXTERNAL_LINK).on_select_tx(
                move |state: &mut S, tx: &mut Tx| {
                    close(state);
                    (access.open_file)(state, &path, line, tx);
                },
            ),
        );
    }
    menu = menu.item(MenuItem::new(texts.copy_path).key("copy-path").icon(&icons::COPY).on_select_tx(
        move |state: &mut S, tx: &mut Tx| {
            close(state);
            write(state).copy_path(file, tx);
        },
    ));
    if let Some((history, path)) = access.file_history.zip(it.new_path.clone()) {
        menu =
            menu.item(MenuItem::new(texts.file_history).key("file-history").icon(&icons::HISTORY).on_select(
                move |state: &mut S| {
                    close(state);
                    history(state, &path);
                },
            ));
    }
    let viewed = review.is_viewed(file);
    let (glyph, said) = if viewed {
        (&icons::CIRCLE, texts.mark_unviewed)
    } else {
        (&icons::CIRCLE_CHECK, texts.mark_viewed)
    };
    menu = menu.item(MenuItem::new(said).key("viewed").icon(glyph).on_select(move |state: &mut S| {
        close(state);
        mark(state, access, file, !viewed);
    }));
    let section = match offered {
        Offered::Line { row, .. } if can_discard => review.section_of(*row),
        _ => None,
    };
    if can_discard {
        menu = menu.separator();
    }
    if let Some((path, section)) = section {
        menu = menu.item(
            MenuItem::new(texts.discard_section)
                .key("discard-section")
                .icon(&icons::UNDO_2)
                .danger(true)
                .on_select(move |state: &mut S| {
                    close(state);
                    (access.discard)(state, vec![path.clone()], Some(section.clone()));
                }),
        );
    }
    if can_discard {
        let paths = touched(it);
        menu = menu.item(
            MenuItem::new(texts.discard_file)
                .key("discard-file")
                .icon(&icons::UNDO_2)
                .danger(true)
                .on_select(move |state: &mut S| {
                    close(state);
                    (access.discard)(state, paths.clone(), None);
                }),
        );
    }
    menu.build_overlay(&look.theme.kit, layer);
}

fn mark<S>(state: &mut S, access: Access<S>, file: usize, viewed: bool) {
    let path = (access.write)(state).view(file, viewed);
    if let Some(ticked) = access.ticked {
        ticked(state, &path, viewed);
    }
}

#[cfg(test)]
mod tests {
    use rune_kit::diff::parse_folded;

    use super::first_change;

    #[test]
    fn a_file_opens_at_its_first_new_line() {
        let first = |lines: &str| {
            let patch = format!("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1,3 +1,3 @@\n{lines}");
            first_change(&parse_folded(&patch, 3)[0])
        };
        assert_eq!(first(" a\n+b\n c\n"), Some(2));
        assert_eq!(first(" a\n-b\n+B\n c\n"), Some(2));
        assert_eq!(first(" a\n-b\n c\n"), None);
    }
}
