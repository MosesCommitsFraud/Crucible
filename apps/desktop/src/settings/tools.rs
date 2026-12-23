//! The page about the MCP servers: those that Crucible gives to every agent, and those the agents have by themselves,
//! ready to be taken over. The measures are those of DevBench, see THIRD_PARTY_NOTICES.md.

mod dialog;
mod found;
mod own;
mod signing;
mod troubles;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{McpSetup, McpSign};
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, col, icon, row, spacer, text};
use rune_kit::{ControlSize, Menu, MenuItem, Placement, Switch};

use super::lines::{card, headed, held};
use super::{line, scope};
use crate::app::App;
use crate::confirm::Confirm;
use crate::mcp::{Which, reached};
use crate::reason;

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let mut page = vec![scope::sentence(app, look, layer)];
    page.extend(troubles::group(app, look));
    page.extend([servers(app, look, layer), found::group(app, look, layer)]);
    page.extend(own::switches(app, look));
    page.extend(own::allowed(app, look));
    page
}

pub fn dialogs(app: &App, look: &Look, layer: &mut Vec<El>) {
    dialog::dialog(app, look, layer);
    signing::dialog(app, look, layer);
    troubles::question(app, look, layer);
    let texts = look.texts;
    let Some((name, _)) = &app.set_up.removing else { return };
    Confirm {
        key: "remove-mcp",
        title: &texts.mcp_remove.replacen("{}", name, 1),
        why: texts.mcp_remove_why,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| app.set_up.removing = None),
        act: Some((texts.remove, App::remove_mcp)),
        harmless: false,
    }
    .show(look, layer);
}

/// What a group is about, and what can be done with all of it.
fn head<'a>(look: &Look, title: &str, detail: impl Into<Option<&'a str>>, end: Option<El>) -> El {
    let t = &look.theme.t;
    let title = text(title.to_owned()).key("title").font(font::SECTION).color(t.foreground).role("heading");
    let top = row().key("top").w_full().min_h(28.0).gap(8.0).center_y().child(title).child(spacer());
    let detail = detail
        .into()
        .map(|it| text(it.to_owned()).key("detail").font(font::SMALL).color(t.muted_foreground).wrap());
    col().key("head").w_full().px(16.0).gap(4.0).child(top.children(end)).children(detail)
}

/// A server with how it is reached, and what else there is to say about it.
fn server(look: &Look, server: &McpSetup, note: Option<El>) -> El {
    const DETAIL: TextStyle = TextStyle { line_height: 18.0, ..font::SMALL };
    let t = &look.theme.t;
    let glyph = if server.url.is_some() { &icons::WORLD } else { &icons::PROMPT };
    let sign = icon(glyph, size::ICON).color(t.muted_foreground).a11y_hidden();
    let name = text(server.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate();
    let named = row().key("named").w_full().min_h(20.0).gap(8.0).center_y().child(sign).child(name.shrink());
    let how = text(reached(server)).key("detail").font(DETAIL).color(t.muted_foreground);
    let about = col()
        .key("about")
        .grow(1.0)
        .w(0.0)
        .gap(4.0)
        .child(named)
        .child(how.wrap().wrap_anywhere())
        .children(note.map(|it| it.pt(2.0)));
    row().w_full().px(16.0).py(12.0).gap(20.0).center_y().child(about)
}

fn quiet(look: &Look, said: String) -> El {
    text(said).key("note").font(font::SMALL).color(look.theme.t.muted_foreground).wrap()
}

fn servers(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let add = Button::new(texts.mcp_add)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .glyph(&icons::PLUS)
        .enabled(app.set_up.list.is_some())
        .build(look, App::add_mcp)
        .key("add");
    let scope = app.scope();
    // A project gets its own and those for everywhere, unless it has its own of that name.
    let own = |name: &str| {
        app.set_up
            .list
            .iter()
            .flatten()
            .any(|it| it.name == name && it.project.is_some() && it.project == scope)
    };
    let shown = |it: &&McpSetup| match (scope, it.project) {
        (None, _) => true,
        (Some(_), None) => !own(&it.name),
        (scope, project) => scope == project,
    };
    let mut listed: Vec<&McpSetup> = app.set_up.list.iter().flatten().filter(shown).collect();
    listed.sort_by(|one, other| one.name.cmp(&other.name));
    let mut rows: Vec<El> = listed.iter().map(|it| own_server(app, it, look, layer)).collect();
    if rows.is_empty() {
        rows.push(match app.set_up.list {
            Some(_) => line(look, texts.mcp_none, Some(texts.mcp_none_detail)).key("none"),
            None => line(look, texts.mcp_loading, None).key("loading").live_region(rune::LiveRegion::Polite),
        });
    }
    rows.extend(app.set_up.failed.as_ref().map(|it| {
        let said = text(reason::said(it, texts)).key("said").font(font::SMALL);
        let said = said.color(look.theme.t.destructive_foreground).wrap().role("alert");
        row().key("failed").w_full().px(16.0).py(12.0).child(said)
    }));
    headed("servers", head(look, texts.mcp_servers, texts.mcp_detail, Some(add)), card(look, rows))
}

fn own_server(app: &App, known: &McpSetup, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let which: Which = (known.name.clone(), known.project);
    let project = known.project.and_then(|it| app.state.projects.get(&it));
    let only = project.map(|it| texts.mcp_only_in.replacen("{}", &it.name, 1));
    let off = known.off.then(|| texts.mcp_off.to_owned());
    let away = signing::sign_of(app, known) == Some(McpSign::Unreachable);
    let away = away.then(|| texts.mcp_unreachable.to_owned());
    let note: Vec<String> = off.into_iter().chain(away).chain(only).collect();
    let note = (!note.is_empty()).then(|| quiet(look, note.join(" ")));

    let switched = which.clone();
    let switch = Switch::new(!known.off)
        .key("switch")
        .label(texts.mcp_get.replacen("{}", &known.name, 1))
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle(move |app: &mut App| app.switch_mcp(&switched))
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let more = texts.mcp_more.replacen("{}", &known.name, 1);
    let state = app.set_up.menus.get(&which).cloned().unwrap_or_default();
    let trigger = Button::sign(&icons::DOTS, &more).kind(Kind::Ghost).size(Size::Sm).on(state.is_open());
    let (opened, edited, removed) = (which.clone(), which.clone(), which);
    let key = known.project.map_or_else(|| known.name.clone(), |it| format!("{}-{it}", known.name));
    let menu = Menu::new(format!("mcp-more-{key}"))
        .label(&more)
        .trigger(trigger.face(look))
        .placement(Placement::BottomEnd)
        .open_state(&state, move |app: &mut App| app.set_up.menus.entry(opened.clone()).or_default())
        .item(MenuItem::new(texts.edit).key("edit").on_select(move |app: &mut App| app.edit_mcp(&edited)))
        .item(
            MenuItem::new(texts.remove)
                .key("remove")
                .danger(true)
                .on_select(move |app: &mut App| app.set_up.removing = Some(removed.clone())),
        )
        .build(&look.theme.kit, layer);
    let control = row()
        .key("control")
        .gap(6.0)
        .center_y()
        .children(signing::act(app, known, look))
        .child(switch)
        .child(menu);
    // What is for all projects is changed there. A project can only have its own of the same name.
    let fixed = (app.scope().is_some() && known.project.is_none()).then_some(texts.set_for_all);
    let look = Look { fixed, ..look.clone() };
    server(&look, known, note).key(key).child(held(&look, control))
}
