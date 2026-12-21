//! What tells the user something, how the list of the threads is sorted, what is asked before it happens, and the
//! language.

use crucible_kit::Look;
use rune::El;

use super::{LANGUAGES, Settings, group, pick, setting};
use crate::app::App;
use crate::notices;
use crate::overview::{Below, Grouping};

const BELOW: [Below; 4] = [Below::Nothing, Below::Machine, Below::Branch, Below::Step];

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let place = |it: Below| BELOW.iter().position(|below| *below == it);
    let grouping = pick(
        app,
        look,
        layer,
        "grouping",
        (texts.group_threads, None),
        (&[texts.by_project, texts.by_status], Some((app.list.grouping == Grouping::Status).into()), 0),
        |app, at, _| app.list.grouping = if at == 1 { Grouping::Status } else { Grouping::Project },
    );
    let below = pick(
        app,
        look,
        layer,
        "below",
        (texts.second_line, None),
        (
            &[texts.nothing_below, texts.machine_below, texts.branch_below, texts.last_step],
            place(now.below),
            place(usual.below).unwrap_or_default(),
        ),
        |app, at, _| app.settings.below = BELOW[at.min(BELOW.len() - 1)],
    );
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
        group(look, "list", Some(texts.sidebar), vec![grouping, below]),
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
