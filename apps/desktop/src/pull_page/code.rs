//! What a pull request changes, all of it or one of its commits.

use crucible_diff::Access;
use crucible_kit::{Button, Kind, Look, Size, Tone, alert, alert_button};
use crucible_proto::Pull;
use crucible_theme::icons;
use rune::{El, Tx, col, icon, row};
use rune_kit::{Menu, MenuItem};

use super::{SIDE, actions, inline, small};
use crate::app::App;
use crate::overview;
use crate::reason;
use crate::views::GAP;

pub(super) const FILES: Access<App> = Access {
    read: |app| &app.pulls.files,
    write: |app| &mut app.pulls.files,
    choose: |_, _| {},
    refresh: |_| {},
    ignore_space: App::hide_pull_space,
    shared: |_| false,
    can_discard: |_| false,
    discard: |_, _, _| {},
    open_file: |_, _, _, _| {},
    send: App::pull_comments_to_agent,
    quote: |_, _, _, _| {},
    can_quote: |_| false,
    thread: false,
    file_history: None,
    start: Some(scope),
    scopes: None,
    can_comment: true,
    piece: None,
    talk: Some(inline::talk),
    ticked: Some(App::tick_pull_file),
    typed: Some(App::completing_key),
    above: Some(inline::elsewhere),
    fetch: Some(App::fetch_pull_file),
};

/// A comment stands on a line of the whole, so none are written here.
const COMMIT: Access<App> = Access {
    read: |app| &app.pulls.commit_files,
    write: |app| &mut app.pulls.commit_files,
    can_comment: false,
    ticked: None,
    ..FILES
};

pub fn code(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let access = if app.pulls.commit.is_some() { COMMIT } else { FILES };
    let body = match &app.pulls.files_failed {
        Some(failure) => {
            let t = &look.theme.t;
            let retry = Button::new(look.texts.retry).kind(Kind::Ghost).size(Size::Xs);
            let retry = retry.build(look, App::read_pull_files_again).key("retry");
            let said = small(reason::said(failure, look.texts), t.destructive).wrap().shrink();
            let bar = row().key("bar").w_full().h(40.0).px(SIDE).center_y();
            let bar =
                bar.border_sides([0.0, 0.0, 1.0, 0.0], super::line(look)).child(scope(app, look, layer));
            let said =
                row().key("failed").w_full().px(SIDE).py(12.0).gap(8.0).center_y().child(said).child(retry);
            col().w_full().h_full().child(bar).child(said)
        }
        None => crucible_diff::review(app, look, access, layer),
    };
    col().key("code").w_full().grow(1.0).min_h(0.0).child(body.grow(1.0).min_h(0.0))
}

/// Which of its changes are shown, with the menu to choose others.
fn scope(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let known = app.pulls.known().filter(|it| it.can.commits);
    let commits = known.map(|it| it.commits.as_slice()).unwrap_or_default();
    let chosen = app.pulls.commit.as_deref();
    let commit = chosen.and_then(|id| commits.iter().find(|it| it.id == id));
    let name = commit.map_or(texts.all_commits, |it| it.title.as_str());
    let state = &app.pulls.menus[actions::SCOPES];
    let face = Button::new(name)
        .said(texts.diff_scope)
        .kind(Kind::Secondary)
        .size(Size::Xs)
        .after(&icons::CHEVRON_DOWN)
        .on(state.is_open())
        .face(look)
        .max_w(200.0);
    let menu = Menu::new("pull-scope")
        .label(texts.diff_scope)
        .trigger(face)
        .gutter(GAP)
        .max_width(420.0)
        .open_state(state, |app: &mut App| &mut app.pulls.menus[actions::SCOPES])
        .item(
            MenuItem::new(texts.all_commits)
                .key("all")
                .radio(chosen.is_none())
                .on_select(|app: &mut App| app.show_pull_commit(None)),
        );
    let menu = commits.iter().rev().fold(menu, |menu, it| {
        let id = it.id.clone();
        let short: String = id.chars().take(7).collect();
        let below = format!("{short} · {}", overview::ago(it.at, app.now, texts));
        menu.item(
            MenuItem::new(it.title.clone())
                .key(it.id.clone())
                .description(below)
                .radio(chosen == Some(it.id.as_str()))
                .on_select(move |app: &mut App| app.show_pull_commit(Some(id.clone()))),
        )
    });
    let menu = menu.build(&look.theme.kit, layer);
    let muted = look.theme.t.muted_foreground;
    let quiet = chosen.is_some().then(|| {
        icon(&icons::MESSAGE_SQUARE_OFF, 14.0)
            .key("quiet")
            .color(muted)
            .label(texts.commit_no_comments)
            .help(texts.commit_no_comments)
    });
    row().key("scope").min_w(0.0).shrink().gap(8.0).center_y().child(menu).children(quiet)
}

/// Says that there are newer commits than those looked at. A review and a merge are of the latter.
pub fn moved(app: &App, pull: &Pull, look: &Look) -> Option<El> {
    let seen = app.pulls.seen.as_ref().filter(|it| !it.is_empty() && **it != pull.head)?;
    let short: String = seen.chars().take(7).collect();
    let said = look.texts.new_commits.replacen("{}", &short, 1);
    let load = alert_button(look.texts.load_commits)
        .build(look, |app: &mut App, _: &mut Tx| app.look_at_pull_files());
    let alert = alert(look, Tone::Warning, &icons::TRIANGLE_ALERT, "", &said, [load.key("load")]);
    Some(col().key("moved").w_full().px(SIDE).pb(8.0).child(alert))
}
