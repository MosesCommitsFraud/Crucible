//! The servers that need the user: those that want a sign-in and those that did not start.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::McpTrouble;
use crucible_theme::{font, icons};
use rune::{El, Tx, col, el, row, text};

use super::super::lines::{card, headed, held};
use super::head;
use crate::app::App;
use crate::confirm::Confirm;
use crate::mcp::Which;
use crate::usage::known_name;

pub fn group(app: &App, look: &Look) -> Option<El> {
    let rows: Vec<El> = app.mcp_troubles().enumerate().map(|(at, it)| one(app, at, it, look)).collect();
    if rows.is_empty() {
        return None;
    }
    let head = head(look, look.texts.mcp_troubles, None, None);
    Some(headed("troubles", head, card(look, rows)))
}

fn one(app: &App, at: usize, it: &McpTrouble, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let dot = el().size(8.0, 8.0).radius(4.0).fill(t.warning).a11y_hidden();
    let name = text(it.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate();
    let small = |words: &str| text(words.to_owned()).font(font::SMALL).color(t.muted_foreground);
    let project = it.project.and_then(|it| app.state.projects.get(&it));
    let project = project.map(|it| small(&it.name).key("project").truncate());
    let named = row().key("named").w_full().gap(8.0).center_y();
    let named = named.child(dot).child(name.shrink()).children(project);

    let account = app.accounts.iter().find(|known| known.id == it.account);
    let agent = account.map_or(it.account.as_str(), |it| known_name(&it.provider).unwrap_or(&it.name));
    let said = if it.signs_in { texts.server_wants_you } else { texts.server_did_not_start };
    let said = small(&said.replacen("{}", agent, 1)).key("said").wrap();
    let thread = it.thread;
    let open = (it.signs_in && app.state.threads.contains_key(&thread)).then(|| {
        Button::new(texts.open_thread)
            .kind(Kind::Link)
            .size(Size::Xs)
            .build(look, move |app: &mut App| app.open(thread))
            .key("open")
    });
    let said = row().key("detail").w_full().gap(8.0).center_y().child(said.shrink()).children(open);
    let why = it.problem.as_deref().filter(|_| !it.signs_in);
    let why = why.map(|it| small(it).key("why").wrap().wrap_anywhere().max_lines(3));
    let about = col().key("about").grow(1.0).w(0.0).gap(4.0).child(named).child(said).children(why);

    let signs_in = it.signs_in.then(|| {
        let (name, project, account) = (it.name.clone(), it.project, it.account.clone());
        Button::new(texts.sign_in)
            .said(&format!("{}: {}", texts.sign_in, it.name))
            .kind(Kind::Outline)
            .size(Size::Sm)
            .build(look, move |app: &mut App| app.sign_in_as(&name, project, &account))
            .key("sign-in")
    });
    let own = own(app, it);
    let remove = (own.is_some() || it.can_go).then(|| {
        let name = it.name.clone();
        let remove = Button::new(texts.remove)
            .said(&format!("{}: {name}", texts.remove))
            .kind(Kind::Outline)
            .size(Size::Sm)
            .glyph(&icons::TRASH_2)
            .build(look, move |app: &mut App, _: &mut Tx| match &own {
                Some(it) => app.set_up.removing = Some(it.clone()),
                None => app.set_up.troubles.asked = Some(name.clone()),
            });
        held(look, remove.key("remove"))
    });
    let act = row().key("act").gap(8.0).center_y().children(signs_in).children(remove);
    row().key(format!("trouble-{at}")).w_full().px(16.0).py(12.0).gap(20.0).center_y().child(about).child(act)
}

/// The one set up in Crucible that it is, a project's own before those for everywhere.
fn own(app: &App, it: &McpTrouble) -> Option<Which> {
    let mut places = [it.project, None].into_iter();
    places.find_map(|project| {
        let mut all = app.set_up.list.iter().flatten();
        all.find(|own| own.name == it.name && own.project == project && !own.off)
            .map(|it| (it.name.clone(), it.project))
    })
}

pub fn question(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let Some(name) = &app.set_up.troubles.asked else { return };
    Confirm {
        key: "bar-server",
        title: &texts.mcp_remove.replacen("{}", name, 1),
        why: texts.server_bar_why,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| app.set_up.troubles.asked = None),
        act: Some((texts.remove, |app: &mut App| {
            if let Some(name) = app.set_up.troubles.asked.take() {
                app.bar_server(&name, true);
            }
        })),
        harmless: false,
    }
    .show(look, layer);
}
