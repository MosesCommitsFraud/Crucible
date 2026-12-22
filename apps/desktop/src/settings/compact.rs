//! When conversations are summed up that nothing happened in for a while.

use crucible_kit::Look;
use crucible_proto::{Idle, Terms};
use rune::El;

use super::lines::{List, held, line_with, put_back};
use crate::app::App;

pub fn row_of(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let now = app.state.terms.idle;
    let set = |app: &App, idle| app.set_terms(Terms { idle, ..app.state.terms });
    let list = List {
        key: "compact-idle".into(),
        name: texts.compact_idle,
        choices: &[texts.compact_returning, texts.compact_expiring, texts.compact_never],
        chosen: Idle::ALL.iter().position(|it| *it == now),
        wide: 224.0,
        picture: None,
    };
    let list = list.build(app, look, layer, move |app, at, _| set(app, Idle::ALL[at]));
    let reset = (now != Idle::default()).then(|| put_back(look, move |app, _| set(app, Idle::default())));
    line_with(look, texts.compact_idle, Some(texts.compact_idle_detail), reset)
        .key("compact-idle")
        .child(held(look, list))
}
