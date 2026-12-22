//! Where a project is, on this computer and on others, and with which projects each of these places is one.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::Project;
use crucible_theme::font;
use rune::{El, row, text};

use super::line;
use super::lines::List;
use crate::alike::Rule;
use crate::app::App;
use crate::others::Thing;

/// How wide the field is.
const FIELD: f32 = 288.0;

fn named(rule: Rule, look: &Look) -> &'static str {
    match rule {
        Rule::Repository => look.texts.by_repository,
        Rule::Path => look.texts.by_repository_path,
        Rule::Apart => look.texts.keep_separate,
    }
}

pub fn rows(app: &App, project: &Project, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let about = text(texts.checkouts_about).font(font::SMALL).color(t.muted_foreground).wrap();
    let about = row().key("about").w_full().px(16.0).py(10.0).child(about);
    let all = app.alike(project.id);
    let several = all.len() > 1;
    let places = all.into_iter().map(|it| {
        let id = it.id;
        let name = app.name_of(&app.home_of(Thing::Project(id)));
        let usual = texts.rule_default.replacen("{}", named(app.usual_rule(), look), 1);
        let rule = app.own_rule(id);
        let label = texts.grouping_rule.replacen("{path}", &it.root, 1).replacen("{environment}", &name, 1);
        let [one, path, apart] = Rule::ALL.map(|it| named(it, look));
        // The field says what the default is, the list only that it is taken.
        let first = if rule.is_none() { usual.as_str() } else { texts.rule_usual };
        let list = List {
            key: format!("rule-{id}").into(),
            name: &label,
            choices: &[first, one, path, apart],
            chosen: Some(rule.map_or(0, |rule| 1 + Rule::ALL.iter().position(|it| *it == rule).unwrap_or(0))),
            wide: FIELD,
            picture: None,
        };
        let list = list.build(app, look, layer, move |app, at, _| {
            let rule = at.checked_sub(1).and_then(|it| Rule::ALL.get(it)).copied();
            app.choose_rule(id, rule);
        });
        // A single one is removed at the end of the page.
        let remove = several.then(|| {
            let empty = app.is_empty(id);
            let button = Button::new(texts.remove).kind(Kind::Outline).size(Size::Sm).enabled(empty);
            let button = if empty { button } else { button.help(texts.remove_project_used) };
            let label = texts.remove_checkout_at.replacen("{}", &it.root, 1);
            button.said(&label).build(look, move |app: &mut App| app.remove_project(id)).key("remove")
        });
        let acts = row().key("acts").gap(8.0).center_y().child(list).children(remove);
        line(look, &name, Some(&it.root)).key(id.to_string()).child(acts)
    });
    let places: Vec<_> = places.collect();
    std::iter::once(about).chain(places).collect()
}
