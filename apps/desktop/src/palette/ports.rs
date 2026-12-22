//! The ports of other computers that are reached from this one, and more of them. A number that is typed is one as well.

use std::sync::Arc;

use crucible_kit::Texts;
use crucible_theme::icons;

use super::View;
use super::items::{Group, Item};
use crate::app::App;
use crate::forwards::Then;
use crate::others::Reach;

/// The command that opens them, as long as there is another computer.
pub fn command(app: &App, texts: &Texts) -> Option<Item> {
    let any = !app.forwards.all.is_empty() || app.others.all.iter().any(|it| it.reach == Reach::Connected);
    let item = Item::opens("ports", &icons::CABLE, texts.ports, View::Ports);
    any.then(|| item.also(&["forward port", "port forwarding", "tunnel", texts.port_new]))
}

pub fn groups(app: &App, texts: &Texts) -> Vec<Group> {
    let typed = app.palette.as_ref().map_or("", |it| it.search.text.trim());
    let mut begin = beginnings(app, typed, texts);
    if begin.is_empty() && typed.is_empty() {
        begin.push(Item::act("port-hint", &icons::CABLE, texts.port_type, |_, _, _| {}).off(true));
    }
    let known = forwarded(app, texts).into_iter().filter(|it| fits(it, typed)).collect();
    vec![
        Group { name: texts.ports_there.into(), items: known },
        Group { name: texts.port_new.into(), items: begin },
    ]
}

fn fits(item: &Item, typed: &str) -> bool {
    let typed = typed.to_lowercase();
    [Some(&item.title), item.about.as_ref()]
        .into_iter()
        .flatten()
        .any(|it| it.to_lowercase().contains(&typed))
}

fn forwarded(app: &App, texts: &Texts) -> Vec<Item> {
    let line = |it: &crate::forwards::Forwarded| {
        let name = app.name_of(&Some(it.of.clone()));
        let about = texts.port_of.replace("{port}", &it.far.to_string()).replace("{name}", &name);
        let key = format!("port-{}", it.here);
        Item::opens(key, &icons::CABLE, format!("localhost:{}", it.here), View::Port(it.here)).about(about)
    };
    app.forwards.all.iter().map(line).collect()
}

/// What the open thread serves on another computer, and the number that was typed on each of them.
fn beginnings(app: &App, typed: &str, texts: &Texts) -> Vec<Item> {
    let new = |of: &Arc<str>, port: u16| app.forwards.get(of, port).is_none();
    let begin = |of: &Arc<str>, port: u16, title: String| {
        let to = of.clone();
        Item::act(format!("port-{port}-{of}"), &icons::CABLE, title, move |app, _, _| {
            app.forward(&to, port, Then::Say);
        })
    };
    let mut items = Vec::new();
    if let Some(of) = app.ports_of() {
        let served = app.servers.iter().flat_map(|it| it.ports.iter().map(move |port| (it, *port)));
        for (program, port) in served.filter(|it| new(&of, it.1)) {
            let title = texts.port_forward.replacen("{}", &port.to_string(), 1);
            let name = app.name_of(&Some(of.clone()));
            let about =
                [name, program.name.clone()].into_iter().filter(|it| !it.is_empty()).collect::<Vec<_>>();
            items.push(begin(&of, port, title).about(about.join(" · ")));
        }
        items.retain(|it| fits(it, typed));
    }
    if let Some(port) = typed.parse::<u16>().ok().filter(|it| *it > 0) {
        for other in app.others.all.iter().filter(|it| it.reach == Reach::Connected && new(&it.address, port))
        {
            let title = texts.port_forward_from.replace("{port}", &port.to_string());
            let title = title.replace("{name}", &app.name_of(&Some(other.address.clone())));
            let item = begin(&other.address, port, title);
            if items.iter().all(|it| it.key != item.key) {
                items.push(item);
            }
        }
    }
    items
}

/// What can be done with one of them.
pub fn of_one(app: &App, here: u16, texts: &Texts) -> Vec<Item> {
    let Some(it) = app.forwards.all.iter().find(|it| it.here == here) else { return Vec::new() };
    let (of, far, url) = (it.of.clone(), it.far, format!("http://localhost:{here}/"));
    let copied = url.clone();
    vec![
        Item::act("port-open", &icons::EXTERNAL_LINK, texts.port_open, move |_, _, tx| {
            drop(tx.open_url(&url));
        }),
        Item::act("port-copy", &icons::CLIPBOARD_COPY, texts.port_copy, move |_, _, tx| {
            tx.copy(copied.clone());
        }),
        Item::act("port-end", &icons::SQUARE, texts.port_stop, move |app, _, _| app.forwards.end(&of, far)),
    ]
}
