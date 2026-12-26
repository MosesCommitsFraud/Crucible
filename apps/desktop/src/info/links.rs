//! The pull requests and issues a thread is linked to, each below its title with its number.

use crucible_kit::{Link, Look};
use crucible_proto::{LinkKey, LinkedItem, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, col, icon, row, text};

use super::lines::{LABEL, faint, ink, line, pressed};
use crate::app::App;
use crate::carry::{Carried, carries};
use crate::issue_list;
use crate::pull::signs;

pub fn lines(app: &App, look: &Look) -> Vec<El> {
    let Some(thread) = app.open else { return Vec::new() };
    let branch = app.branch_link();
    let keys: Vec<_> = app.own_links().map(|it| it.key()).filter(|it| Some(*it) != branch).collect();
    let (issues, pulls): (Vec<_>, Vec<_>) = keys.into_iter().partition(|it| it.issue);
    // That of the branch stands above the others already.
    let mut lines = some(app, thread, &pulls, usize::from(branch.is_none()), look);
    lines.extend(some(app, thread, &issues, 1, look));
    lines
}

/// The first of them, and the rest once the user wants to see them.
fn some(app: &App, thread: ThreadId, keys: &[LinkKey], first: usize, look: &Look) -> Vec<El> {
    let Some(kind) = keys.first().map(|it| it.issue) else { return Vec::new() };
    let all = app.links.spread.contains(&(thread, kind));
    let seen = if all { keys } else { &keys[..first.min(keys.len())] };
    let mut lines: Vec<_> =
        seen.iter().filter_map(|it| Some(entry(app, *it, &app.linked_item(*it)?, look))).collect();
    let rest = keys.len().saturating_sub(first);
    if rest > 0 {
        let texts = look.texts;
        let (glyph, said) = if all {
            (&icons::CHEVRON_UP, texts.show_less.to_owned())
        } else {
            (&icons::CHEVRON_DOWN, texts.show_more_links.replacen("{}", &rest.to_string(), 1))
        };
        let more = pressed(line(glyph, &said, look), said, look).expanded(all);
        lines.push(more.key(if kind { "more-issues" } else { "more-pulls" }).on_press(
            move |app: &mut App| {
                let spread = &mut app.links.spread;
                if !spread.remove(&(thread, kind)) {
                    spread.insert((thread, kind));
                }
            },
        ));
    }
    lines
}

fn entry(app: &App, key: LinkKey, item: &LinkedItem, look: &Look) -> El {
    let t = &look.theme.t;
    let (glyph, color, state, title, called) = match item {
        LinkedItem::Pull(it) => {
            let (glyph, color, _, state) = signs(it, look);
            (glyph, color, state.to_owned(), &it.title, format!("#{}", it.number))
        }
        LinkedItem::Issue(it) => {
            let (glyph, color, state) = issue_list::row::sign(it, look);
            (glyph, color, state.to_owned(), &it.title, it.called())
        }
    };
    let name = text(title.clone()).key("title").font(LABEL.lh(18.0)).color(ink(look));
    let head = row()
        .key("head")
        .w_full()
        .min_h(size::DETAIL)
        .px(10.0)
        .pt(5.0)
        .pb(1.0)
        .gap(10.0)
        .items_start()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(faint(look))
        .cursor(Cursor::Pointer)
        .role("link")
        .label(format!("{state}: {title}"))
        .help(title.clone())
        .focusable(true)
        .child(row().h(18.0).center_y().child(icon(glyph, size::ICON).color(color).a11y_hidden()))
        .child(name.wrap().max_lines(2).grow(1.0).shrink().min_w(0.0).a11y_hidden())
        .on_press(move |app: &mut App| {
            if key.issue {
                app.visit_issue(key.project, key.number);
            } else {
                app.visit_pull(key.project, key.number);
            }
        });
    let address = match item {
        LinkedItem::Pull(it) => &it.url,
        LinkedItem::Issue(it) => &it.url,
    };
    let head = carries(head, Carried::Link(Link::Web(address.clone())), look);
    let keeper = app.keeper(key.project).filter(|_| key.issue);
    let keeper = keeper.map(|it| icon(it.sign(), 12.0).color(t.muted_foreground).label(it.name.clone()));
    let number = text(called).key("number").font(font::SMALL).color(t.muted_foreground).a11y_hidden();
    let below = row().key("below").w_full().h(20.0).pl(36.0).pr(10.0).gap(6.0).center_y();
    let kind = if key.issue { "issue" } else { "pull" };
    col()
        .key(format!("linked-{kind}-{}-{}", key.project, key.number))
        .w_full()
        .pb(6.0)
        .child(head)
        .child(below.child(number).children(keeper))
}
