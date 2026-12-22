//! The dialog for it. Its looks are those of T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size, ground, working};
use crucible_proto::{HostKind, ProjectId, Pull, PullState};
use crucible_theme::{font, icons, size};
use rune::{Color, El, KeyEvent, LiveRegion, Tx, col, icon, row, text};
use rune_kit::TextInput;

use super::{Checkout, FIELD, Known};
use crate::app::App;
use crate::issue_list::keeper::Keeper;
use crate::pull::tone;
use crate::sheet::Sheet;

const WIDTH: f32 = 576.0;

/// Who keeps the pull requests of a project.
fn keeper(app: &App, project: ProjectId) -> Option<Keeper> {
    let home = app.repositories.get(&project)?.as_ref()?.home.as_deref()?;
    Keeper::of(None, Some(home))
}

/// Its sign, or that of a pull request.
pub fn sign(app: &App, project: Option<ProjectId>, side: f32, ink: Color) -> El {
    let name = project.and_then(|it| keeper(app, it)).map(|it| it.name);
    let kind = HostKind::ALL.into_iter().find(|it| Some(it.name()) == name.as_deref());
    match kind {
        Some(kind) => crate::publish::view::sign(kind, side, ink),
        None => icon(&icons::GIT_PULL_REQUEST, side).color(ink).a11y_hidden(),
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(open) = &app.checkout else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let field = TextInput::new(&open.field)
        .label(texts.pull_request)
        .placeholder(texts.checkout_hint)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.checkout {
            Some(it) => &mut it.field,
            None => &mut app.list.search,
        })
        .on_change(|app: &mut App, _| app.named_anew())
        .on_submit(|app: &mut App, _| app.check_out(true))
        .build(&look.theme.kit)
        .key(FIELD)
        .w_full()
        .h(32.0)
        .fill(ground(look))
        .border(1.0, t.input);
    let label = text(texts.pull_request).key("label").font(font::SMALL_MEDIUM).color(t.foreground);
    let known = open.known(texts);
    let waits = matches!(known, Known::Waits) && open.failed.is_none();
    let resolves = waits.then(|| {
        row()
            .key("resolves")
            .gap(8.0)
            .center_y()
            .role("status")
            .child(working(look, t.muted_foreground))
            .child(text(texts.checkout_resolves).font(font::SMALL).color(t.muted_foreground))
    });
    let problem = open.problem(texts).map(|it| {
        let said = text(it).key("problem").font(font::SMALL).color(t.destructive_foreground);
        said.wrap().wrap_anywhere().role("alert").live_region(LiveRegion::Polite)
    });
    let body = col()
        .w_full()
        .gap(16.0)
        .child(col().key("named").w_full().gap(6.0).child(label).child(field))
        .children(match known {
            Known::There(pull) => Some(found(pull, look)),
            _ => None,
        })
        .children(resolves)
        .children(problem);
    let name = keeper(app, open.project).map_or_else(|| "Git".to_owned(), |it| it.name);
    let why = texts.checkout_why.replacen("{}", &name, 1);
    let buttons = buttons(open, look);
    let sheet = Sheet {
        key: "checkout",
        title: texts.checkout_pull,
        why: &why,
        width: WIDTH,
        body: Some(body),
        buttons,
        back: App::drop_checkout,
    };
    let sign = sign(app, Some(open.project), size::ICON, t.foreground);
    sheet.fill_signed(sign, |_: &mut App, _: &KeyEvent, _: &mut Tx| false, look, layer);
}

fn buttons(open: &Checkout, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let ready = open.doing.is_none() && matches!(open.known(texts), Known::There(_));
    let words = |apart: bool, usual, busy| if open.doing == Some(apart) { busy } else { usual };
    let button = |said, kind, on| Button::new(said).kind(kind).size(Size::Sm).enabled(on);
    let here = words(false, texts.on_this_machine, texts.checkout_here_begins);
    let tree = words(true, texts.checkout_tree, texts.checkout_tree_begins);
    vec![
        button(texts.cancel, Kind::Outline, open.doing.is_none())
            .build(look, App::drop_checkout)
            .key("cancel"),
        button(here, Kind::Outline, ready).build(look, |app: &mut App| app.check_out(false)).key("here"),
        button(tree, Kind::Main, ready).build(look, |app: &mut App| app.check_out(true)).key("tree"),
    ]
}

/// The pull request that was found.
fn found(pull: &Pull, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    // One that was closed is not to look as if something failed.
    let (said, ink) = match pull.state {
        PullState::Open => (texts.pull_is_open, tone(PullState::Open, look)),
        PullState::Draft => (texts.pull_draft, tone(PullState::Draft, look)),
        PullState::Merged => (texts.pulls_merged, tone(PullState::Merged, look)),
        PullState::Closed => (texts.pull_is_closed, tone(PullState::Draft, look)),
    };
    let way = texts.checkout_way.replacen("{}", &pull.number.to_string(), 1);
    let way = way.replacen("{}", &pull.branch, 1).replacen("{}", &pull.base, 1);
    let title = text(pull.title.clone()).key("title").font(font::UI_MEDIUM).color(t.foreground);
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .child(title.truncate())
        .child(text(way).key("way").font(font::SMALL).color(t.muted_foreground).truncate());
    row()
        .key("found")
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .items_start()
        .radius(size::CARD_RADIUS)
        .border(1.0, t.border.alpha(t.border.a * 0.7))
        .fill(t.muted.alpha(t.muted.a * 0.24))
        .child(words)
        .child(text(said).key("state").font(font::SMALL).color(ink))
}
