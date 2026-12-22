//! How changes are shown, and where pull requests open.

use crucible_kit::Look;
use rune::{El, el, row};

use super::lines::Pick;
use super::{Settings, group, setting};
use crate::app::App;

/// How wide the fields are here and on the page about the chat.
pub(super) const FIELD: f32 = 160.0;

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let layout = Pick {
        key: "layout",
        name: texts.diff_layout,
        detail: Some(texts.diff_layout_detail),
        choices: &[texts.diff_stacked, texts.diff_split],
        chosen: Some(app.review.is_split().into()),
        usual: 0,
        wide: FIELD,
        picture: None,
    };
    let layout = layout.build(app, look, layer, |app, at, _| app.split_changes(at == 1));
    let space = setting(
        look,
        "space",
        texts.usual_space,
        Some(texts.usual_space_detail),
        &[texts.off, texts.on],
        (Some(now.hides_space.into()), Some(usual.hides_space.into())),
        |app, at, _| {
            app.settings.hides_space = at == 1;
            app.ignore_space(at == 1);
        },
    );
    let folded = Pick {
        key: "folded",
        name: texts.diff_files,
        detail: Some(texts.diff_files_detail),
        choices: &[texts.expanded, texts.collapsed],
        chosen: Some(now.folds_files.into()),
        usual: usual.folds_files.into(),
        wide: FIELD,
        picture: None,
    };
    let folded = folded.build(app, look, layer, |app, at, _| {
        app.settings.folds_files = at == 1;
        app.review.fold_new(at == 1);
    });
    let dot = |key: &str, ink| el().key(key.to_owned()).size(8.0, 8.0).radius(4.0).fill(ink);
    let (added, removed) = (look.theme.diff_dots.0, look.theme.diff_dots.1);
    // What is new comes second where it is green, and first where it is blue, as in the name.
    let [first, second] = if now.blue_orange { [added, removed] } else { [removed, added] };
    let dots = row().key("dots").gap(4.0).a11y_hidden();
    let colours = Pick {
        key: "colours",
        name: texts.diff_colours,
        detail: Some(texts.diff_colours_detail),
        choices: &[texts.red_green, texts.blue_orange],
        chosen: Some(now.blue_orange.into()),
        usual: usual.blue_orange.into(),
        wide: FIELD,
        picture: Some(dots.child(dot("first", first)).child(dot("second", second))),
    };
    let colours = colours.build(app, look, layer, |app, at, _| app.settings.blue_orange = at == 1);
    let eager = setting(
        look,
        "eager",
        texts.eager_changes,
        Some(texts.eager_changes_detail),
        &[texts.off, texts.on],
        (Some(now.opens_changes.into()), Some(usual.opens_changes.into())),
        |app, at, _| app.open_changes_eagerly(at == 1),
    );
    let links = setting(
        look,
        "links",
        texts.pull_links,
        Some(texts.pull_links_detail),
        &[texts.off, texts.on],
        (Some(now.opens_pulls.into()), Some(usual.opens_pulls.into())),
        |app, at, _| app.settings.opens_pulls = at == 1,
    );
    vec![
        group(look, "diffs", Some(texts.diffs), vec![layout, space, folded, colours, eager]),
        group(look, "pulls", Some(texts.pull_requests), vec![links]),
    ]
}
