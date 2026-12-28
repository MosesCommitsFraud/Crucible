//! Everything as it was at first, here and in the daemon, and the question before with the names of what changes.

use std::collections::BTreeSet;

use crucible_kit::{Look, Texts};
use crucible_proto::{Defaults, Terms, Trees, Upkeep, Writing};
use rune::{El, TextEdit};
use serde_json::Value;

use super::Settings;
use crate::app::App;
use crate::confirm::Confirm;
use crate::writing::Say;

/// The parts of the settings of which each has a name of its own.
const GROUPS: [&str; 4] = ["notices", "sure", "browsing", "screens"];

/// What a part of the settings of this window is called.
fn name(part: &str, texts: &Texts) -> Option<&'static str> {
    Some(match part {
        "language" => texts.any_language,
        "brightness" => texts.color_scheme,
        "theme" => texts.themes,
        "contrast" => texts.contrast,
        "glass" => texts.glass,
        "size" => texts.size,
        "chat_width" => texts.chat_width,
        "page_width" => texts.page_width,
        "math" => texts.math,
        "slides" => texts.slides,
        "ligatures" => texts.ligatures,
        "font" => texts.font_interface,
        "code_font" | "code_size" => texts.font_code,
        "fonts_apart" => texts.separate_fonts,
        "prompt_font" | "prompt_size" => texts.font_prompt,
        "terminal_font" | "terminal_size" => texts.font_terminal,
        "thin_letters" => texts.font_smoothing,
        "wrap" => texts.word_wrap,
        "two_lines" => texts.two_lines,
        "least_free" => texts.warn_free,
        "most_builds" => texts.warn_builds,
        "notices.threads" => texts.thread_notices,
        "notices.needed" => texts.notices_needed,
        "notices.inside" => texts.notices_inside,
        "notices.forge" => texts.notices_forge,
        "sure.unpin" => texts.asks_unpin,
        "sure.archive" => texts.asks_archive,
        "sure.delete" => texts.asks_delete,
        "sure.terminal" => texts.asks_terminal,
        "quits" => texts.quit_keys,
        "track" => texts.track,
        "hours" => texts.time_format,
        "suggests" => texts.next_step,
        "sends" => texts.send_shortcut,
        "rich_text" => texts.rich_text,
        "skills_in_slash" => texts.skills_in_slash,
        "follows" => texts.follow_up,
        "beside" => texts.beside_in,
        "calls" => texts.tool_calls,
        "pace" => texts.streaming,
        "aloud" => texts.announcements,
        "fits_images" => texts.fits_images,
        "opens_at_mine" => texts.opens_at_mine,
        "shows_used" => texts.shows_used,
        "glance" => texts.shows_glance,
        "same_panel" => texts.same_panel,
        "ways" => texts.ways_shown,
        "rail" => texts.rail,
        "title_says" => texts.title_says,
        "hides_space" => texts.usual_space,
        "folds_files" => texts.diff_files,
        "blue_orange" => texts.diff_colours,
        "opens_pulls" => texts.pull_links,
        "browsing.links_inside" => texts.browser_links,
        "browsing.engine" | "browsing.search" => texts.browser_engine,
        "browsing.floats" => texts.browser_floats,
        "browsing.size" => texts.browser_new_size,
        "browsing.zoom" => texts.browser_new_zoom,
        "browsing.dark" => texts.browser_new_colors,
        "opens_changes" => texts.eager_changes,
        "folds_working" => texts.working_section,
        "joins_projects" => texts.project_grouping,
        "details" | "face" | "opens_details" => texts.info,
        "screens.sound" => texts.screen_sound,
        "screens.clipboard" => texts.screen_clipboard,
        "screens.keys" => texts.screen_keys,
        "screens.scale" => texts.screen_scale,
        "screens.sharp" => texts.screen_sharp,
        "editor" => texts.open_in,
        _ => return None,
    })
}

/// Each part with its value. What is left out stands for the usual.
fn parts(settings: &Settings) -> Vec<(String, Value)> {
    let Ok(Value::Object(all)) = serde_json::to_value(settings) else { return Vec::new() };
    let split = |(key, value): (String, Value)| match value {
        Value::Object(inside) if GROUPS.contains(&key.as_str()) => {
            inside.into_iter().map(|(part, it)| (format!("{key}.{part}"), it)).collect()
        }
        value => vec![(key, value)],
    };
    all.into_iter().flat_map(split).collect()
}

fn of_window(now: &Settings, texts: &Texts) -> Vec<&'static str> {
    let (now, usual) = (parts(now), parts(&Settings::default()));
    let changed = now.iter().filter(|it| !usual.contains(it));
    let left_out = usual.iter().filter(|it| !now.iter().any(|now| now.0 == it.0));
    changed.chain(left_out).filter_map(|it| name(&it.0, texts)).collect()
}

/// What the daemon keeps of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kept {
    Settle,
    Merged,
    Resume,
    PutOff,
    CarryOn,
    Chores,
    Awake,
    Idle,
    Laters,
    Apart,
    Folder,
    ByHost,
    Videos,
    Remote,
    Updates,
    Writer,
    Titles,
}

impl Kept {
    const ALL: [Self; 17] = [
        Self::Settle,
        Self::Merged,
        Self::Resume,
        Self::PutOff,
        Self::Laters,
        Self::Updates,
        Self::Idle,
        Self::CarryOn,
        Self::Chores,
        Self::Awake,
        Self::Apart,
        Self::Remote,
        Self::Folder,
        Self::ByHost,
        Self::Writer,
        Self::Titles,
        Self::Videos,
    ];

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Settle => texts.settles_idle,
            Self::Merged => texts.settles_merged,
            Self::Resume => texts.resumes_limited,
            Self::PutOff => texts.snoozes_limited,
            Self::CarryOn => texts.carries_on,
            Self::Chores => texts.chores,
            Self::Awake => texts.stays_awake,
            Self::Idle => texts.compact_idle,
            Self::Laters => texts.snooze_options,
            Self::Apart => texts.start_apart,
            Self::Folder => texts.adds_in,
            Self::ByHost => texts.clones_by_host,
            Self::Videos => texts.browser_videos,
            Self::Remote => texts.trees_remote,
            Self::Updates => texts.checks_updates,
            Self::Writer => texts.writer_model,
            Self::Titles => texts.title_words,
        }
    }

    fn differs(self, app: &App) -> bool {
        let terms = |differs: fn(&Terms, &Terms) -> bool| {
            app.ruled().iter().any(|it| differs(&app.terms_of(it), &Terms::default()))
        };
        let (now, usual) = (&app.state.defaults, Defaults::default());
        let writing = |differs: fn(&Writing, &Writing) -> bool| {
            app.writing.as_ref().is_some_and(|it| differs(&it.writing, &Writing::default()))
        };
        match self {
            Self::Settle => {
                terms(|now, usual| (now.settle, now.keep_pulls) != (usual.settle, usual.keep_pulls))
            }
            Self::Merged => terms(|now, usual| now.merged != usual.merged),
            Self::Resume => terms(|now, usual| now.resume != usual.resume),
            Self::PutOff => terms(|now, usual| now.put_off != usual.put_off),
            Self::CarryOn => terms(|now, usual| now.carry_on != usual.carry_on),
            Self::Awake => terms(|now, usual| now.awake != usual.awake),
            Self::Idle => terms(|now, usual| now.idle != usual.idle),
            Self::Chores => {
                let every = app.agents.care.upkeep.is_some_and(|it| it.every != Upkeep::default().every);
                every || terms(|now, usual| now.chores != usual.chores)
            }
            Self::Updates => app.agents.care.upkeep.is_some_and(|it| it.updates != Upkeep::default().updates),
            Self::Laters => !super::laters::are_usual(now.later.clone()),
            Self::Apart => now.start.apart.is_some(),
            Self::Folder => !now.folder.is_empty(),
            Self::ByHost => now.by_host != usual.by_host,
            Self::Videos => now.videos != usual.videos,
            Self::Remote => app.state.trees.remote != Trees::default().remote,
            Self::Writer => writing(|now, usual| now.writer != usual.writer),
            Self::Titles => writing(|now, usual| now.titles != usual.titles),
        }
    }
}

impl App {
    /// Whether anything is not as it was at first.
    pub fn has_changed_settings(&self) -> bool {
        self.settings != Settings::default()
            || self.has_changed_list()
            || Kept::ALL.into_iter().any(|it| it.differs(self))
    }

    fn has_changed_list(&self) -> bool {
        (self.list.grouping, self.list.order) != Default::default()
            || !self.list.layout.is_usual()
            || !self.details.order.is_usual()
    }

    fn changed_settings(&self, texts: &Texts) -> Vec<&'static str> {
        let list = [
            (self.list.grouping != Default::default(), texts.boring_sidebar),
            (self.list.order != Default::default(), texts.project_order),
            (!self.list.layout.is_usual(), texts.thread_rows),
            (!self.details.order.is_usual(), texts.info),
        ];
        let list = list.into_iter().filter(|it| it.0).map(|it| it.1);
        let kept = Kept::ALL.into_iter().filter(|it| it.differs(self)).map(|it| it.name(texts));
        let mut seen = BTreeSet::new();
        let all = of_window(&self.settings, texts).into_iter().chain(list).chain(kept);
        all.filter(|it| seen.insert(*it)).collect()
    }

    fn restore_settings(&mut self) {
        self.restoring_settings = false;
        self.settings = Settings::default();
        (self.list.grouping, self.list.order, self.list.layout) = Default::default();
        self.details.order = Default::default();
        self.show_scope(None);
        self.show_scope_home(None);
        self.change_terms(|it| {
            let usual = Terms::default();
            // How long build folders and old files stay is a matter of space, not of taste.
            *it = Terms { clean: it.clean, forget: it.forget, ..usual };
        });
        if self
            .agents
            .care
            .upkeep
            .is_some_and(|it| it != Upkeep { installs: it.installs, ..Default::default() })
        {
            self.set_upkeep(|it| *it = Upkeep { installs: it.installs, ..Default::default() });
        }
        self.set_defaults(|it| {
            let usual = Defaults::default();
            it.start.apart = usual.start.apart;
            (it.later, it.folder, it.by_host, it.videos) =
                (usual.later, usual.folder, usual.by_host, usual.videos);
        });
        self.folder = TextEdit::new("");
        self.set_trees(|it| it.remote = Trees::default().remote);
        self.set_writing(|it| it.writer = None);
        self.unsay(Say::Titles);
    }
}

pub(super) fn question(app: &App, look: &Look, layer: &mut Vec<El>) {
    if !app.restoring_settings {
        return;
    }
    let texts = look.texts;
    let why = texts.restore_settings_why.replacen("{}", &app.changed_settings(texts).join(", "), 1);
    Confirm {
        key: "restore-settings",
        title: texts.restore_settings_sure,
        why: &why,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| app.restoring_settings = false),
        act: Some((texts.reset, App::restore_settings)),
        harmless: false,
    }
    .show(look, layer);
}

#[cfg(test)]
mod tests {
    use crucible_kit::ENGLISH;

    use super::*;

    #[test]
    fn every_part_has_a_name() {
        let mut settings = Settings::default();
        settings.font.0 = Some("Inter");
        settings.code_font = settings.font;
        for (part, _) in parts(&settings) {
            assert!(name(&part, &ENGLISH).is_some(), "{part} has no name");
        }
    }

    #[test]
    fn only_what_changed_is_named() {
        let mut settings = Settings::default();
        assert_eq!(of_window(&settings, &ENGLISH), [""; 0]);
        settings.sure.archive = true;
        settings.browsing.zoom += 10;
        let mut names = of_window(&settings, &ENGLISH);
        names.sort_unstable();
        let mut wanted = [ENGLISH.asks_archive, ENGLISH.browser_new_zoom];
        wanted.sort_unstable();
        assert_eq!(names, wanted);
    }
}
