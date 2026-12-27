//! Finds anything that can be set by its name, by other words for it and by the page it is on.

use std::cmp::Reverse;

use crucible_kit::{ENGLISH, Texts};
use rune::{Key, KeyEvent, TextEdit, Tx};

use super::Page;
use crate::app::App;
use crate::{overview, shortcuts};

pub mod jump;
mod terms;

/// The field that looks through all pages.
pub(super) const SEARCH: &str = "settings-search";

/// Something that can be set, or a whole page, with the page it is on and the key of its line there, if it has one.
#[derive(Clone)]
pub struct Place {
    pub page: Page,
    pub name: String,
    pub line: Option<String>,
}

/// What was found on one page, in the order in which the keyboard goes through it.
pub struct Found {
    pub page: Page,
    /// The page itself fits at least as well as what can be set on it.
    pub whole: bool,
    pub lines: Vec<Place>,
}

impl Found {
    /// How many stops it has for the keyboard.
    pub fn stops(&self) -> usize {
        usize::from(self.whole) + self.lines.len()
    }
}

impl Place {
    /// Other words for it, in English and in German.
    pub fn terms(&self) -> [&'static str; 2] {
        match &self.line {
            Some(line) => terms::of_line(line),
            None => terms::of_page(self.page),
        }
    }
}

/// Everything the search knows.
pub fn places(app: &App, texts: &Texts) -> Vec<Place> {
    let fixed = [
        (Page::General, "wanted/rows/notices", texts.thread_notices),
        (Page::General, "wanted/rows/notices-needed", texts.notices_needed),
        (Page::General, "wanted/rows/notices-inside", texts.notices_inside),
        (Page::General, "wanted/rows/notices-forge", texts.notices_forge),
        (Page::General, "list/rows/rail", texts.rail),
        (Page::General, "list/rows/ways", texts.ways_shown),
        (Page::General, "list/rows/folders/grouping", texts.boring_sidebar),
        (Page::General, "list/rows/folders/nested/inner/two-lines", texts.two_lines),
        (Page::General, "list/rows/joined", texts.project_grouping),
        (Page::General, "list/rows/order", texts.project_order),
        (Page::General, "list/rows/working", texts.working_section),
        (Page::General, "sure/rows/unpin", texts.asks_unpin),
        (Page::General, "sure/rows/archive", texts.asks_archive),
        (Page::General, "sure/rows/delete", texts.asks_delete),
        (Page::General, "sure/rows/terminal", texts.asks_terminal),
        (Page::General, "sure/rows/quits", texts.quit_keys),
        (Page::General, "speech/rows/language", texts.any_language),
        (Page::General, "speech/rows/language", texts.german),
        (Page::General, "speech/rows/language", texts.english),
        (Page::General, "speech/rows/hours", texts.time_format),
        (Page::General, "speech/rows/used", texts.shows_used),
        (Page::Agents, "upkeep/rows/installs", texts.auto_update),
        (Page::Agents, "upkeep/rows/every", texts.checks_every),
        (Page::Agents, "upkeep/rows/updates", texts.checks_updates),
        (Page::Appearance, "looks/scheme", texts.color_scheme),
        (Page::Appearance, "looks/cards", texts.themes),
        (Page::Appearance, "interface/rows/contrast", texts.contrast),
        (Page::Appearance, "interface/rows/glass", texts.glass),
        (Page::Appearance, "interface/rows/same-panel", texts.same_panel),
        (Page::Appearance, "interface/rows/chat-width", texts.chat_width),
        (Page::Appearance, "interface/rows/page-width", texts.page_width),
        (Page::Appearance, "interface/rows/thread-details", texts.info),
        (Page::Appearance, "interface/rows/thread-rows", texts.thread_rows),
        (Page::Appearance, "interface/rows/size", texts.size),
        (Page::Appearance, "interface/rows/math", texts.math),
        (Page::Appearance, "interface/rows/more/slides", texts.slides),
        (Page::Appearance, "type/rows/font", texts.font_interface),
        (Page::Appearance, "type/rows/prompt-font", texts.font_prompt),
        (Page::Appearance, "type/rows/code-font", texts.font_code),
        (Page::Appearance, "type/rows/terminal-font", texts.font_terminal),
        (Page::Appearance, "type/rows/wrap", texts.word_wrap),
        (Page::Appearance, "type/rows/more/apart", texts.separate_fonts),
        (Page::Appearance, "type/rows/more/ligatures", texts.ligatures),
        #[cfg(target_os = "macos")]
        (Page::Appearance, "type/rows/more/smoothing", texts.font_smoothing),
        (Page::Chat, "composer/rows/rich-text", texts.rich_text),
        (Page::Chat, "composer/rows/sends", texts.send_shortcut),
        (Page::Chat, "composer/rows/images", texts.fits_images),
        (Page::Chat, "composer/rows/more/skills", texts.skills_in_slash),
        (Page::Chat, "follow-ups/rows/follows", texts.follow_up),
        (Page::Chat, "beside/rows/opens", texts.beside_in),
        (Page::Chat, "activity/rows/calls", texts.tool_calls),
        (Page::Chat, "screen-reader/rows/aloud", texts.announcements),
        (Page::Chat, "opening/rows/at-mine", texts.opens_at_mine),
        (Page::Chat, "screen-reader/rows/title-says", texts.title_says),
        (Page::Diffs, "diffs/rows/layout", texts.diff_layout),
        (Page::Diffs, "diffs/rows/space", texts.usual_space),
        (Page::Diffs, "diffs/rows/folded", texts.diff_files),
        (Page::Diffs, "diffs/rows/colours", texts.diff_colours),
        (Page::Diffs, "diffs/rows/eager", texts.eager_changes),
        (Page::Diffs, "pulls/rows/links", texts.pull_links),
        (Page::Threads, "limits/rows/resume", texts.resumes_limited),
        (Page::Threads, "limits/rows/put-off", texts.snoozes_limited),
        (Page::Threads, "settling/rows/merged", texts.settles_merged),
        (Page::Threads, "settling/rows/idle", texts.settles_idle),
        (Page::Threads, "background/rows/chores", texts.chores),
        (Page::Agents, "upkeep/rows/compact-idle", texts.compact_idle),
        (Page::Threads, "background/rows/carry-on", texts.carries_on),
        (Page::Threads, "background/rows/awake", texts.stays_awake),
        (Page::Threads, "new-projects/rows/adds-in", texts.adds_in),
        (Page::Threads, "new-projects/rows/by-host", texts.clones_by_host),
        (Page::Threads, "new-threads/rows/start-model", texts.start_model),
        (Page::Threads, "new-threads/rows/fallback", texts.fallback_model),
        (Page::Threads, "new-threads/rows/mode", texts.start_mode),
        (Page::Threads, "new-threads/rows/start-apart", texts.start_apart),
        (Page::Threads, "snooze/rows/snooze-options", texts.snooze_options),
        (Page::Threads, "writing/rows/more/pace", texts.streaming),
        (Page::Threads, "behaviour/rows/suggests", texts.next_step),
        (Page::Machines, "screens/rows/sound", texts.screen_sound),
        (Page::Machines, "screens/rows/clipboard", texts.screen_clipboard),
        (Page::Machines, "screens/rows/keys", texts.screen_keys),
        (Page::Machines, "screens/rows/scale", texts.screen_scale),
        (Page::Machines, "screens/rows/sharp", texts.screen_sharp),
        (Page::Browser, "access/rows/agents", texts.browser_agents),
        (Page::Browser, "access/rows/logins", texts.tools_browser_logins),
        (Page::Browser, "browsing/rows/profiles", texts.browser_profiles),
        (Page::Browser, "browsing/rows/open-links", texts.browser_links),
        (Page::Browser, "browsing/rows/floats", texts.browser_floats),
        (Page::Browser, "recordings/rows/video-rate", texts.browser_video_rate),
        (Page::Browser, "recordings/rows/video-keys", texts.browser_video_keys),
        (Page::Browser, "recordings/rows/video-presses", texts.browser_video_presses),
        (Page::Browser, "browsing/rows/engine", texts.browser_engine),
        (Page::Browser, "browsing/rows/more/size", texts.browser_new_size),
        (Page::Browser, "browsing/rows/more/new-zoom", texts.browser_new_zoom),
        (Page::Browser, "browsing/rows/more/new-colors", texts.browser_new_colors),
        (Page::Storage, "warnings/rows/least-free", texts.warn_free),
        (Page::Storage, "warnings/rows/most-builds", texts.warn_builds),
        (Page::Storage, "creation/rows/place", texts.trees_place),
        (Page::Storage, "creation/rows/remote", texts.trees_remote),
        (Page::Storage, "creation/rows/more/submodules", texts.trees_submodules),
        (Page::Storage, "clearing/rows/deleted", texts.clears_deleted),
        (Page::Storage, "clearing/rows/merged", texts.clears_merged),
        (Page::Storage, "clearing/rows/idle", texts.clears_idle),
        (Page::Storage, "clearing/rows/more/settled", texts.clears_settled),
        (Page::Storage, "clearing/rows/more/unchanged", texts.clears_unchanged),
        (Page::Storage, "clearing/rows/more/keep", texts.clears_keep),
        (Page::Storage, "clearing/rows/more/builds", texts.clears_builds),
        (Page::Storage, "artifacts/rows/shots", texts.clears_shots),
        (Page::Storage, "artifacts/rows/logs", texts.clears_logs),
        (Page::Storage, "artifacts/rows/states", texts.clears_states),
        (Page::Storage, "clear/rows/now", texts.clear_now),
        (Page::Storage, "own", texts.own_data),
        (Page::SourceControl, "repos/rows/pull", texts.repos_pull),
        (Page::SourceControl, "repos/rows/strip", texts.repos_strip),
        (Page::SourceControl, "repos/rows/way", texts.merge_way),
        (Page::SourceControl, "version-control/rows/git", "Git"),
        (Page::SourceControl, "version-control/rows/jujutsu", "Jujutsu"),
        (Page::SourceControl, "hosts/rows/github", "GitHub"),
        (Page::SourceControl, "hosts/rows/gitlab", "GitLab"),
        (Page::SourceControl, "hosts/rows/azure", "Azure DevOps"),
        (Page::Threads, "background/rows/talk", texts.agents_talk),
        (Page::Threads, "background/rows/at-once", texts.tasks_at_once),
        (Page::General, "terminal/rows/shell", texts.shell),
        (Page::Mcp, "own-tools", texts.own_tools),
        (Page::Environments, "environments/head/add", texts.add_environment),
        (Page::Environments, "balance/rows/head", texts.balance),
        (Page::Access, "access/rows/version", texts.daemon),
        (Page::Access, "access/rows/network", texts.network_access),
        (Page::Access, "access/rows/address", texts.ssh_address),
        (Page::Secrets, "secret-providers", texts.secret_providers),
        (Page::Local, "local", texts.local_models),
        (Page::Local, "gpus", texts.graphics_cards),
        (Page::Mcp, "servers/head/top/add", texts.mcp_add),
        (Page::Teams, "add", texts.team_template_new),
        (Page::Projects, "import/rows/projects", texts.import_projects),
        (Page::About, "about/which/version", texts.version),
        (Page::About, "app/rows/welcome", texts.welcome_page),
        (Page::About, "notices", texts.work_of_others),
        (Page::Licenses, "licenses", texts.open_licenses),
    ];
    // These are there once guides are on, and lead to the switch before.
    let guides = |line: &str| match line {
        _ if !app.guides_on() => "commits/rows/guides",
        "guide-writer" => "commits/rows/guide-writer",
        _ => "commits/rows/guide-words",
    };
    // Not every daemon writes.
    let written = [
        (Page::Threads, "writing/rows/writer-model", texts.writer_model),
        (Page::Threads, "writing/rows/more/title-words", texts.title_words),
        (Page::SourceControl, "commits/rows/style", texts.commit_style),
        (Page::SourceControl, "commits/rows/more/templates", texts.follows_templates),
        (Page::SourceControl, "commits/rows/more/forge-writer", texts.forge_writer),
        (Page::SourceControl, "commits/rows/guides", texts.review_guides),
        (Page::SourceControl, guides("guide-writer"), texts.guide_writer),
        (Page::SourceControl, guides("guide-words"), texts.guide_words),
        (Page::Storage, "branches/rows/naming", texts.branch_naming),
        (Page::Agents, "generators", texts.generators),
        (Page::Archive, "archive", texts.archived_threads),
    ];
    let written = written.into_iter().filter(|_| app.writing.is_some());
    // Not every computer has an engine for it.
    let voice = [
        (Page::Voice, "voice/rows/voice-on", texts.voice_input),
        (Page::Voice, "voice/rows/voice-microphone", texts.voice_microphone),
        (Page::Voice, "voice/rows/voice-language", texts.voice_language),
        (Page::Voice, "voice-model/rows/voice-files", texts.voice_model),
    ];
    let voice = voice.into_iter().filter(|_| app.voice.there());
    let track = app.updates.on().then_some((Page::About, "app/rows/track", texts.track));
    let at = |page, name: &str, line: Option<String>| Place { page, name: name.to_owned(), line };
    let pages = Page::ALL.map(|it| at(it, it.name(texts), None));
    let fixed = fixed
        .into_iter()
        .chain(written)
        .chain(voice)
        .chain(track)
        .map(|(page, line, name)| at(page, name, Some(line.to_owned())));
    let accounts = crate::agents::listed(app)
        .into_iter()
        .map(|it| at(Page::Agents, &it.name, Some(format!("all/{}", it.id))));
    let projects = overview::projects(app).into_iter();
    let projects = projects.map(|it| at(Page::Projects, &it.name, Some(format!("rows/{}", it.id))));
    let keys =
        shortcuts::names(texts).map(|(key, name)| at(Page::Shortcuts, &name, Some(format!("rows/{key}"))));
    pages.into_iter().chain(fixed).chain(accounts).chain(projects).chain(keys).collect()
}

/// Where the search leads to.
#[cfg(test)]
pub fn leads(app: &App, texts: &Texts) -> Vec<(Page, String)> {
    places(app, texts).into_iter().filter_map(|it| Some((it.page, it.line?))).collect()
}

/// How well a name fits, if it does at all.
fn fits(name: &str, search: &str) -> u8 {
    match name {
        _ if name == search => 5,
        _ if name.starts_with(search) => 4,
        _ if name.contains(search) => 3,
        _ if search.split(' ').all(|it| name.contains(it)) => 2,
        _ => 0,
    }
}

/// `english` is how the place is called there, by which it is found in every language.
fn rank(place: &Place, english: &str, texts: &Texts, search: &str) -> Option<u8> {
    let names = [place.name.to_lowercase(), english.to_lowercase()];
    let page = place.page;
    let pages = [page.name(texts).to_lowercase(), page.name(&ENGLISH).to_lowercase()];
    let fields = || names.iter().chain(&pages).map(String::as_str).chain(place.terms());
    if !search.split(' ').all(|word| fields().any(|it| it.contains(word))) {
        return None;
    }
    let whole = u8::from(fields().any(|it| it.contains(search)));
    names.iter().map(|it| fits(it, search)).max().map(|it| it.max(whole))
}

/// What fits the words, the best first, or nothing while there are none.
fn found(app: &App, texts: &Texts) -> Vec<Place> {
    let search = app.page_search.text.to_lowercase();
    let search = search.split_whitespace().collect::<Vec<_>>().join(" ");
    if search.is_empty() {
        return Vec::new();
    }
    let both = places(app, texts).into_iter().zip(places(app, &ENGLISH));
    let ranked = both.filter_map(|(it, english)| Some((rank(&it, &english.name, texts, &search)?, it)));
    let mut ranked: Vec<_> = ranked.collect();
    ranked.sort_by_key(|it| Reverse(it.0));
    ranked.into_iter().map(|it| it.1).collect()
}

/// The same by page, the page of what fits best first.
pub(super) fn by_page(app: &App, texts: &Texts) -> Vec<Found> {
    let mut pages: Vec<Found> = Vec::new();
    for it in found(app, texts) {
        let at = pages.iter().position(|known| known.page == it.page).unwrap_or_else(|| {
            pages.push(Found { page: it.page, whole: it.line.is_none(), lines: Vec::new() });
            pages.len() - 1
        });
        let lines = &mut pages[at].lines;
        // A line may be known by several names.
        if it.line.is_some() && lines.iter().all(|known| known.line != it.line) {
            lines.push(it);
        }
    }
    pages
}

/// All of it one after the other.
fn stops(app: &App, texts: &Texts) -> Vec<Place> {
    let whole = |page: Page| Place { page, name: page.name(texts).to_owned(), line: None };
    let pages = by_page(app, texts).into_iter();
    pages.flat_map(|it| it.whole.then(|| whole(it.page)).into_iter().chain(it.lines)).collect()
}

impl App {
    pub fn go_to_setting(&mut self, Place { page, name, line }: Place, tx: &mut Tx) {
        self.stop_searching_settings();
        if page == Page::Projects || page == Page::Storage {
            self.show_scope(None);
        }
        self.show_page(page);
        if let Some(line) = line {
            self.jump_to(line, name, tx);
        }
    }

    /// Opens what a line is behind, if it is behind anything.
    pub fn unfold_setting(&mut self, line: &str) {
        self.folds.interface |= line.starts_with("interface/rows/more/");
        self.folds.fonts |= line.starts_with("type/rows/more/");
        self.folds.writing |= line.starts_with("writing/rows/more/");
        self.folds.commits |= line.starts_with("commits/rows/more/");
        self.folds.composer |= line.starts_with("composer/rows/more/");
        self.folds.creation |= line.starts_with("creation/rows/more/");
        self.folds.clearing |= line.starts_with("clearing/rows/more/");
        self.folds.space |= line.starts_with("warnings/") || line == "own";
        self.folds.browser |= line.starts_with("browsing/rows/more/");
        // What is searched for there is mostly behind the line.
        let server = line.strip_prefix("hosts/rows/");
        self.forges.open.extend(server.map(str::to_owned));
        // These are there only while each font is set for itself.
        self.settings.fonts_apart |= ["type/rows/prompt-font", "type/rows/terminal-font"].contains(&line);
    }

    pub(super) fn search_settings(&mut self, tx: &mut Tx) {
        self.page_searching = true;
        if !self.split.get() {
            self.page_stepped |= !self.page_list;
        }
        self.page_list = true;
        tx.focus_when_shown(SEARCH, false);
    }

    /// While the field of the search has the keyboard.
    pub(super) fn settings_search_key(&mut self, key: &KeyEvent, texts: &Texts, tx: &mut Tx) -> bool {
        if key.key == Key::Escape {
            // Without words it goes back, as anywhere else in the settings.
            let had_words = !self.page_search.text.is_empty();
            (self.page_search, self.page_hit, self.page_searching) = (TextEdit::new(""), 0, true);
            // One goes on writing there, though the list below it is another one now.
            if had_words {
                tx.focus_when_shown(SEARCH, false);
            }
            return had_words;
        }
        let found = stops(self, texts);
        let (count, at) = (found.len(), self.page_hit.min(found.len().saturating_sub(1)));
        if count == 0 {
            return false;
        }
        match key.key {
            Key::Down => self.page_hit = (at + 1) % count,
            Key::Up => self.page_hit = (at + count - 1) % count,
            Key::Enter => {
                if let Some(it) = found.into_iter().nth(at) {
                    self.go_to_setting(it, tx);
                }
                return true;
            }
            _ => return false,
        }
        tx.scroll_into_view(format!("hit-{}", self.page_hit));
        true
    }

    /// Anywhere in the settings but where text is written.
    pub(super) fn settings_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if self.binding.is_waiting() || self.page == Some(Page::Usage) {
            return false;
        }
        let typed = |it: &str| matches!(&key.key, Key::Text(text) if text.eq_ignore_ascii_case(it));
        let slash = typed("/") && !key.mods.cmd && !key.mods.alt;
        let find = typed("f") && key.mods.cmd && !key.mods.shift && !key.mods.alt;
        if slash || find {
            self.search_settings(tx);
        }
        slash || find
    }
}
