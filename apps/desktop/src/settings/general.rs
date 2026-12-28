//! What tells the user something, how the list of the threads is sorted, what is asked before it happens, and the
//! language and the clock.

use crucible_kit::{Look, dropdown, field};
use rune::El;
use rune_kit::{SelectOption, headless::Select};

use super::lines::FIELD;

use super::{HOURS, LANGUAGES, Pick, Settings, group, line, setting};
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
    let used = setting(
        look,
        "used",
        texts.shows_used,
        Some(texts.shows_used_detail),
        &[texts.off, texts.on],
        (Some(now.shows_used.into()), Some(usual.shows_used.into())),
        |app, at, _| app.settings.shows_used = at == 1,
    );
    let glance = setting(
        look,
        "glance",
        texts.shows_glance,
        Some(texts.shows_glance_detail),
        &[texts.off, texts.on],
        (Some(now.glance.into()), Some(usual.glance.into())),
        |app, at, _| app.settings.glance = at == 1,
    );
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
        group(look, "speech", Some(texts.display), vec![language, hours, used, glance]),
        group(look, "terminal", Some(texts.terminal), vec![shell(app, look, layer).key("shell")]),
    ]
}

/// What a new terminal starts here. Only shells: an agent has a terminal of its own.
fn shell(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    /// Instead of the id of a program.
    const SYSTEM: &str = "system";
    let texts = look.texts;
    let shells = app.programs.iter().filter(|it| !it.agent);
    let mut options = vec![SelectOption::new(SYSTEM, texts.shell_of_system)];
    options.extend(shells.map(|it| SelectOption::new(it.id.clone(), it.name.clone())));
    let chosen = app.own_shell().unwrap_or_else(|| SYSTEM.to_owned());
    let shown =
        options.iter().find(|it| it.id() == chosen).map_or(texts.shell_of_system, SelectOption::label);
    let face = field(look, shown, FIELD, app.machine.shells.is_open());
    let choice = Select::new("choice")
        .options(options.clone())
        .label(texts.shell)
        .current(Some(&chosen))
        .open_state(&app.machine.shells, |app: &mut App| &mut app.machine.shells)
        .on_choose(|app: &mut App, id, _| app.shell = (id != SYSTEM).then(|| id.to_owned()));
    let choice = dropdown(look, choice, face, FIELD, layer);
    line(look, texts.shell, Some(texts.shell_detail)).child(choice)
}
