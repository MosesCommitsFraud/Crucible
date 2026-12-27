//! A pull request above the line of now, and all that its card says once it is open.

use crucible_diff::Touched;
use crucible_kit::{Button, Look, Size};
use crucible_proto::{LinkKey, MergeState, Pull, PullDetail, PullState};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, col, el, icon, row, spacer, text};

use super::model::Map;
use super::{Opened, paint, small};
use crate::app::App;
use crate::graph::draw;
use crate::history::SIGN;
use crate::pull_list::{filters::face, need};
use crate::pull_page::stands::sentence;
use crate::{pull, reason};

/// So many files are listed, those that change the most first.
const FILES: usize = 5;
/// How long the bar of the largest one is.
const BAR: f32 = 72.0;
const FACE: f32 = 20.0;

pub fn row_of(app: &App, pull: &Pull, opened: Option<&Opened>, graph: El, map: &Map, look: &Look) -> El {
    let theme = &look.theme;
    let head = head(pull, opened.is_some(), look);
    let body = opened.and_then(|it| body(app, pull, it, look));
    let place = col().key("card").grow(1.0).min_w(0.0).radius(size::CARD_RADIUS);
    let place = match opened {
        Some(_) => place.fill(theme.t.card).border(1.0, theme.t.border),
        None => place.border(1.0, Color::TRANSPARENT),
    };
    let row = row()
        .key(format!("pull-{}", pull.number))
        .w_full()
        .pl(10.0 + paint::wide(map))
        .child(graph)
        .child(place.child(head).children(body));
    super::moves(row)
}

fn head(pull: &Pull, open: bool, look: &Look) -> El {
    let (theme, number) = (&look.theme, pull.number);
    let (glyph, color, mark, label) = pull::signs(pull, look);
    let title = text(pull.title.clone()).key("title").font(font::UI).color(theme.text).truncate();
    let first = row()
        .key("first")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(title.shrink().min_w(0.0))
        .child(spacer())
        .child(icon(glyph, SIGN).color(color).a11y_hidden())
        .child(small(format!("#{number}"), look))
        .children(mark);
    let author = (!pull.author.is_empty()).then(|| {
        let name = small(pull.author.clone(), look).key("name").truncate().shrink();
        row().key("author").gap(6.0).min_w(0.0).shrink().center_y().child(name)
    });
    let second = row()
        .key("second")
        .w_full()
        .gap(8.0)
        .center_y()
        .children(author)
        .child(small(sentence(pull, look.texts), look).key("stands").truncate().grow(1.0).min_w(0.0));
    let words = col().key("words").grow(1.0).min_w(0.0).gap(2.0).child(first).child(second);
    row()
        .key("head")
        .w_full()
        .h(draw::ROW)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(size::CARD_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}, {label}", pull.title))
        .expanded(open)
        .focusable(true)
        .on_press(move |app: &mut App| app.open_live(number))
        .children((!pull.author.is_empty()).then(|| face(look, &pull.author, FACE)))
        .child(words)
}

fn body(app: &App, pull: &Pull, opened: &Opened, look: &Look) -> Option<El> {
    let (texts, project) = (look.texts, app.history_project()?);
    let of = (project, pull.number);
    let detail = app.ahead.pull(LinkKey { project, issue: false, number: pull.number });
    let said = detail.and_then(|it| first_words(&it.body));
    let said = said.map(|it| text(it).key("said").font(font::LINE).color(look.theme.text).wrap().w_full());
    let files = match &opened.files {
        Some(Ok(files)) => files_of(files, look),
        // What went wrong with both is said once.
        Some(Err(failure)) if opened.failed.is_none() => vec![small(reason::said(failure, texts), look)],
        Some(Err(_)) => Vec::new(),
        None => vec![crucible_kit::spinner(look, SIGN, look.theme.muted)],
    };
    let files = col().key("files").w_full().gap(4.0).children(files);
    let failed = opened.failed.as_ref().filter(|_| detail.is_none());
    let failed = failed.map(|it| small(reason::said(it, texts), look).key("failed").wrap());
    let named = format!("{} #{}", texts.open_it, pull.number);
    let visit = Button::new(texts.open_it)
        .said(&named)
        .size(Size::Xs)
        .build(look, move |app: &mut App| app.go_to_pull(of.0, of.1));
    // The queue does it by itself.
    let free = !app.merges.goes_on(of) && detail.is_some_and(|it| can_merge(pull, it));
    let queued = app.merges.goes_on(of).then(|| small(texts.merge_is_queued, look).key("queued"));
    let merge = free.then(|| need::merge(app, of, look).key("merge"));
    let acts = row()
        .key("acts")
        .w_full()
        .gap(6.0)
        .center_y()
        .children(merge)
        .child(visit.key("visit"))
        .children(queued);
    let body = col()
        .key("body")
        .w_full()
        // Under the title, past the face.
        .pl(if pull.author.is_empty() { 8.0 } else { 16.0 + FACE })
        .pr(12.0)
        .pt(2.0)
        .pb(12.0)
        .gap(12.0)
        .children(said)
        .child(files)
        .child(facts(pull, detail, look))
        .children(failed)
        .child(acts);
    Some(body)
}

/// Whether the button to merge it has something to do. What else can be done is on its page.
fn can_merge(pull: &Pull, detail: &PullDetail) -> bool {
    let free = detail.merge.as_deref().is_some_and(|it| {
        let blocked = matches!(it.state, MergeState::Conflicts | MergeState::Blocked | MergeState::Draft);
        !blocked && it.auto.is_none() && !it.queued && !it.ways.is_empty()
    });
    pull.state == PullState::Open && !pull.conflicts && free
}

/// Its checks, its commits and its lines.
fn facts(pull: &Pull, detail: Option<&PullDetail>, look: &Look) -> El {
    let (theme, texts, checks) = (&look.theme, look.texts, pull.checks);
    let counted = [
        (checks.failed, texts.checks_failed, theme.error),
        (checks.pending, texts.checks_pending, theme.attention),
        (checks.passed, texts.checks_passed, theme.added),
    ];
    let checks = counted.into_iter().filter(|it| it.0 > 0).map(|(count, say, color)| {
        let dot = el().size(6.0, 6.0).radius(3.0).fill(color).a11y_hidden();
        row().gap(6.0).center_y().child(dot).child(small(say(count as usize), look))
    });
    let commits = detail.map(|it| it.commits.len()).filter(|it| *it > 0);
    let commits = commits.map(|count| {
        let sign = icon(&icons::GIT_COMMIT, SIGN).color(theme.muted).a11y_hidden();
        row().gap(4.0).center_y().child(sign).child(small((texts.commits_count)(count), look))
    });
    let lines = (pull.added + pull.removed > 0).then(|| lines(pull.added, pull.removed, look));
    let all = checks.chain(commits).chain(lines).enumerate();
    row()
        .key("facts")
        .w_full()
        .gap(14.0)
        .center_y()
        .flex_wrap()
        .children(all.map(|(at, it)| it.key(format!("fact-{at}"))))
}

fn lines(added: u64, removed: u64, look: &Look) -> El {
    let count = |said: String, color| text(said).font(font::even(font::SMALL)).color(color);
    row()
        .key("lines")
        .gap(4.0)
        .child(count(format!("+{added}"), look.theme.added))
        .child(count(format!("−{removed}"), look.theme.removed))
}

fn files_of(files: &[Touched], look: &Look) -> Vec<El> {
    let of = |it: &Touched| it.added + it.removed;
    let mut files: Vec<&Touched> = files.iter().collect();
    files.sort_by_key(|it| std::cmp::Reverse(of(it)));
    let most = files.first().map_or(1, |it| of(it).max(1));
    let more = files.len().saturating_sub(FILES);
    let rows = files.iter().take(FILES).enumerate().map(|(at, it)| {
        let long = |count: usize| if count == 0 { 0.0 } else { (BAR * count as f32 / most as f32).max(2.0) };
        let part = |wide: f32, color: Color| el().w(wide).h(4.0).radius(2.0).fill(color);
        let parts = [(long(it.added), look.theme.added), (long(it.removed), look.theme.removed)];
        let parts = parts.into_iter().filter(|it| it.0 > 0.0).map(|(wide, color)| part(wide, color));
        let bar = row().key("bar").w(BAR + 4.0).gap(2.0).justify_end().a11y_hidden().children(parts);
        let name = text(it.path.clone()).key("path").font(font::SMALL).color(look.theme.text);
        row()
            .key(format!("file-{at}"))
            .w_full()
            .gap(10.0)
            .center_y()
            .child(name.truncate().grow(1.0).min_w(0.0))
            .child(bar)
            .child(lines(it.added as u64, it.removed as u64, look).min_w(64.0).justify_end())
    });
    let more = (more > 0).then(|| small((look.texts.more_files_changed)(more), look).key("more"));
    rows.chain(more).collect()
}

/// The first paragraph of a description, as plain words. Headings, pictures and what templates hide say nothing.
fn first_words(body: &str) -> Option<String> {
    const LONGEST: usize = 280;
    let mut rest = body.replace("\r\n", "\n");
    while let Some(from) = rest.find("<!--") {
        let end = rest[from..].find("-->").map_or(rest.len(), |it| from + it + 3);
        rest.replace_range(from..end, "");
    }
    let says = |it: &&str| {
        let it = it.trim();
        !it.is_empty() && !["#", "```", "|", "<", "![", "---"].iter().any(|sign| it.starts_with(sign))
    };
    // A heading may stand right above its words.
    let words = |it: &str| {
        let lines: Vec<&str> = it.lines().filter(|it| !it.trim_start().starts_with('#')).collect();
        lines.join("\n")
    };
    let first = rest.split("\n\n").map(words).find(|it| says(&it.as_str()))?;
    let plain = first.replace(['`', '*'], "");
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let plain = plain.strip_prefix("- ").map_or(plain.clone(), str::to_owned);
    Some(match plain.char_indices().nth(LONGEST) {
        Some((at, _)) => format!("{}…", plain[..at].trim_end()),
        None => plain,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_description_begins_with_its_first_words() {
        let said = |it: &str| first_words(it);
        assert_eq!(said("## Why\nIt was **slow**.\n\nMore."), Some("It was slow.".into()));
        assert_eq!(said("<!-- fill\n\nin -->\n\n![x](y)\n\nTwo\r\nlines"), Some("Two lines".into()));
        assert_eq!(said("# Only a title\n\n<!-- open"), None);
        assert_eq!(said(""), None);
        assert_eq!(said(&"ä".repeat(400)).unwrap().chars().count(), 281);
    }
}
