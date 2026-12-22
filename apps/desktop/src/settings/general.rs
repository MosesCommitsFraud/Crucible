//! What tells the user something, how the list of the threads is sorted, what is asked before it happens, and the
//! language.

use crucible_kit::Look;
use rune::El;

use super::{LANGUAGES, Settings, group, pick, setting};
use crate::app::App;
use crate::notices;

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now) = (look.texts, app.settings);
    let language = pick(
        app,
        look,
        layer,
        "language",
        (texts.any_language, Some(texts.language_detail)),
        (&[texts.system_default, texts.german, texts.english], Some(now.language as usize), 0),
        |app, at, _| app.settings.language = LANGUAGES[at.min(LANGUAGES.len() - 1)],
    );
    vec![
        group(look, "wanted", Some(texts.notices), notices::rows(app, look)),
        group(look, "list", Some(texts.sidebar), super::sidebar::rows(app, look, layer)),
        group(look, "speech", Some(texts.display), vec![language]),
    ]
}

/// What threads do by themselves.
pub fn threads(app: &App, look: &Look) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let switch = [texts.off, texts.on];
    vec![group(
        look,
        "behaviour",
        Some(texts.behaviour),
        vec![
            setting(
                look,
                "switch-on-limit",
                texts.switch_on_limit,
                Some(texts.switch_on_limit_detail),
                &switch,
                (Some(now.switch_on_limit.into()), Some(usual.switch_on_limit.into())),
                |app, at, _| app.settings.switch_on_limit = at == 1,
            ),
            setting(
                look,
                "suggests",
                texts.next_step,
                Some(texts.next_step_detail),
                &switch,
                (Some(now.suggests.into()), Some(usual.suggests.into())),
                |app, at, _| app.settings.suggests = at == 1,
            ),
        ],
    )]
}
