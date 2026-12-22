//! The row above the changes: which ones they are, how many lines, and how they are shown.

use crucible_kit::{Button, Kind, Look, Segments, Size, sign_toggle, split_path};
use crucible_theme::{font, icons};
use rune::{El, TextStyle, Tx, row, spacer, text};
use rune_kit::{Menu, MenuItem};

use crate::view::Access;
use crate::{Review, Source, head};

/// Nobody looks for an old commit in a menu.
const MOST_COMMITS: usize = 20;
const WIDEST_MENU: f32 = 420.0;
const HIGH: f32 = 28.0;

pub(crate) fn bar<S: 'static>(review: &Review, look: &Look, access: Access<S>, layer: &mut Vec<El>) -> El {
    let (texts, write) = (look.texts, access.write);
    let some = !review.diff.files().is_empty();
    let sign = |glyph, said, press: fn(&mut Review)| {
        Button::sign(glyph, said)
            .kind(Kind::GhostMuted)
            .sign_size(14.0)
            .build(look, move |state: &mut S| press(write(state)))
    };
    let closed = review.all_folded();
    let (glyph, said) = if closed {
        (&icons::CHEVRONS_UP_DOWN, texts.expand_files)
    } else {
        (&icons::CHEVRONS_DOWN_UP, texts.collapse_files)
    };
    let folds = sign(glyph, said, |review| review.fold_all(!review.all_folded())).key("folds");
    let layouts = [texts.view_stacked, texts.view_split];
    let layout = Segments::new("layout", texts.diff_layout, &layouts, Some(usize::from(review.is_split())))
        .signs(&[&icons::ROWS_3, &icons::COLUMNS_2])
        .build(look, move |state: &mut S, at, _: &mut Tx| write(state).set_split(at == 1));
    let wraps = review.wraps();
    let said = if wraps { texts.no_wrap_diff } else { texts.wrap_diff };
    let wrap = sign_toggle(look, &icons::TEXT_WRAP, said, wraps, move |state: &mut S| {
        write(state).set_wrap(!wraps);
    });
    let hides = review.ignores_space();
    let said = if hides { texts.show_space } else { texts.hide_space };
    let space = sign_toggle(look, &icons::PILCROW, said, hides, move |state: &mut S| {
        (access.ignore_space)(state, !hides);
    });
    let refresh = Button::sign(&icons::REFRESH_CW, texts.refresh_diff)
        .kind(Kind::GhostMuted)
        .sign_size(14.0)
        .build(look, move |state: &mut S| (access.refresh)(state));
    row()
        .key("bar")
        .w_full()
        .h(HIGH + 12.0)
        .pb(12.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .children(access.thread.then(|| scope(review, look, access, layer)))
        .children((!access.thread && some).then(|| {
            let seen = [review.count_viewed(), review.diff.files().len()].map(|it| it.to_string());
            let words = seen.iter().fold(texts.viewed_of.to_owned(), |words, it| words.replacen("{}", it, 1));
            text(words).key("seen").font(font::SMALL).color(look.theme.muted)
        }))
        .child(spacer())
        .children(totals(review, look))
        .child(
            row()
                .key("ways")
                .gap(4.0)
                .center_y()
                .children(access.thread.then(|| refresh.key("refresh")))
                .children(some.then_some(folds))
                .child(layout)
                .child(wrap.key("wrap"))
                .children(access.thread.then(|| space.key("space")))
                .children(some.then(|| tree(review, look, access, layer))),
        )
}

/// How many lines all of them add and remove.
fn totals(review: &Review, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let (added, removed) = review.totals().filter(|it| *it != (0, 0))?;
    let mono = TextStyle { size: 11.0, line_height: 16.0, ..theme.fonts.code };
    let sum =
        |key: &'static str, words: String, ink| text(words).key(key).font(mono).color(ink).a11y_hidden();
    Some(
        row()
            .key("totals")
            .gap(4.0)
            .center_y()
            .role("group")
            .label(head::said_sums(look, added, removed))
            .child(sum("added", format!("+{added}"), theme.added))
            .child(sum("removed", format!("-{removed}"), theme.removed)),
    )
}

/// Which changes these are, with the menu to choose others.
fn scope<S: 'static>(review: &Review, look: &Look, access: Access<S>, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let name = |source: &Source| match source {
        Source::Thread => texts.changes.to_owned(),
        Source::LastTurn => texts.changes_turn.to_owned(),
        Source::Uncommitted => texts.changes_uncommitted.to_owned(),
        Source::Commit(commit) => commit.title.clone(),
    };
    let trigger = Button::new(&name(&review.source))
        .kind(Kind::Secondary)
        .size(Size::Xs)
        .after(&icons::CHEVRON_DOWN)
        .face(look)
        .max_w(200.0);
    let item = |source: Source, key: &str| {
        MenuItem::new(name(&source))
            .key(key)
            .radio(review.source == source)
            .on_select(move |state: &mut S| (access.choose)(state, source.clone()))
    };
    let menu = Menu::new("sources")
        .label(texts.changes_source)
        .trigger(trigger)
        .open_state(&review.sources, move |state: &mut S| &mut (access.write)(state).sources)
        .max_width(WIDEST_MENU)
        .item(item(Source::Thread, "thread"))
        .item(item(Source::Uncommitted, "uncommitted"))
        .item(item(Source::LastTurn, "turn"));
    let menu = match review.commits.as_slice() {
        [] => menu,
        commits => {
            commits.iter().take(MOST_COMMITS).fold(menu.separator().group_label(texts.commits), |menu, it| {
                menu.item(item(Source::Commit(it.clone()), &it.id))
            })
        }
    };
    menu.build(&look.theme.kit, layer)
}

/// The files there are, to go to one of them.
fn tree<S: 'static>(review: &Review, look: &Look, access: Access<S>, layer: &mut Vec<El>) -> El {
    let (texts, files) = (look.texts, review.diff.files());
    let trigger = Button::sign(&icons::FOLDER_TREE, texts.go_to_file)
        .kind(Kind::GhostMuted)
        .sign_size(14.0)
        .on(review.files.is_open())
        .face(look);
    let menu = Menu::new("file-list")
        .label(texts.go_to_file)
        .trigger(trigger)
        .open_state(&review.files, move |state: &mut S| &mut (access.write)(state).files);
    let menu = files.iter().enumerate().fold(menu, |menu, (file, it)| {
        let (folder, name) = split_path(it.path());
        let (glyph, ink, said) = head::status(it.status, look);
        let item = MenuItem::new(name)
            .key(format!("file-{file}"))
            .lead(rune::icon(glyph, 16.0).color(ink).a11y_hidden())
            .a11y_description(format!("{said}, {folder}"))
            .selected(file == review.diff.visible_file())
            .on_select_tx(move |state: &mut S, tx: &mut Tx| {
                (access.write)(state).diff.scroll_to_file(file, tx);
            });
        menu.item(if folder.is_empty() { item } else { item.description(folder) })
    });
    menu.build(&look.theme.kit, layer)
}
