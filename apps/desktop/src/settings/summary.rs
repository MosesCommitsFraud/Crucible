//! What stands behind each page in the list of the settings: what is chosen there where one word says it, else what can
//! be set there.

use crucible_kit::Texts;
use crucible_proto::ThreadState;
use crucible_voice::catalog::LANGUAGES;

use super::{Brightness, Page};
use crate::agents;
use crate::app::App;
use crate::notices::Tells;
use crate::shortcuts::Shortcut;

pub fn of(app: &App, page: Page, texts: &Texts) -> String {
    match page {
        Page::General => told(app, texts).into(),
        Page::Appearance => {
            let (scheme, dark) = match app.settings.brightness {
                Brightness::System => (texts.like_system, app.dark.get()),
                Brightness::Light => (texts.light, false),
                Brightness::Dark => (texts.dark, true),
            };
            format!("{scheme} · {}", app.themes.name(app.theme_of(dark), texts))
        }
        Page::Chat => texts.chat_summary.into(),
        Page::Voice if !app.voice.there() => texts.voice_not_here.into(),
        Page::Voice => match app.voice.wanted.language.as_deref() {
            Some(code) => LANGUAGES.iter().find(|it| it.0 == code).map_or(code, |it| it.1).to_owned(),
            None => texts.voice_any_language.into(),
        },
        Page::Diffs => texts.diffs_summary.into(),
        Page::Shortcuts => (texts.shortcuts_set)(
            Shortcut::ALL.iter().filter(|it| app.shortcuts.keys(**it).is_some()).count(),
        ),
        Page::Agents => {
            let all = agents::listed(app);
            let on = all.iter().filter(|it| !it.off()).count();
            match all.len() {
                0 => texts.agents_summary.into(),
                all => texts.some_on.replacen("{}", &on.to_string(), 1).replacen("{}", &all.to_string(), 1),
            }
        }
        Page::Mcp => match app.mcp_troubles().count() {
            0 => texts.mcp_servers.into(),
            troubles => (texts.mcp_trouble_count)(troubles),
        },
        Page::Threads => texts.threads_summary.into(),
        Page::Browser => texts.browser_summary.into(),
        Page::Machines => texts.machines_summary.into(),
        Page::Teams => texts.team_templates_own.into(),
        Page::Projects => (texts.projects_count)(app.state.projects.len()),
        Page::SourceControl => texts.source_control_summary.into(),
        Page::Storage => texts.worktrees_summary.into(),
        Page::Environments => app.name_of(&None),
        Page::Access => texts.access_summary.into(),
        Page::Secrets => texts.secret_providers.into(),
        Page::About => format!("{} {}", texts.version, env!("CARGO_PKG_VERSION")),
        Page::Archive => (texts.threads_known)(
            app.state.threads.values().filter(|it| it.state == ThreadState::Archived).count(),
        ),
        Page::Licenses => (texts.licenses_count)(crate::licenses::all().works.len()),
        Page::Local | Page::Usage => String::new(),
    }
}

/// The same below the name of the page, where what one of its rows is set to says too little.
pub fn below_title(app: &App, page: Page, texts: &Texts) -> String {
    match page {
        Page::General => texts.general_summary.into(),
        page => of(app, page, texts),
    }
}

fn told(app: &App, texts: &Texts) -> &'static str {
    match app.settings.notices.threads {
        Tells::Off => texts.notices_off,
        Tells::System => texts.notices_only,
        Tells::Sound => texts.sound_only,
        Tells::Both => texts.notices_and_sound,
    }
}
