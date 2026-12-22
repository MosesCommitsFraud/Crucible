//! What tells the user something, how the list of the threads is sorted, what is asked before it happens, and the
//! language and the clock.

use crucible_kit::Look;
use rune::El;

use super::{HOURS, LANGUAGES, Pick, Settings, group, setting};
use crate::app::App;
use crate::quitting::{self, QUITS};
use crate::{notices, sure};

/// How wide the field of a short choice is.
const NARROW: f32 = 160.0;

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let language = Pick {
        key: "language",
        name: texts.any_language,
        detail: Some(texts.language_detail),
        choices: &[texts.system_default, texts.german, texts.english],
        chosen: Some(now.language as usize),
        usual: 0,
        wide: NARROW,
        picture: None,
    };
    let language = language.build(app, look, layer, |app, at, _| {
        app.settings.language = LANGUAGES[at.min(LANGUAGES.len() - 1)];
    });
    let hours = Pick {
        key: "hours",
        name: texts.time_format,
        detail: Some(texts.time_format_detail),
        choices: &[texts.system_default, texts.twelve_hours, texts.whole_day],
        chosen: Some(now.hours as usize),
        usual: 0,
        wide: NARROW,
        picture: None,
    };
    let hours =
        hours.build(app, look, layer, |app, at, _| app.settings.hours = HOURS[at.min(HOURS.len() - 1)]);
    let quits = Pick {
        key: "quits",
        name: texts.quit_keys,
        detail: Some(&texts.quit_keys_detail.replace("{}", &quitting::keys(texts))),
        choices: &[texts.quits_directly, texts.quits_held, texts.quits_twice],
        chosen: Some(now.quits as usize),
        usual: usual.quits as usize,
        wide: NARROW,
        picture: None,
    };
    let quits =
        quits.build(app, look, layer, |app, at, _| app.settings.quits = QUITS[at.min(QUITS.len() - 1)]);
    let sure = sure::rows(app, look).into_iter().chain([quits]).collect();
    vec![
        group(look, "wanted", Some(texts.notices), notices::rows(app, look, layer)),
        group(look, "list", Some(texts.sidebar), super::sidebar::rows(app, look, layer)),
        group(look, "sure", Some(texts.confirmations), sure),
        group(look, "speech", Some(texts.display), vec![language, hours]),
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
