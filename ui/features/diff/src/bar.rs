//! The row above the changes: which ones they are, how many lines, and how they are shown.

use crucible_kit::{Button, Kind, Look, Segments, Size, sign_toggle};
use crucible_theme::{font, icons};
use rune::{El, TextStyle, Tx, row, spacer, text};
use rune_kit::{Menu, MenuItem};

use crate::view::Access;
use crate::{Review, Source, head};

/// Nobody looks for an old commit in a menu.
const MOST_COMMITS: usize = 20;
const WIDEST_MENU: f32 = 420.0;
const HIGH: f32 = 28.0;

pub(crate) fn bar<S: 'static>(state: &S, look: &Look, access: Access<S>, layer: &mut Vec<El>) -> El {
    let (texts, write, review) = (look.texts, access.write, (access.read)(state));
    let some = !review.every.is_empty();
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
    let (tests, hides) = (review.tests(), review.aside.hides_tests);
    let said = if hides { (texts.show_hidden_tests)(tests) } else { texts.hide_tests.to_owned() };
    let tested = sign_toggle(look, &icons::FLASK_CONICAL_OFF, &said, hides, move |state: &mut S| {
        write(state).hide_tests(!hides);
    });
    let tree = review.aside.tree;
    let said = if tree { texts.hide_tree } else { texts.show_tree };
    let tree = sign_toggle(look, &icons::FOLDER_TREE, said, tree, move |state: &mut S| {
        write(state).aside.tree = !tree;
    });
    let refresh = Button::sign(&icons::REFRESH_CW, texts.refresh_diff)
        .kind(Kind::GhostMuted)
        .sign_size(14.0)
        .build(look, move |state: &mut S| (access.refresh)(state));
    let border = look.theme.t.border;
    let bar = row().key("bar").w_full().h(HIGH + 12.0).gap(8.0).center_y();
    let bar = match access.start {
        Some(start) => bar
            .px(16.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], border.alpha(border.a * 0.6))
            .child(start(state, look, layer))
            .children(some.then(|| files(review, look))),
        None => bar.pb(12.0).px(8.0),
    };
    bar.children(access.thread.then(|| scope(review, look, access, layer)))
        .children(
            (!access.thread && some && access.start.is_none())
                .then(|| text(seen(review, look)).key("seen").font(font::SMALL).color(look.theme.muted)),
        )
        .child(spacer())
        .children(if access.start.is_none() { totals(review, look) } else { None })
        .child(
            row()
                .key("ways")
                .gap(4.0)
                .center_y()
                .children(access.thread.then(|| refresh.key("refresh")))
                .children((some && access.start.is_none()).then_some(folds.clone()))
                .child(layout)
                .child(wrap.key("wrap"))
                .children(access.thread.then(|| space.key("space")))
                .children((tests > 0).then(|| tested.key("tests")))
                .children((some && access.start.is_some()).then_some(folds))
                .children(some.then(|| tree.key("tree"))),
        )
}

fn seen(review: &Review, look: &Look) -> String {
    let seen = [review.count_viewed(), review.diff.files().len()].map(|it| it.to_string());
    seen.iter().fold(look.texts.viewed_of.to_owned(), |words, it| words.replacen("{}", it, 1))
}

/// How many files there are, and how many of them were viewed.
fn files(review: &Review, look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    let small = |said: String, color| text(said).font(font::even(font::SMALL)).color(color);
    row()
        .key("files")
        .ml(4.0)
        .min_w(0.0)
        .shrink()
        .gap(6.0)
        .center_y()
        .child(small((look.texts.files)(review.diff.files().len()), muted).key("count"))
        .child(small("·".to_owned(), muted.alpha(muted.a * 0.5)).a11y_hidden())
        .child(small(seen(review, look), muted).key("seen").truncate().shrink())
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
        .min_w(0.0)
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
    // Without room for all of it, its name is cut rather than what stands after it.
    row().key("scope").min_w(0.0).shrink().child(menu.build(&look.theme.kit, layer).min_w(0.0).shrink())
}
