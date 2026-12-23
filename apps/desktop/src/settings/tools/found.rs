//! The servers that the agents load from their own settings.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{McpFound, McpSource};
use rune::{El, LiveRegion, Tx, row};

use super::super::line;
use super::super::lines::{List, card, headed, held};
use super::{head, quiet, server};
use crate::app::App;
use crate::mcp::is_set_up;
use crate::usage::known_name;
use crate::{emblem, reason};

/// Which agents these are, each one once.
fn agents<'a>(from: impl IntoIterator<Item = &'a McpSource>) -> Vec<&'a str> {
    let mut all: Vec<&str> = Vec::new();
    for it in from {
        if !all.contains(&it.agent.as_str()) {
            all.push(&it.agent);
        }
    }
    all
}

pub fn group(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let (rows, filter) = match &app.set_up.found {
        None => {
            let reading = line(look, texts.mcp_reading, None).key("reading").live_region(LiveRegion::Polite);
            (vec![reading], None)
        }
        Some(Err(failure)) => {
            let again = Button::new(texts.try_again)
                .kind(Kind::Outline)
                .size(Size::Sm)
                .build(look, App::find_mcp)
                .key("again");
            let said = reason::said(failure, texts);
            (vec![line(look, texts.mcp_unread, Some(&said)).key("unread").child(again)], None)
        }
        Some(Ok(found)) if found.is_empty() && unread(app, found, look).is_empty() => {
            (vec![line(look, texts.mcp_none_found, Some(texts.mcp_none_found_detail)).key("none")], None)
        }
        Some(Ok(found)) => listed(app, found, look, layer),
    };
    headed("found", head(look, texts.mcp_found, texts.mcp_found_detail, filter), card(look, rows))
}

fn listed(app: &App, found: &[McpFound], look: &Look, layer: &mut Vec<El>) -> (Vec<El>, Option<El>) {
    let texts = look.texts;
    let own = app.set_up.list.as_deref().unwrap_or_default();
    let agents = agents(found.iter().flat_map(|it| &it.from));
    let from = app.set_up.from.as_deref().filter(|it| agents.contains(it));
    let filter = (agents.len() > 1).then(|| {
        let names: Vec<&str> = agents.iter().map(|it| known_name(it).unwrap_or(it)).collect();
        let choices: Vec<&str> = std::iter::once(texts.mcp_all_agents).chain(names).collect();
        let chosen = from.and_then(|from| agents.iter().position(|it| *it == from)).map_or(0, |it| it + 1);
        let ids: Vec<String> = agents.iter().map(|it| (*it).to_owned()).collect();
        List {
            key: "mcp-from".into(),
            name: texts.mcp_show_from,
            choices: &choices,
            chosen: Some(chosen),
            wide: 160.0,
            picture: None,
        }
        .build(app, look, layer, move |app: &mut App, at, _: &mut Tx| {
            app.set_up.from = at.checked_sub(1).and_then(|it| ids.get(it).cloned());
        })
    });
    let mut shown: Vec<(usize, &McpFound)> = found.iter().enumerate().collect();
    shown.retain(|(_, it)| from.is_none_or(|from| it.from.iter().any(|it| it.agent == from)));
    // What can still be taken over comes first.
    shown.sort_by_key(|(_, it)| is_set_up(&it.setup, own));
    let rows = shown.into_iter().map(|(at, it)| one(app, at, it, is_set_up(&it.setup, own), look));
    let gone = if from.is_none() { unread(app, found, look) } else { Vec::new() };
    (rows.chain(gone).collect(), filter)
}

/// Those that no agent gets and that stand in no file Crucible reads, such as those of a plugin.
fn unread(app: &App, found: &[McpFound], look: &Look) -> Vec<El> {
    let barred = app.set_up.troubles.barred.iter().filter(|it| app.is_barred(it));
    let gone = barred.filter(|name| !found.iter().any(|it| it.setup.name == **name));
    let one = |name: &String| {
        let row = line(look, name, Some(look.texts.server_barred)).key(format!("barred-{name}"));
        row.child(back(name, look))
    };
    gone.map(one).collect()
}

/// Lets the agents load it again.
fn back(name: &str, look: &Look) -> El {
    let (texts, name) = (look.texts, name.to_owned());
    let button = Button::new(texts.server_back)
        .said(&texts.server_back_named.replacen("{}", &name, 1))
        .kind(Kind::Outline)
        .size(Size::Sm)
        .build(look, move |app: &mut App| app.bar_server(&name, false));
    held(look, button.key("back"))
}

fn one(app: &App, at: usize, found: &McpFound, added: bool, look: &Look) -> El {
    let texts = look.texts;
    let place = |it: &McpSource| {
        let name = known_name(&it.agent).unwrap_or(&it.agent);
        it.project.as_ref().map_or_else(|| name.to_owned(), |project| format!("{name} · {project}"))
    };
    let places: Vec<String> = found.from.iter().map(place).collect();
    let barred = app.is_barred(&found.setup.name);
    let said = match () {
        () if barred => texts.server_barred_from,
        () if added => texts.mcp_there,
        () if found.unsupported => texts.mcp_sse,
        () => texts.mcp_from,
    };
    let signs = agents(&found.from).into_iter().map(|it| emblem::agent(it, look, 14.0));
    let signs = row().key("signs").h(16.0).gap(4.0).center_y().children(signs).a11y_hidden();
    let said = quiet(look, said.replacen("{}", &places.join(", "), 1)).grow(1.0).w(0.0);
    let note = row().w_full().gap(6.0).items_start().child(signs).child(said);
    let act = (!added && !found.unsupported && !barred).then(|| {
        let server = found.clone();
        Button::new(texts.mcp_take)
            .said(&texts.mcp_take_named.replacen("{}", &found.setup.name, 1))
            .kind(Kind::Outline)
            .size(Size::Sm)
            .enabled(app.set_up.list.is_some())
            .build(look, move |app: &mut App| app.import_mcp(&server))
            .key("take")
    });
    let back = barred.then(|| back(&found.setup.name, look));
    server(look, &found.setup, Some(note)).key(format!("found-{at}")).children(act).children(back)
}
