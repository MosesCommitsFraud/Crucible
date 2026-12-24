//! The page around the list: the search, the filters, and what stands there while there is nothing to list.

use crucible_kit::{Button, Kind, Look, Segments, Size};
use crucible_theme::{font, icons};
use rune::{El, LoopSpec, ScrollSpec, Tx, col, icon, row, text};

use super::{Group, MOST, Part, STEP, Shown, filters, row as rows};
use crate::app::App;
use crate::pull_list::page::{Search, WIDEST, bar, loading, side, stale};
use crate::reason;
use crate::views;
use crate::way::Board;

const SEARCH: &str = "issues-search";

impl App {
    /// Leads the keyboard to the search.
    pub fn search_issues(&mut self, tx: &mut Tx) {
        tx.focus_when_shown(SEARCH, false);
    }
}

/// `room` is how wide the page is.
pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Option<El> {
    if app.board != Some(Board::Issues) {
        return None;
    }
    let texts = look.texts;
    let shown = app.shown_issues();
    let projects = &app.state.projects;
    let all_hidden =
        !projects.is_empty() && projects.keys().all(|it| app.issue_list.wanted.hidden.contains(it));
    let list = if all_hidden {
        let show = Button::new(texts.show_all_projects).kind(Kind::Outline);
        let show = show.build(look, |app: &mut App| app.want_issues(|page| page.hidden.clear()));
        nothing(look, texts.every_project_hidden, "", Some(show.key("show")))
    } else if shown.groups.is_empty() && shown.asking && !projects.is_empty() {
        loading(look, texts.loading_issues)
    } else if shown.groups.is_empty() {
        nothing(look, texts.no_trackers, texts.no_trackers_why, None)
    } else {
        let wide = room.min(WIDEST) - 2.0 * side(room);
        let old = shown.stale.map(|it| {
            let said = texts.stale_issues.replacen("{}", &reason::said(it, texts), 1);
            let retry = Button::new(texts.retry).kind(Kind::Outline).size(Size::Xs);
            let retry = retry.enabled(!app.issue_list.refreshing).build(look, App::refresh_issues);
            stale(said, retry.key("retry"), look)
        });
        let several = shown.groups.len() > 1;
        let groups = shown.groups.iter().map(|it| group(app, it, several, wide, look));
        col().key("groups").w_full().gap(24.0).children(old).children(groups)
    };
    let body = col()
        .key("middle")
        .w_full()
        .max_w(WIDEST)
        .px(side(room))
        .pt(16.0)
        .pb(48.0)
        .gap(20.0)
        .child(tools(app, look, room, &shown, layer))
        .child(list);
    views::dialog::<super::Wanted>(app, look, layer);
    crate::issue_page::dialog(app, look, layer);
    let page = col().key("issues-page").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    Some(page.child(row().key("center").w_full().justify_center().child(body)))
}

fn tools(app: &App, look: &Look, room: f32, shown: &Shown, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let list = &app.issue_list;
    let busy = !list.wanted.words.is_empty() && (list.due.is_some() || shown.asking);
    let search = Search {
        words: &list.search,
        key: SEARCH,
        label: texts.search_issues,
        example: texts.search_issues,
        busy,
        edit: |app| &mut app.issue_list.search,
        typed: App::typed_issues,
        ask: App::look_at_issues,
    };
    let busy = list.refreshing;
    let again = Button::sign(&icons::REFRESH, texts.refresh_issues).kind(Kind::GhostMuted).size(Size::Sm);
    let again = again.enabled(!busy).build(look, App::refresh_issues).key("again");
    let again = if busy { again.looping(LoopSpec::rotation(1.0)) } else { again };
    let new = Button::sign(&icons::PLUS, texts.issue_new).kind(Kind::GhostMuted).size(Size::Sm);
    let new = (!app.issue_targets().is_empty()).then(|| new.build(look, App::write_issue).key("new"));
    let parts = [Part::Everyone, Part::Assigned, Part::Authored, Part::Mentioned];
    let names =
        [texts.filter_all, texts.issues_tab_assigned, texts.pulls_authored, texts.issues_tab_mentioned];
    let at = parts.iter().position(|it| *it == list.wanted.part);
    let tabs = Segments::new("issues-part", texts.filter_part, &names, at).quiet();
    let tabs = tabs.build(look, move |app: &mut App, at, _: &mut Tx| {
        app.want_issues(|page| page.part = parts[at]);
    });
    let signs = [
        filters::sort(app, look, layer),
        filters::menu(app, look, layer),
        views::menu::<super::Wanted>(app, look, layer),
    ];
    let signs = signs.into_iter().chain(filters::host(app, look, layer)).chain([again]).chain(new);
    bar(tabs, search.build(look), signs.collect(), room.min(WIDEST) - 2.0 * side(room))
}

fn nothing(look: &Look, title: &str, why: &str, button: Option<El>) -> El {
    crucible_kit::empty(look, &icons::CIRCLE_DOT, title, why, button)
}

fn group(app: &App, group: &Group, several: bool, wide: f32, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let keeper = &group.keeper;
    let known = !keeper.name.is_empty();
    let host = if known && keeper.name.to_lowercase() != keeper.host {
        format!("· {} ", keeper.host)
    } else {
        String::new()
    };
    let name = if known { &keeper.name } else { texts.unknown_tracker };
    let count = (texts.projects_count)(group.projects.len());
    let heading = row()
        .key("heading")
        .w_full()
        .h(28.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .role("heading")
        .child(icon(keeper.sign(), 14.0).color(t.muted_foreground).a11y_hidden())
        .child(text(name.to_owned()).key("name").font(font::SMALL_MEDIUM).color(t.muted_foreground))
        .child(
            text(format!("{host}· {count}"))
                .key("where")
                .font(font::SMALL)
                .color(t.muted_foreground)
                .truncate()
                .shrink(),
        );
    let failed = group.failed.iter().map(|(project, failure)| {
        let name = app.state.projects.get(project).map_or("", |it| it.name.as_str());
        let said = format!("{name}: {}", reason::said(failure, texts));
        let said = text(said).font(font::SMALL).color(t.destructive_foreground).wrap();
        row().key(format!("failed-{project}")).w_full().px(12.0).child(said.shrink())
    });
    let failed: Vec<El> = failed.collect();
    let none = (group.entries.is_empty() && failed.is_empty()).then(|| {
        let words = !app.issue_list.wanted.words.trim().is_empty();
        let said = if words { texts.no_issue_matches } else { texts.no_issues_filtered };
        row().key("none").w_full().px(12.0).child(text(said).font(font::UI).color(t.muted_foreground))
    });
    let mut scopes: Vec<_> = group.entries.iter().map(|it| rows::scope(it).to_lowercase()).collect();
    scopes.sort();
    scopes.dedup();
    let shows = (scopes.len() > 1, several.then_some(keeper));
    let lines = (!group.entries.is_empty()).then(|| rows::lines(app, &group.entries, shows, wide, look));
    let can_grow = group
        .more
        .iter()
        .any(|it| STEP.saturating_mul(app.issue_list.more.get(it).copied().unwrap_or(0) + 1) < MOST);
    let more = (!group.more.is_empty()).then(|| {
        if !can_grow {
            let said = text(texts.narrow_search).font(font::SMALL).color(t.muted_foreground);
            return row().key("narrow").px(12.0).child(said);
        }
        let (projects, busy) = (group.more.clone(), app.is_loading_more(&group.more));
        let more = Button::new(if busy { texts.loading } else { texts.load_more });
        let more = more.kind(Kind::GhostMuted).size(Size::Sm).enabled(!busy);
        let more = more.build(look, move |app: &mut App| app.more_issues(&projects)).key("more");
        row().w_full().child(more)
    });
    col()
        .key(format!("at-{}", keeper.host))
        .w_full()
        .gap(4.0)
        .child(heading)
        .children(failed)
        .children(none)
        .children(lines)
        .children(more)
}
