//! When conversations are summed up that nothing happened in for a while.

use crucible_kit::Look;
use crucible_proto::{Account, AccountSetup, Idle, Terms};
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

/// The same for one account alone.
pub fn own_row(app: &App, account: &Account, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let now = account.setup.as_deref().and_then(|it| it.idle);
    let list = List {
        key: "own-idle".into(),
        name: texts.compact_idle,
        choices: &[
            texts.compact_inherits,
            texts.compact_returning,
            texts.compact_expiring,
            texts.compact_never,
        ],
        chosen: Some(now.and_then(|now| Idle::ALL.iter().position(|it| *it == now)).map_or(0, |it| it + 1)),
        wide: 224.0,
        picture: None,
    };
    let id = account.id.clone();
    let list = list.build(app, look, layer, move |app, at, _| {
        let idle = at.checked_sub(1).map(|it| Idle::ALL[it]);
        let known = app.accounts.iter().find(|it| it.id == id).and_then(|it| it.setup.as_deref()).cloned();
        app.set_up_account(&id, AccountSetup { idle, ..known.unwrap_or_default() });
    });
    line_with(look, texts.compact_idle, Some(texts.compact_own_detail), None)
        .key("own-idle")
        .child(held(look, list))
}
