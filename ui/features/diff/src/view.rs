use std::collections::BTreeSet;

use crucible_kit::{
    Look, Texts, counts, file_name, icon_button, meter, placeholder, said_counts, split_path,
};
use crucible_proto::Section;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, icon, row, spacer, text};
use rune_kit::diff::{DiffLabel, DiffRowKind, DiffView, FileStatus, FoldRow, LineKind};
use rune_kit::{Menu, MenuItem};

use crate::{Found, Review, Source, comments, find};

/// A repository without a server has never pushed anything. Nobody looks for an old commit in a menu.
const MOST_COMMITS: usize = 20;
const WIDEST_MENU: f32 = 420.0;

/// As high as a line of code.
const LINE: f32 = font::CODE.line_height;

/// How the view finds its state within the window's, and what it cannot do by itself.
pub struct Access<S> {
    pub read: fn(&S) -> &Review,
    pub write: fn(&mut S) -> &mut Review,
    pub choose: fn(&mut S, Source),
    /// Lines that differ only in spaces should be shown, or no longer.
    pub ignore_space: fn(&mut S, bool),
    /// Whether some of what is shown may come from another agent.
    pub shared: fn(&S) -> bool,
    /// Whether files may go back right now.
    pub can_discard: fn(&S) -> bool,
    /// The files at these paths should be as they were before the changes shown, or only a section of the one
    /// file. A renamed file has two.
    pub discard: fn(&mut S, Vec<String>, Option<Section>),
    /// Shows a file as a whole, at this line.
    pub open_file: fn(&mut S, &str, Option<usize>, &mut Tx),
    /// The collected comments should go to the agent.
    pub send: fn(&mut S, &'static Texts),
    /// Whether they are the changes of a thread, with a choice of what to compare and files to open in it.
    pub thread: bool,
    /// Shows the commits that changed the file at this path, where there are commits to show.
    pub file_history: Option<fn(&mut S, &str)>,
}

impl<S> Clone for Access<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Access<S> {}

/// All changes below a bar with what can be done about them.
pub fn review<S: 'static>(state: &S, look: &Look, access: Access<S>, layer: &mut Vec<El>) -> El {
    let Access { send, .. } = access;
    let (theme, texts) = (&look.theme, look.texts);
    let review = (access.read)(state);
    let split = review.is_split();
    let files = review.diff.files().len();
    let bar = row()
        .key("bar")
        .w_full()
        .h(40.0)
        .px(8.0)
        .gap(2.0)
        .center_y()
        .children(access.thread.then(|| sources(review, look, access, layer)))
        .children((files > 0).then(|| go_to(review, look, access, layer)))
        .child(spacer())
        .children((files > 0).then(|| viewed(review, look)))
        .children((files > 0).then(|| {
            icon_button(look, &icons::SEARCH, texts.find_changes)
                .key("find")
                .on_press(move |state: &mut S, tx: &mut Tx| (access.write)(state).find(tx))
        }))
        .child(
            icon_button(look, &icons::COLUMNS, texts.side_by_side)
                .key("split")
                .a11y_selected(split)
                .on_press(move |state: &mut S| (access.write)(state).set_split(!split)),
        );
    let note = |words: &str| placeholder(look, words);
    let comments = review.comments().len();
    let comments = (comments > 0 && access.thread).then(|| comments::bar(comments, look, send));
    let pane = col().w_full().h_full().min_w(0.0).child(bar);
    let cut = match &review.found {
        Found::Nothing => return pane.child(note(texts.changes_loading)),
        Found::NoRepository => {
            let reason = match review.source() {
                Source::Thread | Source::Uncommitted => texts.no_repository,
                Source::LastTurn => texts.turn_not_kept,
                Source::Commit(_) => texts.commit_gone,
            };
            return pane.child(note(reason)).children(comments);
        }
        Found::Changes(_) if files == 0 => return pane.child(note(texts.no_changes)).children(comments),
        Found::Changes(changes) => changes.cut,
    };
    let (header, card, noted, line) = (look.clone(), theme.card, look.clone(), look.clone());
    let diff = DiffView::new(
        move |state: &S| &(access.read)(state).diff,
        move |state: &mut S| &mut (access.write)(state).diff,
    )
    .key("changes")
    .look(theme.diff)
    .syntax_theme(theme.syntax)
    .fold_row(FoldRow::LineInfo)
    .header_height(size::BLOCK_HEADER)
    .decorate_row(move |state: &S, row, el| {
        // In a new file everything would be green, which says nothing. The bar remains.
        let review = (access.read)(state);
        let file = review.diff.files().get(row.file);
        let new = file.is_some_and(|it| it.status == FileStatus::Added);
        let el = if new && row.kind == DiffRowKind::Line { el.fill(card) } else { el };
        let Some(place) = review.section(row).filter(|_| (access.can_discard)(state)) else { return el };
        let (file, place) = (row.file, place.clone());
        let discard = icon_button(&line, &icons::ARROW_BACK_UP, texts.discard_section)
            .key("discard-section")
            .size(LINE, LINE)
            .fill(line.theme.raised)
            .pin(None, Some(0.0), Some(0.0), None)
            .sticky_right(8.0)
            .group_opacity(0.0, 1.0)
            .on_press(move |state: &mut S| {
                if let Some((path, section)) = (access.read)(state).describe(file, &place) {
                    (access.discard)(state, vec![path], Some(section));
                }
            });
        el.hover_group().child(discard)
    })
    .file_header(move |state: &S, file, closed| {
        let can_discard = (access.can_discard)(state);
        let viewed = (access.read)(state).is_viewed(file);
        (access.read)(state).diff.files().get(file).map_or_else(row, |it| {
            row()
                .w_full()
                .h_full()
                .px(12.0)
                .gap(8.0)
                .center_y()
                .fill(header.theme.code)
                .child(
                    icon(if closed { &icons::CHEVRON_RIGHT } else { &icons::CHEVRON_DOWN }, size::ICON)
                        .color(header.theme.muted)
                        .a11y_hidden(),
                )
                .child(status(it.status, &header))
                .children(file_name(&header, it.path()))
                .child(spacer())
                .children(counts(&header, it.additions(), it.deletions()))
                .children(it.new_path.clone().filter(|_| access.thread).map(|path| {
                    let changed =
                        it.hunks.iter().flat_map(|it| &it.lines).find(|it| it.kind != LineKind::Context);
                    let line = changed.and_then(|it| it.new).map(|it| it as usize);
                    icon_button(&header, &icons::EXTERNAL_LINK, texts.open_file).key("open-file").on_press(
                        move |state: &mut S, tx: &mut Tx| (access.open_file)(state, &path, line, tx),
                    )
                }))
                .children(access.file_history.zip(it.new_path.clone()).map(|(history, path)| {
                    icon_button(&header, &icons::HISTORY, texts.file_history)
                        .key("file-history")
                        .on_press(move |state: &mut S| history(state, &path))
                }))
                .children(can_discard.then(|| {
                    let paths: BTreeSet<String> = it.old_path.iter().chain(&it.new_path).cloned().collect();
                    let paths: Vec<String> = paths.into_iter().collect();
                    icon_button(&header, &icons::ARROW_BACK_UP, texts.discard_file)
                        .key("discard")
                        .on_press(move |state: &mut S| (access.discard)(state, paths.clone(), None))
                }))
                .child({
                    let (glyph, label) = if viewed {
                        (&icons::CIRCLE_CHECK, texts.mark_unviewed)
                    } else {
                        (&icons::CIRCLE, texts.mark_viewed)
                    };
                    icon_button(&header, glyph, label)
                        .key("viewed")
                        .a11y_selected(viewed)
                        .on_press(move |state: &mut S| (access.write)(state).view(file, !viewed))
                })
        })
    })
    .marks(move |state: &S, file, line| (access.read)(state).marks(file, line))
    .on_comment(move |state: &mut S, lines, tx| (access.write)(state).comment_on(lines, tx))
    .annotation(move |state: &S, it| comments::note((access.read)(state), &it.id, &noted, access))
    .labels(move |label| {
        Some(match label {
            DiffLabel::CommentLine => texts.comment_lines.into(),
            DiffLabel::List => texts.changes.into(),
            DiffLabel::UnchangedLines(count) | DiffLabel::UnmodifiedLines(count) => {
                (texts.unchanged_lines)(count as usize)
            }
            DiffLabel::NoNewlineAtEndOfFile => texts.no_newline.into(),
            DiffLabel::BinaryFile => texts.binary_file.into(),
            DiffLabel::MovedWithoutChanges => texts.only_moved.into(),
            DiffLabel::ModeChanged => texts.mode_changed.into(),
            DiffLabel::EmptyFile => texts.empty_file.into(),
            DiffLabel::NoChanges => texts.no_changes.into(),
            DiffLabel::FileStatus(FileStatus::Added) => texts.file_added.into(),
            DiffLabel::FileStatus(FileStatus::Deleted) => texts.file_deleted.into(),
            DiffLabel::FileStatus(FileStatus::Renamed) => texts.file_renamed.into(),
            _ => return None,
        })
    })
    .build(state, &theme.kit);
    let more = cut.then(|| {
        row()
            .key("cut")
            .w_full()
            .px(16.0)
            .py(8.0)
            .child(text(texts.changes_cut).font(font::SMALL).color(theme.muted).wrap().w(0.0).grow(1.0))
    });
    let shared = (access.shared)(state).then(|| {
        row()
            .key("shared")
            .w_full()
            .px(16.0)
            .py(8.0)
            // As wide as the row and no wider, or it goes on past the edge of the pane instead of in a new line.
            .child(text(texts.changes_shared).font(font::SMALL).color(theme.muted).wrap().w(0.0).grow(1.0))
    });
    let pane = pane.children(find::bar(review, look, access)).children(shared);
    pane.child(col().key("files").w_full().grow(1.0).min_h(0.0).child(diff)).children(more).children(comments)
}

/// Changes that are only looked at, as high as they are.
pub fn still<S: 'static>(
    state: &S,
    look: &Look,
    read: fn(&S) -> &Review,
    write: fn(&mut S) -> &mut Review,
) -> El {
    let (theme, header) = (&look.theme, look.clone());
    DiffView::new(move |state: &S| &read(state).diff, move |state: &mut S| &mut write(state).diff)
        .key("changes")
        .look(theme.diff)
        .syntax_theme(theme.syntax)
        .header_height(size::BLOCK_HEADER)
        .whole(true)
        .sticky_headers(false)
        .file_header(move |state: &S, file, _| {
            read(state).diff.files().get(file).map_or_else(row, |it| {
                row()
                    .w_full()
                    .h_full()
                    .px(12.0)
                    .gap(8.0)
                    .center_y()
                    .fill(header.theme.code)
                    .child(status(it.status, &header))
                    .children(file_name(&header, it.path()))
                    .child(spacer())
                    .children(counts(&header, it.additions(), it.deletions()))
            })
        })
        .build(state, &theme.kit)
}

/// What happened to a file, as a letter in a colour of its own.
fn status(status: FileStatus, look: &Look) -> El {
    let theme = &look.theme;
    let (letter, color) = match status {
        FileStatus::Added => ("A", theme.added),
        FileStatus::Deleted => ("D", theme.removed),
        FileStatus::Renamed => ("R", theme.accent),
        _ => ("M", theme.attention),
    };
    row()
        .key("status")
        .size(18.0, 18.0)
        .center()
        .radius(5.0)
        .fill(color.alpha(0.16))
        .a11y_hidden()
        .child(text(letter).font(font::SMALL_MEDIUM).color(color))
}

/// How many files there are, with the menu to go to one of them.
fn go_to<S: 'static>(review: &Review, look: &Look, access: Access<S>, layer: &mut Vec<El>) -> El {
    let (theme, texts, files) = (&look.theme, look.texts, review.diff.files());
    let trigger = trigger(look)
        .child(text((texts.files)(files.len())).font(font::UI).color(theme.muted).truncate().shrink())
        .child(icon(&icons::CHEVRON_DOWN, 14.0).color(theme.muted).a11y_hidden());
    let menu = Menu::new("file-list")
        .label(texts.go_to_file)
        .trigger(trigger)
        .open_state(&review.files, move |state: &mut S| &mut (access.write)(state).files);
    // Under each folder with what changed in it all together, in the order its first file comes.
    let mut folders: Vec<(&str, usize, usize, Vec<usize>)> = Vec::new();
    for (file, it) in files.iter().enumerate() {
        let folder = split_path(it.path()).0;
        let at = match folders.iter().position(|it| it.0 == folder) {
            Some(at) => at,
            None => {
                folders.push((folder, 0, 0, Vec::new()));
                folders.len() - 1
            }
        };
        let group = &mut folders[at];
        (group.1, group.2) = (group.1 + it.additions(), group.2 + it.deletions());
        group.3.push(file);
    }
    let headed = folders.len() > 1 || folders.first().is_some_and(|it| !it.0.is_empty());
    let order = folders.into_iter().enumerate().flat_map(|(at, (folder, added, removed, files))| {
        let mut head = (headed && !folder.is_empty()).then(|| folder_head(at, folder, added, removed, look));
        files.into_iter().map(move |file| (file, head.take()))
    });
    let menu = order.fold(menu, |menu, (file, head)| {
        let menu = match head {
            Some(head) => menu.custom(head),
            None => menu,
        };
        let it = &files[file];
        let (folder, name) = split_path(it.path());
        let said = match it.status {
            FileStatus::Added => Some(texts.file_added),
            FileStatus::Deleted => Some(texts.file_deleted),
            FileStatus::Renamed => Some(texts.file_renamed),
            _ => None,
        };
        let item = MenuItem::new(name)
            .key(format!("file-{file}"))
            .lead(status(it.status, look))
            .badge(said_counts(it.additions(), it.deletions()))
            .selected(file == review.diff.visible_file())
            .on_select_tx(move |state: &mut S, tx: &mut Tx| {
                (access.write)(state).diff.scroll_to_file(file, tx);
            });
        // The letter is not read out, so a new, deleted or moved file says so in words.
        let item = match said {
            Some(said) if folder.is_empty() => item.a11y_description(said),
            Some(said) => item.a11y_description(format!("{said}, {folder}")),
            // The head of the folder is not read out either.
            None if headed && !folder.is_empty() => item.a11y_description(folder),
            None => item,
        };
        menu.item(if folder.is_empty() || headed { item } else { item.description(folder) })
    });
    menu.build(&theme.kit, layer)
}

/// A folder in the list of files, with the lines added and removed in all of them.
fn folder_head(at: usize, folder: &str, added: usize, removed: usize, look: &Look) -> El {
    let theme = &look.theme;
    row()
        .key(format!("folder-{at}"))
        .w_full()
        .h(28.0)
        .px(12.0)
        .gap(6.0)
        .center_y()
        .a11y_hidden()
        .child(icon(&icons::FOLDER, 13.0).color(theme.muted))
        .child(text(folder.to_owned()).font(font::SMALL_MEDIUM).color(theme.muted).truncate().shrink())
        .child(spacer())
        .children(counts(look, added, removed))
}

/// How many of the files the user has seen.
fn viewed(review: &Review, look: &Look) -> El {
    let (theme, texts, files) = (&look.theme, look.texts, review.diff.files().len());
    let seen = review.count_viewed();
    let said = texts.viewed_of.replacen("{}", &seen.to_string(), 1).replacen("{}", &files.to_string(), 1);
    let full = seen as f32 / files.max(1) as f32;
    row()
        .key("seen")
        .h(size::ROW)
        .px(6.0)
        .gap(8.0)
        .center_y()
        .label(said.clone())
        .help(said)
        .child(text(format!("{seen}/{files}")).key("progress").font(font::SMALL).color(theme.muted))
        .child(row().key("place").w(40.0).child(meter(look, full, theme.accent).key("bar")))
}

fn trigger(look: &Look) -> El {
    row()
        .h(size::ROW)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(look.theme.raised)
        .cursor(Cursor::Pointer)
}

/// Which changes these are, and what is left out.
fn sources<S: 'static>(review: &Review, look: &Look, access: Access<S>, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let name = |source: &Source| match source {
        Source::Thread => texts.changes_all.to_owned(),
        Source::LastTurn => texts.changes_turn.to_owned(),
        Source::Uncommitted => texts.changes_uncommitted.to_owned(),
        Source::Commit(commit) => commit.title.clone(),
    };
    let trigger = trigger(look)
        .max_w(200.0)
        .child(
            text(name(&review.source))
                .key("name")
                .font(font::UI_MEDIUM)
                .color(theme.text)
                .truncate()
                .shrink(),
        )
        .child(icon(&icons::CHEVRON_DOWN, 14.0).color(theme.muted).a11y_hidden());
    let ignore = review.ignore_space;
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
        .item(item(Source::LastTurn, "turn"))
        .item(item(Source::Uncommitted, "uncommitted"));
    let menu = match review.commits.as_slice() {
        [] => menu,
        commits => {
            commits.iter().take(MOST_COMMITS).fold(menu.separator().group_label(texts.commits), |menu, it| {
                menu.item(item(Source::Commit(it.clone()), &it.id))
            })
        }
    };
    menu.separator()
        .item(
            MenuItem::new(texts.hide_space)
                .key("space")
                .checked(ignore)
                .on_select(move |state: &mut S| (access.ignore_space)(state, !ignore)),
        )
        .build(&theme.kit, layer)
}
