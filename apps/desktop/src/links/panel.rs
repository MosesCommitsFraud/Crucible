//! The links of a thread as a tab beside its chat.

use crucible_kit::{Button, Kind, Look, Size, centered};
use crucible_proto::{LinkKey, LinkedItem};
use crucible_theme::{font, icons};
use rune::{El, PointerPress, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::{MenuItem, context_menu};

use super::is_open;
use crate::app::App;
use crate::issue_list::{self, row::Shows};
use crate::overview;
use crate::pull_list;

const EDGE: f32 = 6.0;

/// `room` is how wide the panel is.
pub fn panel(app: &App, look: &Look, room: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let branch = app.branch_link();
    let linked: Vec<_> = app.own_links().map(|it| it.key()).filter(|it| Some(*it) != branch).collect();
    let (issues, pulls): (Vec<_>, Vec<_>) = linked.into_iter().partition(|it| it.issue);
    let pulls: Vec<_> = branch.into_iter().chain(pulls).collect();
    if issues.is_empty() && pulls.is_empty() {
        return empty(look);
    }
    let line = |key: &LinkKey| Some(line(app, *key, &app.linked_item(*key)?, room - 2.0 * EDGE, look));
    let name = |said: &'static str| text(said).font(font::SMALL_MEDIUM).color(t.muted_foreground);
    let above = (!issues.is_empty()).then(|| {
        let head = row().key("name").w_full().px(8.0).py(4.0).child(name(texts.issues));
        let lines = issues.iter().filter_map(line);
        col().key("issues").w_full().role("group").label(texts.linked_issues).child(head).children(lines)
    });
    let between = (!issues.is_empty() && !pulls.is_empty()).then(|| {
        let head = row().w_full().px(12.0).pt(8.0).pb(4.0).child(name(texts.pull_requests));
        let edge = el().w_full().h(1.0).fill(t.border.alpha(t.border.a * 0.6));
        col().key("between").w_full().mt(8.0).child(edge).child(head)
    });
    let list = col()
        .key("list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(EDGE)
        .scroll(ScrollSpec::default())
        .children(above)
        .children(between)
        .children(pulls.iter().filter_map(line));
    col().key("links").w_full().grow(1.0).min_h(0.0).child(list).child(foot(app, &pulls, look))
}

fn empty(look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let faint = t.muted_foreground.alpha(t.muted_foreground.a * 0.6);
    let link = Button::new(texts.link_pull).glyph(&icons::PLUS).sign_size(14.0).kind(Kind::Outline);
    let why = centered(texts.no_links_why, font::SMALL, t.muted_foreground, 240.0).key("why");
    col()
        .key("links")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(24.0)
        .gap(8.0)
        .center()
        .child(icon(&icons::LINK_2, 24.0).color(faint).a11y_hidden())
        .child(text(texts.no_links).key("none").font(font::UI_MEDIUM).color(t.foreground))
        .child(why)
        .child(link.size(Size::Sm).build(look, App::ask_for_link).key("link"))
}

fn called(item: &LinkedItem) -> String {
    match item {
        LinkedItem::Pull(it) => format!("#{}", it.number),
        LinkedItem::Issue(it) => it.called(),
    }
}

fn line(app: &App, key: LinkKey, item: &LinkedItem, room: f32, look: &Look) -> El {
    let project = key.project;
    let line = match item {
        LinkedItem::Pull(pull) => {
            let entry = pull_list::order::Entry { project, pull };
            let under = pull_list::order::Kind::Only;
            let shows = pull_list::row::Shows { words: "", under, several: false, room };
            pull_list::row::line(app, &entry, shows, look)
        }
        LinkedItem::Issue(issue) => {
            let keeper = app.keeper(project);
            let assigned = app.own_names().is_assigned(issue);
            let shows = Shows { scope: true, keeper: keeper.as_ref(), room, assigned };
            issue_list::row::line(app, &issue_list::Entry { project, issue }, shows, look)
        }
    };
    let said = look.texts.actions_for.replacen("{}", &called(item), 1);
    let more = Button::sign(&icons::ELLIPSIS, &said).kind(Kind::GhostMuted).size(Size::Xs).sign_size(14.0);
    let more = more
        .build(look, move |app: &mut App| {
            let [x, y, _, high] = app.links.places.get(&key).copied().unwrap_or_default();
            app.links.menu = Some((key, PointerPress { x, y: y + high + 4.0 }));
        })
        .key("more")
        .on_layout_tx(move |app: &mut App, at, tx: &mut Tx| {
            app.links.places.insert(key, at);
            tx.live_only();
        });
    let open = app.links.menu.is_some_and(|it| it.0 == key);
    let more = if open { more } else { more.group_opacity(0.0, 1.0) };
    let over = row().key("over").absolute(0.0, 0.0).w_full().h_full().padding(2.0).items_end().justify_end();
    // While Shift is held, what can be done at once stands there.
    let over = (!app.pull_list.quick.held).then(|| over.child(more));
    let kind = if key.issue { "issue" } else { "pull" };
    col()
        .key(format!("line-{kind}-{project}-{}", key.number))
        .w_full()
        .hover_group()
        .child(line.px(8.0))
        .children(over)
        .on_secondary_press(move |app: &mut App, at, _| app.links.menu = Some((key, at)))
}

/// How many there are, and since when that is known.
fn foot(app: &App, pulls: &[LinkKey], look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let open = pulls.iter().filter(|it| app.linked_item(**it).is_some_and(|it| is_open(&it))).count();
    let counts = (!pulls.is_empty())
        .then(|| format!("{} · {}", (texts.pulls_open_count)(open), (texts.linked_count)(pulls.len())));
    let synced =
        app.links.synced.map(|at| texts.synced.replacen("{}", &overview::ago(at, app.now, texts), 1));
    let said: Vec<_> = counts.into_iter().chain(synced).collect();
    let said = text(said.join(" · ")).key("said").font(font::TINY).color(t.muted_foreground);
    let link = Button::new(texts.link_pull).glyph(&icons::PLUS).sign_size(14.0).kind(Kind::Ghost);
    let line = row().w_full().px(8.0).py(6.0).center_y().child(said.truncate().shrink()).child(spacer());
    let line = line.child(link.size(Size::Xs).build(look, App::ask_for_link).key("link"));
    let edge = el().w_full().h(1.0).fill(t.border.alpha(t.border.a * 0.6));
    col().key("foot").w_full().child(edge).child(line)
}

/// What can be done with the link that was pressed.
pub fn menu(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some((key, at)) = app.links.menu else { return };
    let (Some(thread), Some(item)) = (app.open, app.linked_item(key)) else { return };
    let texts = look.texts;
    let entry = |name: &str, key: &str, glyph| {
        let lead = icon(glyph, 14.0).color(look.theme.t.muted_foreground).a11y_hidden();
        MenuItem::new(name.to_owned()).key(key.to_owned()).lead(lead)
    };
    let url = match &item {
        LinkedItem::Pull(it) => it.url.clone(),
        LinkedItem::Issue(it) => it.url.clone(),
    };
    let menu = context_menu("link-menu", el(), Some(at))
        .label(texts.actions_for.replacen("{}", &called(&item), 1))
        .on_close(|app: &mut App| app.links.menu = None)
        .item(entry(texts.copy_link, "copy", &icons::LINK).on_select_tx(move |app: &mut App, tx: &mut Tx| {
            app.links.menu = None;
            tx.copy(url.clone());
        }))
        .item(entry(texts.open_it, "open", &icons::ARROW_UP_RIGHT).on_select(move |app: &mut App| {
            app.links.menu = None;
            if key.issue {
                app.visit_issue(key.project, key.number);
            } else {
                app.visit_pull(key.project, key.number);
            }
        }));
    // Only that of the branch is watched for the agent.
    let own = app.branch_link() == Some(key);
    let watched = app.watches(thread);
    let watch = (own && (watched || is_open(&item))).then(|| {
        let (glyph, name) = if watched {
            (&icons::EYE_OFF, texts.stop_watching_link)
        } else {
            (&icons::EYE, texts.watch_changes)
        };
        entry(name, "watch", glyph).on_select(move |app: &mut App| {
            app.links.menu = None;
            app.toggle_watch(thread);
        })
    });
    let unlink = (!own).then(|| {
        entry(texts.unlink_from_thread, "unlink", &icons::UNLINK_2).on_select(move |app: &mut App| {
            app.links.menu = None;
            app.unlink_thread(thread, key);
        })
    });
    watch
        .into_iter()
        .chain(unlink)
        .fold(menu, |menu, it| menu.item(it))
        .build_overlay(&look.theme.kit, layer);
}
