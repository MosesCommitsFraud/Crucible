//! What the user can set about the window, and the page for it. Its navigation takes the sidebar's place.

use std::sync::atomic::{AtomicU8, Ordering};

use crucible_kit::{Look, Texts, icon_button, panel};
use crucible_theme::{font, icons, size};
use rune::{
    ColorScheme, El, Icon, Key, KeyEvent, ScrollSpec, Spring, TextEdit, Tx, col, el, icon, row, text,
};
use rune_kit::{SegmentedControl, Switch, TextInput};
use serde::{Deserialize, Serialize};

use crate::about;
use crate::agents;
use crate::app::App;
use crate::machine;
use crate::notices::{self, Wanted};
use crate::overview::{self, Below, Grouping};
use crate::preparing;
use crate::shortcuts;
use crate::storage;
use crate::themes::{self, Choice};
use crate::typefaces::Slot;
use crate::usage;

/// Every size on offer, in percent.
const SIZES: [u16; 4] = [90, 100, 110, 125];
const BELOW: [Below; 3] = [Below::Nothing, Below::Branch, Below::Step];
const WIDTH: f32 = 680.0;
/// The smallest window at the usual size of text. Every view is made to fit into it.
pub const SMALLEST: (f32, f32) = (720.0, 480.0);

/// How far the size of text of the system is followed. Windows goes up to 2.25.
const SYSTEM_TEXT: (f32, f32) = (0.8, 2.25);
const WIDE: f32 = 920.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub brightness: Brightness,
    pub theme: Choice,
    /// How large everything is, in percent.
    pub size: u16,
    /// Lines of the chat may get longer.
    pub wide: bool,
    pub lively: bool,
    /// Code shows signs such as `!=` as one.
    pub ligatures: bool,
    /// What the interface is written in, else the font that comes with Crucible.
    #[serde(skip_serializing_if = "is_bundled")]
    pub font: crate::typefaces::Typeface,
    /// What code is written in.
    #[serde(skip_serializing_if = "is_bundled")]
    pub code_font: crate::typefaces::Typeface,
    #[serde(rename = "second_line")]
    pub below: Below,
    /// Gigabytes. With less free space, or more build folders in one project, the sidebar says so.
    pub least_free: u64,
    pub most_builds: u64,
    pub notices: Wanted,
    /// The empty field says what could come next.
    pub suggests: bool,
    /// The limits of the subscriptions say what is left of them rather than what is used.
    pub limits_left: bool,
    /// A new thread whose agent has used up its limit starts with another one that can work.
    pub switch_on_limit: bool,
    /// The editor that folders were opened in last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor: Option<crate::files::EditorKind>,
}

fn is_bundled(font: &crate::typefaces::Typeface) -> bool {
    font.0.is_none()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            brightness: Brightness::System,
            theme: Choice::default(),
            size: 100,
            wide: false,
            lively: false,
            ligatures: false,
            font: crate::typefaces::Typeface::default(),
            code_font: crate::typefaces::Typeface::default(),
            below: Below::default(),
            least_free: 50,
            most_builds: 50,
            notices: Wanted::default(),
            suggests: true,
            limits_left: false,
            switch_on_limit: false,
            editor: None,
        }
    }
}

/// What the interface is written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// The first language of the system that there are texts for, else English.
    #[default]
    System,
    German,
    English,
}

const LANGUAGES: [Language; 3] = [Language::System, Language::German, Language::English];

/// The language the window was last drawn in, for what is said outside of it.
static SPOKEN: AtomicU8 = AtomicU8::new(0);

/// The texts for a notification or a button of the window's frame, where no window is at hand to ask.
pub fn spoken(system: Option<&str>) -> &'static Texts {
    LANGUAGES[usize::from(SPOKEN.load(Ordering::Relaxed)).min(2)].texts(system)
}

impl Language {
    fn texts(self, system: Option<&str>) -> &'static Texts {
        match self {
            Self::System => Texts::of(system),
            Self::German => Texts::of(Some("de")),
            Self::English => Texts::of(None),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Brightness {
    #[default]
    System,
    Light,
    Dark,
}

impl Settings {
    /// The texts of the chosen language. `system` is the one the system asks for.
    pub fn texts(&self, system: Option<&str>) -> &'static Texts {
        SPOKEN.store(self.language as u8, Ordering::Relaxed);
        self.language.texts(system)
    }

    pub fn dark(&self, system: bool) -> bool {
        match self.brightness {
            Brightness::System => system,
            Brightness::Light => false,
            Brightness::Dark => true,
        }
    }

    /// For what the system draws itself, such as the glass.
    pub fn scheme(&self) -> ColorScheme {
        match self.brightness {
            Brightness::System => ColorScheme::System,
            Brightness::Light => ColorScheme::Light,
            Brightness::Dark => ColorScheme::Dark,
        }
    }

    /// The file may have been edited, and with a size of zero nobody could change it back.
    pub fn zoom(&self) -> f32 {
        f32::from(self.size.clamp(SIZES[0], SIZES[SIZES.len() - 1])) / 100.0
    }

    /// How large to draw in a window of `room` points: the size that is set, times the size of text the system
    /// asks for. A larger text of the system counts only as far as the window still holds what the smallest
    /// window holds, so nothing that was in reach leaves it.
    pub fn zoom_in(&self, system: f32, room: (f32, f32)) -> f32 {
        let own = self.zoom();
        let system = if system.is_finite() { system.clamp(SYSTEM_TEXT.0, SYSTEM_TEXT.1) } else { 1.0 };
        let wished = own * system;
        if wished <= own {
            return wished;
        }
        let fits = (room.0 / SMALLEST.0).min(room.1 / SMALLEST.1);
        // In steps of a hundredth, so that it rests while the window does.
        let held = (wished.min(fits) * 100.0 + 0.01).floor() / 100.0;
        held.max(own)
    }

    /// The smallest window grows and shrinks with the text, so that the same fits into it at every size.
    pub fn smallest(&self) -> (f32, f32) {
        (SMALLEST.0 * self.zoom(), SMALLEST.1 * self.zoom())
    }

    pub fn chat(&self) -> f32 {
        if self.wide { size::CHAT_WIDE } else { size::CHAT }
    }

    /// How things move. The system's wish for less motion comes before either.
    pub fn motion(&self) -> Spring {
        if self.lively { Spring::new(0.30, 0.25) } else { Spring::new(0.22, 0.0) }
    }

    /// The next size up or down, or the same at the end.
    pub fn resize(&mut self, larger: bool) {
        let next = if larger {
            SIZES.into_iter().find(|it| *it > self.size)
        } else {
            SIZES.into_iter().rev().find(|it| *it < self.size)
        };
        self.size = next.unwrap_or(self.size);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Page {
    #[default]
    Appearance,
    Notices,
    Shortcuts,
    About,
    Agents,
    Usage,
    Projects,
    SourceControl,
    Storage,
    Environments,
    Mcp,
    Teams,
}

/// What the pages are sorted by in the list.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    General,
    Agents,
    Code,
    Connections,
}

impl Kind {
    const ALL: [Self; 4] = [Self::General, Self::Agents, Self::Code, Self::Connections];

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::General => texts.general,
            Self::Agents => texts.agents,
            Self::Code => texts.code,
            Self::Connections => texts.connections,
        }
    }
}

impl Page {
    /// In the order of the list.
    pub const ALL: [Self; 12] = [
        Self::Appearance,
        Self::Notices,
        Self::Shortcuts,
        Self::About,
        Self::Agents,
        Self::Teams,
        Self::Usage,
        Self::Projects,
        Self::SourceControl,
        Self::Storage,
        Self::Environments,
        Self::Mcp,
    ];

    fn kind(self) -> Kind {
        match self {
            Self::Appearance | Self::Notices | Self::Shortcuts | Self::About => Kind::General,
            Self::Agents | Self::Teams | Self::Usage => Kind::Agents,
            Self::Projects | Self::SourceControl | Self::Storage => Kind::Code,
            Self::Environments | Self::Mcp => Kind::Connections,
        }
    }

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Appearance => texts.appearance,
            Self::Agents => texts.providers,
            Self::SourceControl => texts.source_control,
            Self::Environments => texts.environments,
            Self::Mcp => texts.mcp_set_page,
            Self::Teams => texts.team_templates,
            Self::Usage => texts.usage,
            Self::Projects => texts.projects,
            Self::Notices => texts.notices,
            Self::Shortcuts => texts.shortcuts,
            Self::Storage => texts.storage,
            Self::About => texts.about_crucible,
        }
    }

    fn sign(self) -> &'static Icon {
        match self {
            Self::Appearance => &icons::PALETTE,
            Self::Agents => &icons::ROBOT,
            Self::SourceControl => &icons::GIT_BRANCH,
            Self::Environments => &icons::SERVER,
            Self::Mcp => &icons::TOOL,
            Self::Teams => &icons::GIT_FORK,
            Self::Usage => &icons::CHART_BAR,
            Self::Projects => &icons::FOLDER,
            Self::Notices => &icons::BELL,
            Self::Shortcuts => &icons::KEYBOARD,
            Self::Storage => &icons::DATABASE,
            Self::About => &icons::INFO_CIRCLE,
        }
    }
}

impl App {
    pub fn toggle_settings(&mut self) {
        self.page = if self.page.is_some() { None } else { Some(Page::default()) };
        self.page_search = TextEdit::new("");
    }

    pub fn show_page(&mut self, page: Page) {
        self.page = Some(page);
        self.waiting_shortcut = None;
        match page {
            Page::Storage => self.measure_storage(),
            Page::Agents => self.look_at_extensions(),
            Page::Usage => self.ask_spent(),
            Page::SourceControl | Page::Environments => self.ask_machine(),
            Page::Mcp => self.look_at_mcp(),
            Page::Teams => self.look_at_templates(),
            _ => {}
        }
    }
}

/// The field that looks through all pages.
const SEARCH: &str = "settings-search";

/// Something that can be set, with the page it is on and the key of its line there, if it has one.
struct Place {
    page: Page,
    name: String,
    line: Option<String>,
}

/// Everything the search knows.
fn places(app: &App, texts: &Texts) -> Vec<Place> {
    let fixed = [
        (Page::Appearance, "looks/rows/brightness", texts.brightness),
        (Page::Appearance, "looks/rows/theme", texts.theme),
        (Page::Appearance, "speech/rows/language", texts.any_language),
        (Page::Appearance, "speech/rows/language", texts.german),
        (Page::Appearance, "speech/rows/language", texts.english),
        (Page::Appearance, "text/rows/size", texts.size),
        (Page::Appearance, "text/rows/chat-width", texts.chat_width),
        (Page::Appearance, "text/rows/ligatures", texts.ligatures),
        (Page::Appearance, "behaviour/rows/motion", texts.motion),
        (Page::Appearance, "behaviour/rows/suggests", texts.next_step),
        (Page::Appearance, "list/rows/grouping", texts.group_threads),
        (Page::Appearance, "list/rows/below", texts.second_line),
        (Page::Notices, "wanted/rows/done", texts.notice_done),
        (Page::Notices, "wanted/rows/asks", texts.notices_ask),
        (Page::Notices, "wanted/rows/failed", texts.notices_failed),
        (Page::Storage, "warnings/rows/least-free", texts.warn_free),
        (Page::Storage, "warnings/rows/most-builds", texts.warn_builds),
        (Page::Storage, "tidying", texts.tidying),
        (Page::Storage, "own", texts.own_data),
        (Page::SourceControl, "programs/rows/git", "Git"),
        (Page::SourceControl, "programs/rows/gh", "GitHub CLI"),
        (Page::SourceControl, "hosting", texts.issues_and_pulls),
        (Page::Environments, "here", texts.this_machine),
        (Page::Environments, "others", texts.other_machines),
        (Page::Mcp, "add", texts.mcp_set_new),
        (Page::Teams, "add", texts.team_template_new),
        (Page::About, "head/which/version", texts.version),
        (Page::About, "about/rows/license", texts.license),
        (Page::About, "notices", texts.work_of_others),
    ];
    let at = |page, name: &str, line: Option<String>| Place { page, name: name.to_owned(), line };
    let pages = Page::ALL.map(|it| at(it, it.name(texts), None));
    let fixed = fixed.map(|(page, line, name)| at(page, name, Some(line.to_owned())));
    let accounts = app.accounts.iter().map(|it| at(Page::Agents, &it.name, Some(format!("all/{}", it.id))));
    let projects = overview::projects(app).into_iter();
    let projects = projects.map(|it| at(Page::Projects, &it.name, Some(format!("rows/{}", it.id))));
    let keys =
        shortcuts::names(texts).map(|(key, name)| at(Page::Shortcuts, name, Some(format!("rows/{key}"))));
    pages.into_iter().chain(fixed).chain(accounts).chain(projects).chain(keys).collect()
}

/// Where the search leads to.
#[cfg(test)]
pub fn lines(app: &App, texts: &Texts) -> Vec<(Page, String)> {
    places(app, texts).into_iter().filter_map(|it| Some((it.page, it.line?))).collect()
}

/// What fits the words, or nothing while there are none.
fn found(app: &App, texts: &Texts) -> Vec<Place> {
    let search = app.page_search.text.to_lowercase();
    let words: Vec<_> = search.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let mut places = places(app, texts);
    places.retain(|it| {
        let name = it.name.to_lowercase();
        words.iter().all(|word| name.contains(word))
    });
    places
}

impl App {
    fn go_to_setting(&mut self, page: Page, line: Option<String>, tx: &mut Tx) {
        self.show_page(page);
        if let Some(line) = line {
            tx.scroll_into_view(line);
        }
    }

    fn search_key(&mut self, key: &KeyEvent, texts: &Texts, tx: &mut Tx) -> bool {
        match key.key {
            Key::Escape if !self.page_search.text.is_empty() => self.page_search = TextEdit::new(""),
            Key::Enter => {
                if let Some(it) = found(self, texts).into_iter().next() {
                    self.go_to_setting(it.page, it.line, tx);
                }
            }
            _ => return false,
        }
        true
    }
}

/// Stands where the sidebar's lists are otherwise.
pub fn navigation(app: &App, page: Page, look: &Look) -> El {
    let texts = look.texts;
    let back = crate::sidebar::line(&icons::ARROW_LEFT, look.texts.back, false, look);
    let signed = |it: Page, name: &str, chosen| crate::sidebar::line(it.sign(), name, chosen, look);
    let searching = !app.page_search.text.trim().is_empty();
    let pages = Kind::ALL.into_iter().filter(|_| !searching).flat_map(|kind| {
        let heading = row()
            .key(format!("kind-{kind:?}"))
            .w_full()
            .h(size::ROW)
            .px(10.0)
            .pt(6.0)
            .center_y()
            .child(text(kind.name(texts)).font(font::SMALL_MEDIUM).color(look.theme.frame_muted));
        let pages = Page::ALL.into_iter().filter(move |it| it.kind() == kind).map(|it| {
            signed(it, it.name(texts), it == page)
                .key(format!("{it:?}"))
                .on_press(move |app: &mut App| app.show_page(it))
        });
        // The first kind needs no word above it: it follows the search directly.
        (kind != Kind::General).then_some(heading).into_iter().chain(pages).collect::<Vec<_>>()
    });
    let found = found(app, texts);
    let nothing = (searching && found.is_empty()).then(|| {
        row()
            .key("nothing")
            .h(size::ROW)
            .px(10.0)
            .center_y()
            .child(text(texts.nothing_found).font(font::UI).color(look.theme.frame_muted))
    });
    let hits = found.into_iter().enumerate().map(|(at, it)| {
        let Place { page, name, line } = it;
        signed(page, &name, false)
            .key(format!("hit-{at}"))
            .help(page.name(texts))
            .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_setting(page, line.clone(), tx))
    });
    let field = TextInput::new(&app.page_search)
        .plain()
        .label(texts.search_settings)
        .placeholder(texts.search_settings)
        .width(None)
        .on_edit(|app: &mut App| &mut app.page_search)
        .on_key_preview(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| app.search_key(key, texts, tx))
        .build(&look.theme.kit)
        .key(SEARCH);
    let text = field;
    let field = row()
        .key("search")
        .w_full()
        .h(size::ROW)
        .pl(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(look.theme.frame_hover)
        .child(icon(&icons::SEARCH, 14.0).color(look.theme.frame_muted).a11y_hidden())
        .child(row().key("text").grow(1.0).min_w(0.0).child(text));
    // One stop for Tab, at the page that is shown. The arrows go on from there.
    let list = col()
        .key("pages")
        .w_full()
        .gap(2.0)
        .role("list")
        .label(texts.settings)
        .focus_group()
        .focus_group_active(format!("{page:?}"))
        .children(pages)
        .children(hits)
        .children(nothing);
    col().gap(10.0).child(back.key("back").on_press(|app: &mut App| app.page = None)).child(field).child(list)
}

/// `room` is how wide the page may get.
pub fn page(app: &App, page: Page, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let name = page.name(look.texts);
    let rows = match page {
        Page::Appearance => appearance(app, look, room.min(WIDTH) - 48.0, layer),
        Page::Agents => agents::page(app, look, room.min(WIDE) - 48.0),
        Page::Usage => usage::page(app, look, room.min(WIDTH) - 48.0),
        Page::SourceControl => machine::source_control(app, look),
        Page::Environments => machine::environments(app, look, layer),
        Page::Mcp => crate::mcp::page(app, look),
        Page::Teams => crate::templates::page(app, look),
        Page::Projects => preparing::page(app, look),
        Page::Notices => notices::page(app, look),
        Page::Shortcuts => shortcuts::page(app, look),
        Page::Storage => storage::page(app, look, room.min(WIDTH) - 48.0, layer),
        Page::About => about::page(app, look),
    };
    // The program says its name itself.
    let title = (page != Page::About)
        .then(|| text(name).key("name").font(font::TITLE).color(look.theme.text).px(2.0).pb(16.0));
    // A list with details beside it needs more room than a column of lines.
    let width = if page == Page::Agents { WIDE } else { WIDTH };
    let content = col().key("content").w_full().max_w(width).shrink().children(title).children(rows);
    col()
        .key("settings")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(row().key("bar").w_full().h(size::HEADER).window_drag())
        .child(
            col()
                .key("page")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(row().key("place").w_full().px(24.0).pt(8.0).pb(48.0).justify_center().child(content)),
        )
}

fn appearance(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let sizes = SIZES.map(|it| format!("{it} %"));
    vec![
        // It comes first, so that whoever cannot read this finds it.
        group(
            look,
            "speech",
            None,
            vec![setting(
                look,
                "language",
                texts.any_language,
                None,
                &[texts.like_system, texts.german, texts.english],
                (Some(now.language as usize), Some(0)),
                |app, choice, _| app.settings.language = LANGUAGES[choice.min(2)],
            )],
        ),
        group(
            look,
            "looks",
            Some(texts.theme),
            vec![
                setting(
                    look,
                    "brightness",
                    texts.brightness,
                    None,
                    &[texts.like_system, texts.light, texts.dark],
                    (Some(now.brightness as usize), Some(0)),
                    |app, choice, tx| {
                        app.settings.brightness =
                            [Brightness::System, Brightness::Light, Brightness::Dark][choice.min(2)];
                        tx.set_color_scheme(app.settings.scheme());
                    },
                ),
                themes::section(app, look, room - 28.0, layer),
            ],
        ),
        group(
            look,
            "text",
            Some(texts.writing_and_size),
            vec![
                setting(
                    look,
                    "size",
                    texts.size,
                    None,
                    &sizes.each_ref().map(String::as_str),
                    (
                        SIZES.iter().position(|it| *it == now.size),
                        SIZES.iter().position(|it| *it == usual.size),
                    ),
                    |app, choice, tx| {
                        app.settings.size = SIZES[choice.min(SIZES.len() - 1)];
                        app.fit_window(tx);
                    },
                ),
                setting(
                    look,
                    "chat-width",
                    texts.chat_width,
                    None,
                    &[texts.normal, texts.wide],
                    (Some(now.wide.into()), Some(usual.wide.into())),
                    |app, choice, _| app.settings.wide = choice == 1,
                ),
                setting(
                    look,
                    "ligatures",
                    texts.ligatures,
                    Some(texts.ligatures_detail),
                    &[texts.off, texts.on],
                    (Some(now.ligatures.into()), Some(usual.ligatures.into())),
                    |app, choice, _| app.settings.ligatures = choice == 1,
                ),
                font_line(app, Slot::Interface, look, layer),
                font_line(app, Slot::Code, look, layer),
            ],
        ),
        group(
            look,
            "behaviour",
            Some(texts.behaviour),
            vec![
                setting(
                    look,
                    "motion",
                    texts.motion,
                    Some(texts.motion_detail),
                    &[texts.calm, texts.lively],
                    (Some(now.lively.into()), Some(usual.lively.into())),
                    |app, choice, _| app.settings.lively = choice == 1,
                ),
                setting(
                    look,
                    "suggests",
                    texts.next_step,
                    Some(texts.next_step_detail),
                    &[texts.off, texts.on],
                    (Some(now.suggests.into()), Some(usual.suggests.into())),
                    |app, choice, _| app.settings.suggests = choice == 1,
                ),
                setting(
                    look,
                    "switch-on-limit",
                    texts.switch_on_limit,
                    Some(texts.switch_on_limit_detail),
                    &[texts.off, texts.on],
                    (Some(now.switch_on_limit.into()), Some(usual.switch_on_limit.into())),
                    |app, choice, _| app.settings.switch_on_limit = choice == 1,
                ),
            ],
        ),
        group(
            look,
            "list",
            Some(texts.sidebar),
            vec![
                setting(
                    look,
                    "grouping",
                    texts.group_threads,
                    None,
                    &[texts.by_project, texts.by_status],
                    (Some((app.list.grouping == Grouping::Status).into()), Some(0)),
                    |app, choice, _| {
                        app.list.grouping = if choice == 1 { Grouping::Status } else { Grouping::Project };
                    },
                ),
                setting(
                    look,
                    "below",
                    texts.second_line,
                    None,
                    &[texts.nothing_below, texts.branch_below, texts.last_step],
                    (
                        BELOW.iter().position(|it| *it == now.below),
                        BELOW.iter().position(|it| *it == usual.below),
                    ),
                    |app, choice, _| app.settings.below = BELOW[choice.min(BELOW.len() - 1)],
                ),
            ],
        ),
    ]
}

/// Rows that belong together, below what they are about.
pub fn group(look: &Look, key: &str, title: Option<&str>, rows: Vec<El>) -> El {
    let theme = &look.theme;
    let mut parts = Vec::with_capacity(rows.len() * 2);
    for it in rows {
        if !parts.is_empty() {
            let place = format!("line-{}", parts.len());
            parts.push(
                row().key(place).w_full().px(14.0).child(el().key("line").grow(1.0).h(1.0).fill(theme.line)),
            );
        }
        parts.push(it);
    }
    let title =
        title.map(|it| text(it.to_owned()).key("title").font(font::SECTION).color(theme.text).px(2.0));
    col().key(key.to_owned()).w_full().pb(24.0).gap(8.0).children(title).child(panel(look, parts).key("rows"))
}

pub fn setting(
    look: &Look,
    key: &str,
    name: &str,
    detail: Option<&str>,
    choices: &[&str],
    (chosen, usual): (Option<usize>, Option<usize>),
    choose: fn(&mut App, usize, &mut Tx),
) -> El {
    // What was changed can be put back with one press.
    let reset = usual.filter(|it| chosen.is_some_and(|chosen| chosen != *it)).map(|usual| {
        icon_button(look, &icons::ARROW_BACK_UP, look.texts.reset)
            .key("reset")
            .on_press(move |app: &mut App, tx: &mut Tx| choose(app, usual, tx))
    });
    // Nobody reads two words to see whether something is on.
    if *choices == [look.texts.off, look.texts.on] {
        let on = chosen == Some(1);
        let switch = Switch::new(on)
            .key("choice")
            .label(name)
            .hide_label()
            .on_toggle_tx(move |app: &mut App, tx: &mut Tx| choose(app, usize::from(!on), tx))
            .build(&look.theme.kit)
            .min_h(size::TARGET)
            .center_y();
        return line(look, name, detail).key(key.to_owned()).children(reset).child(switch);
    }
    let control = SegmentedControl::new(choices, chosen)
        .key("choice")
        .label(name)
        .fit()
        .look(look.theme.segmented())
        .on_pick(choose)
        .build(&look.theme.kit);
    line(look, name, detail).key(key.to_owned()).children(reset).child(control)
}

/// The font in itself, and a way back to the one that comes with Crucible.
fn font_line(app: &App, slot: Slot, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let (key, name, chosen) = match slot {
        Slot::Interface => ("font", texts.font_interface, app.settings.font),
        Slot::Code => ("code-font", texts.font_code, app.settings.code_font),
    };
    let reset = chosen.0.map(|_| {
        icon_button(look, &icons::ARROW_BACK_UP, texts.reset).key("reset").on_press(
            move |app: &mut App, tx: &mut Tx| {
                match slot {
                    Slot::Interface => app.settings.font = crate::typefaces::Typeface::default(),
                    Slot::Code => app.settings.code_font = crate::typefaces::Typeface::default(),
                }
                app.apply_typefaces(tx);
            },
        )
    });
    line(look, name, None)
        .key(key.to_owned())
        .children(reset)
        .child(crate::typefaces::choice(app, slot, look, layer))
}

/// The same behind a picture.
pub fn led(picture: El, line: El) -> El {
    row().w_full().center_y().pl(16.0).child(picture).child(line.key("line").w(0.0).grow(1.0))
}

/// A name with something about it below, and room for a control at the end.
/// The room the words of a line keep at most beside what is on it: short ones keep all of theirs, longer ones go on
/// in new lines.
const MIN_WORDS: f32 = 160.0;

pub fn line(look: &Look, name: &str, detail: Option<&str>) -> El {
    let theme = &look.theme;
    let detail = detail.map(|it| {
        text(it.to_owned()).key("detail").font(font::SMALL).color(theme.muted).wrap().wrap_anywhere()
    });
    // The words keep room for themselves: where the control beside them does not fit as well, it goes below them.
    let words = rune::text::measure(name, &[], font::UI, None).0.ceil();
    row().w_full().min_h(48.0).px(14.0).py(10.0).gap(12.0).center_y().flex_wrap().child(
        col()
            .key("about")
            .grow(1.0)
            .min_w(words.min(MIN_WORDS))
            .child(text(name.to_owned()).key("name").font(font::UI).color(theme.text).wrap())
            .children(detail),
    )
}

/// A choice between a few things: in one row where they fit in `room`, else as chips that wrap onto more rows, so
/// that no name is cut off.
pub fn choice(
    look: &Look,
    key: &str,
    label: &str,
    names: &[&str],
    at: usize,
    room: f32,
    pick: impl Fn(&mut App, usize) + Clone + 'static,
) -> El {
    let theme = &look.theme;
    let need: f32 = names
        .iter()
        .map(|it| rune::text::measure(it, &[], font::UI_MEDIUM, None).0.ceil() + 26.0)
        .sum::<f32>()
        + 4.0;
    if need <= room {
        return rune_kit::SegmentedControl::new(names, Some(at))
            .key(key.to_owned())
            .label(label)
            .fit()
            .look(theme.segmented())
            .on_pick(move |app: &mut App, at, _| pick(app, at))
            .build(&theme.kit);
    }
    let options: Vec<(&str, Option<usize>)> = names.iter().map(|it| (*it, None)).collect();
    crucible_kit::chips(look, label, &options, at, move |at| {
        let pick = pick.clone();
        move |app: &mut App| pick(app, at)
    })
    .key(key.to_owned())
}
