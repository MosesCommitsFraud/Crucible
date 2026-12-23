//! What was said about a pull request and what happened to it, one below the other.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Pull, PullDetail, PullState, Time};
use crucible_theme::{font, icons};
use rune::{Cursor, El, col};
use rune_kit::{Menu, MenuItem, Placement};

use super::remarks::{Outcome, Said};
use super::{actions, quiet, small, who};
use crate::app::App;
use crate::desk::On;
use crate::desk::panel::section;
use crate::desk::talk::{did, happened, sign};
use crate::pull::signs;
use crate::pulls::PullTab;
use crate::views::GAP;

/// How many conversations are shown at first, and with each press more.
const SHOWN: usize = 10;
const ACTIVITY: &str = "comments";

/// The menu for which comments are shown.
fn filter(app: &App, hidden: usize, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let state = &app.pulls.menus[actions::SHOWN];
    let words = if hidden > 0 { (texts.hidden)(hidden) } else { texts.filter_name.to_owned() };
    let face = quiet(&words, &icons::LIST_FILTER).kind(Kind::GhostMuted).on(state.is_open()).face(look);
    let item = |name: &'static str, key: &str, on: bool, turn: fn(&mut App)| {
        MenuItem::new(name).key(key.to_owned()).checked(on).close_on_select(false).on_select(turn)
    };
    Menu::new("pull-comments")
        .label(texts.filter_comments)
        .trigger(face)
        .gutter(GAP)
        .placement(Placement::BottomEnd)
        .open_state(state, |app: &mut App| &mut app.pulls.menus[actions::SHOWN])
        .group_label(texts.show_name)
        .item(item(texts.bot_comments, "bots", !app.pulls.no_bots, |app| {
            app.pulls.no_bots = !app.pulls.no_bots;
        }))
        .item(item(texts.settled_comments, "settled", !app.pulls.no_settled, |app| {
            app.pulls.no_settled = !app.pulls.no_settled;
        }))
        .build(&look.theme.kit, layer)
}

fn order_words(oldest: bool, look: &Look) -> &'static str {
    if oldest { look.texts.oldest_first } else { look.texts.newest_first }
}

/// How wide the button for the order gets with its words.
pub fn order_wide(oldest: bool, look: &Look) -> f32 {
    rune::text::measure(order_words(oldest, look), &[], font::SMALL_MEDIUM, None).0 + 31.0
}

/// The button that turns an order around. Without a name only its sign is seen.
pub fn order(oldest: bool, named: bool, said: [&str; 2], look: &Look, turn: fn(&mut App)) -> El {
    let said = said[usize::from(oldest)];
    let turned = if named {
        quiet(order_words(oldest, look), &icons::ARROW_DOWN_UP).said(said)
    } else {
        Button::sign(&icons::ARROW_DOWN_UP, said).sign_size(12.0).size(Size::Xs)
    };
    let turned = turned.kind(Kind::GhostMuted);
    turned.build(look, turn).key("order")
}

/// Something that stands between the comments.
enum Item<'a> {
    Said(Said<'a>),
    Opened,
    Ended,
    /// Commits of one author with nothing between them: whose, how many, and the last one.
    Commits(&'a str, usize, usize),
}

/// The last `most` of what was said and what else happened since, the oldest first, and how many are left out.
fn items<'a>(
    pull: &'a Pull,
    detail: &'a PullDetail,
    mut said: Vec<Said<'a>>,
    most: usize,
) -> (Vec<(Time, Item<'a>)>, usize) {
    let older = said.len().saturating_sub(most);
    said.truncate(most);
    let since = if older > 0 { said.last().map_or(0, |it| it.first().at) } else { 0 };
    let mut all: Vec<_> = said.into_iter().map(|it| (it.first().at, Item::Said(it))).collect();
    // It was opened with the commits that are no newer.
    let commits = detail.commits.iter().enumerate().filter(|(_, it)| it.at > pull.created);
    all.extend(commits.map(|(at, it)| (it.at, Item::Commits(&it.author, 1, at))));
    all.extend((pull.created > 0).then_some((pull.created, Item::Opened)));
    let ended = pull.ended.filter(|_| matches!(pull.state, PullState::Merged | PullState::Closed));
    all.extend(ended.map(|at| (at, Item::Ended)));
    all.retain(|it| it.0 >= since);
    all.sort_by_key(|it| it.0);
    let mut rows: Vec<(Time, Item)> = Vec::new();
    for (at, item) in all {
        match (rows.last_mut(), &item) {
            (Some((last, Item::Commits(whose, count, newest))), Item::Commits(author, _, it))
                if whose == author =>
            {
                (*last, *count, *newest) = (at, *count + 1, *it);
            }
            _ => rows.push((at, item)),
        }
    }
    (rows, older)
}

pub fn activity(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let all = Said::all(detail);
    let count = all.len();
    let shown: Vec<_> =
        all.into_iter().filter(|it| it.is_shown(!app.pulls.no_bots, !app.pulls.no_settled)).collect();
    let hidden = count - shown.len();
    let acts = if count == 0 {
        Vec::new()
    } else {
        let said = [texts.show_oldest_comments, texts.show_newest_comments];
        let turn = |app: &mut App| app.pulls.newest = !app.pulls.newest;
        vec![filter(app, hidden, look, layer), order(!app.pulls.newest, true, said, look, turn)]
    };
    section(app, (On::Pull, ACTIVITY, true), texts.issue_activity, look, acts, || {
        let nothing = shown.is_empty().then(|| match count {
            0 => texts.no_comments.to_owned(),
            1 => texts.only_comment_hidden.to_owned(),
            _ => (texts.comments_hidden)(count),
        });
        let nothing = nothing.map(|it| small(it, look.theme.t.muted_foreground).key("nothing").px(12.0));
        let (items, older) = items(pull, detail, shown, SHOWN * (app.pulls.further + 1));
        let more = older_ones(app, older, look);
        let mut rows: Vec<El> = items
            .iter()
            .map(|(at, it)| match it {
                Item::Said(it) => match it {
                    Said::Remark(remark) if remark.body.trim().is_empty() => verdict(app, it, look),
                    _ => None,
                }
                .unwrap_or_else(|| it.draw(app, look, layer)),
                it => event(app, pull, detail, *at, it, look),
            })
            .collect();
        if app.pulls.newest {
            rows.reverse();
        }
        let list = col().key("list").w_full().gap(12.0);
        vec![if app.pulls.newest {
            list.children(nothing).children(rows).children(more)
        } else {
            list.children(more).children(rows).children(nothing)
        }]
    })
}

/// What somebody decided without a word about it, which needs no card.
fn verdict(app: &App, said: &Said, look: &Look) -> Option<El> {
    let it = said.first();
    let outcome = Outcome::of(it)?;
    let sign = sign(outcome.glyph(), outcome.color(look));
    let (key, words) = (format!("verdict-{}", it.id), outcome.did(look));
    Some(happened(app, key, sign, who(&it.author), did(words, look), it.at, look))
}

fn event(app: &App, pull: &Pull, detail: &PullDetail, at: Time, it: &Item, look: &Look) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let (whose, count, newest) = match it {
        Item::Commits(whose, count, newest) => (*whose, *count, *newest),
        Item::Ended => {
            let (glyph, color, ..) = signs(pull, look);
            let merged = pull.state == PullState::Merged;
            let words = if merged { texts.pull_was_merged } else { texts.pull_was_closed };
            return happened(app, "ended".into(), sign(glyph, color), "", did(words, look), at, look);
        }
        Item::Opened | Item::Said(_) => {
            let sign = sign(&icons::GIT_PULL_REQUEST_ARROW, muted);
            return happened(
                app,
                "opened".into(),
                sign,
                who(&pull.author),
                did(texts.opened_this, look),
                at,
                look,
            );
        }
    };
    let commit = &detail.commits[newest];
    let words = if count == 1 { commit.title.clone() } else { (texts.commits_added)(count) };
    let sign = sign(&icons::GIT_COMMIT_HORIZONTAL, muted);
    let row = happened(app, format!("commit-{}", commit.id), sign, whose, did(words.clone(), look), at, look);
    if !detail.can.commits {
        return row;
    }
    // One is shown by itself, and several are listed.
    let id = commit.id.clone();
    row.role("button")
        .label(format!("{} {words}", who(whose)))
        .radius(4.0)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .focus_ring(2.0, 2.0, look.focus)
        .on_press(move |app: &mut App| match count {
            1 => app.show_pull_commit(Some(id.clone())),
            _ => app.show_pull_tab(PullTab::Timeline),
        })
}

fn older_ones(app: &App, older: usize, look: &Look) -> Option<El> {
    let texts = look.texts;
    let show = (older > 0).then(|| {
        let some = older.min(SHOWN);
        let words =
            texts.show_older.replacen("{}", &some.to_string(), 1).replacen("{}", &older.to_string(), 1);
        let show = Button::new(&words).kind(Kind::Outline).size(Size::Sm);
        show.build(look, |app: &mut App| app.pulls.further += 1).key("older").w_full()
    });
    let less = (app.pulls.further > 0).then(|| {
        let less = Button::new(texts.show_recent_only).kind(Kind::Ghost).size(Size::Sm);
        less.build(look, |app: &mut App| app.pulls.further = 0).key("less").w_full()
    });
    (show.is_some() || less.is_some())
        .then(|| col().key("older-ones").w_full().gap(4.0).children(show).children(less))
}
