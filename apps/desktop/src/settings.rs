//! What the user can set about the window, and the page for it. Its navigation takes the sidebar's place.

use crucible_kit::{Look, Texts, panel};
use crucible_theme::{font, icons, size};
use rune::{ColorScheme, El, Icon, ScrollSpec, Spring, Tx, col, el, row, text};
use rune_kit::{SegmentedControl, Switch};
use serde::{Deserialize, Serialize};

use crate::agents;
use crate::app::App;
use crate::notices::{self, Wanted};
use crate::overview::{Below, Grouping};
use crate::preparing;
use crate::shortcuts;
use crate::storage;
use crate::themes::{self, Choice};

/// Every size on offer, in percent.
const SIZES: [u16; 4] = [90, 100, 110, 125];
const BELOW: [Below; 3] = [Below::Nothing, Below::Branch, Below::Step];
const WIDTH: f32 = 680.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub brightness: Brightness,
    pub theme: Choice,
    /// How large everything is, in percent.
    pub size: u16,
    /// Lines of the chat may get longer.
    pub wide: bool,
    pub lively: bool,
    /// Code shows signs such as `!=` as one.
    pub ligatures: bool,
    pub below: Below,
    /// Gigabytes. With less free space, or more build folders in one project, the sidebar says so.
    pub least_free: u64,
    pub most_builds: u64,
    pub notices: Wanted,
    /// The empty field says what could come next.
    pub suggests: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            brightness: Brightness::System,
            theme: Choice::default(),
            size: 100,
            wide: false,
            lively: false,
            ligatures: false,
            below: Below::default(),
            least_free: 50,
            most_builds: 50,
            notices: Wanted::default(),
            suggests: true,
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
    Agents,
    Projects,
    Notices,
    Shortcuts,
    Storage,
}

impl Page {
    const ALL: [Self; 6] =
        [Self::Appearance, Self::Agents, Self::Projects, Self::Notices, Self::Shortcuts, Self::Storage];

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Appearance => texts.appearance,
            Self::Agents => texts.agents,
            Self::Projects => texts.projects,
            Self::Notices => texts.notices,
            Self::Shortcuts => texts.shortcuts,
            Self::Storage => texts.storage,
        }
    }

    /// Of its sign, so that it is found without reading.
    fn hue(self) -> f32 {
        match self {
            Self::Appearance => 300.0,
            Self::Agents => 50.0,
            Self::Projects => 235.0,
            Self::Notices => 25.0,
            Self::Shortcuts => 185.0,
            Self::Storage => 150.0,
        }
    }

    fn sign(self) -> &'static Icon {
        match self {
            Self::Appearance => &icons::PALETTE,
            Self::Agents => &icons::ROBOT,
            Self::Projects => &icons::FOLDER,
            Self::Notices => &icons::BELL,
            Self::Shortcuts => &icons::KEYBOARD,
            Self::Storage => &icons::DATABASE,
        }
    }
}

impl App {
    pub fn toggle_settings(&mut self) {
        self.page = if self.page.is_some() { None } else { Some(Page::default()) };
    }

    pub fn show_page(&mut self, page: Page) {
        self.page = Some(page);
        self.waiting_shortcut = None;
        if page == Page::Storage {
            self.measure_storage();
        }
    }
}

/// Stands where the sidebar's lists are otherwise.
pub fn navigation(page: Page, look: &Look) -> El {
    let back = crate::sidebar::line(&icons::ARROW_LEFT, look.texts.back, false, look);
    let pages = Page::ALL.into_iter().map(|it| {
        crate::sidebar::signed(it.sign(), look.theme.hue(it.hue()), it.name(look.texts), it == page, look)
            .key(format!("{it:?}"))
            .on_press(move |app: &mut App| app.show_page(it))
    });
    col()
        .child(back.key("back").on_press(|app: &mut App| app.page = None))
        .child(col().key("pages").w_full().pt(12.0).gap(2.0).children(pages))
}

pub fn page(app: &App, page: Page, look: &Look, layer: &mut Vec<El>) -> El {
    let name = page.name(look.texts);
    let rows = match page {
        Page::Appearance => appearance(app, look, layer),
        Page::Agents => agents::page(app, look),
        Page::Projects => preparing::page(app, look),
        Page::Notices => notices::page(app, look),
        Page::Shortcuts => shortcuts::page(app, look),
        Page::Storage => storage::page(app, look, layer),
    };
    let title = text(name).key("name").font(font::UI_MEDIUM).color(look.theme.text);
    let content = col().key("content").w_full().max_w(WIDTH).shrink().children(rows);
    col()
        .key("settings")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(
            row()
                .key("bar")
                .w_full()
                .h(size::HEADER)
                .px(24.0)
                .justify_center()
                .center_y()
                .window_drag()
                .child(row().key("place").w_full().max_w(WIDTH).px(14.0).child(title)),
        )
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

fn appearance(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now) = (look.texts, app.settings);
    let sizes = SIZES.map(|it| format!("{it} %"));
    vec![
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
                    Some(now.brightness as usize),
                    |app, choice, tx| {
                        app.settings.brightness =
                            [Brightness::System, Brightness::Light, Brightness::Dark][choice.min(2)];
                        tx.set_color_scheme(app.settings.scheme());
                    },
                ),
                themes::section(app, look, layer),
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
                    SIZES.iter().position(|it| *it == now.size),
                    |app, choice, _| app.settings.size = SIZES[choice.min(SIZES.len() - 1)],
                ),
                setting(
                    look,
                    "chat-width",
                    texts.chat_width,
                    None,
                    &[texts.normal, texts.wide],
                    Some(now.wide.into()),
                    |app, choice, _| app.settings.wide = choice == 1,
                ),
                setting(
                    look,
                    "ligatures",
                    texts.ligatures,
                    Some(texts.ligatures_detail),
                    &[texts.off, texts.on],
                    Some(now.ligatures.into()),
                    |app, choice, _| app.settings.ligatures = choice == 1,
                ),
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
                    Some(now.lively.into()),
                    |app, choice, _| app.settings.lively = choice == 1,
                ),
                setting(
                    look,
                    "suggests",
                    texts.next_step,
                    Some(texts.next_step_detail),
                    &[texts.off, texts.on],
                    Some(now.suggests.into()),
                    |app, choice, _| app.settings.suggests = choice == 1,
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
                    Some((app.list.grouping == Grouping::Status).into()),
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
                    BELOW.iter().position(|it| *it == now.below),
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
        title.map(|it| text(it.to_owned()).key("title").font(font::UI_MEDIUM).color(theme.text).px(14.0));
    col().key(key.to_owned()).w_full().pb(24.0).gap(8.0).children(title).child(panel(look, parts).key("rows"))
}

pub fn setting(
    look: &Look,
    key: &str,
    name: &str,
    detail: Option<&str>,
    choices: &[&str],
    chosen: Option<usize>,
    choose: fn(&mut App, usize, &mut Tx),
) -> El {
    // Nobody reads two words to see whether something is on.
    if *choices == [look.texts.off, look.texts.on] {
        let on = chosen == Some(1);
        let switch = Switch::new(on)
            .key("choice")
            .label(name)
            .hide_label()
            .flat()
            .on_toggle_tx(move |app: &mut App, tx: &mut Tx| choose(app, usize::from(!on), tx))
            .build(&look.theme.kit);
        return line(look, name, detail).key(key.to_owned()).child(switch);
    }
    let control = SegmentedControl::new(choices, chosen)
        .key("choice")
        .label(name)
        .fit()
        .on_pick(choose)
        .build(&look.theme.kit);
    line(look, name, detail).key(key.to_owned()).child(control)
}

/// The same behind a picture.
pub fn led(picture: El, line: El) -> El {
    row().w_full().center_y().pl(16.0).child(picture).child(line.key("line").w(0.0).grow(1.0))
}

/// A name with something about it below, and room for a control at the end.
pub fn line(look: &Look, name: &str, detail: Option<&str>) -> El {
    let theme = &look.theme;
    let detail = detail.map(|it| {
        text(it.to_owned()).key("detail").font(font::SMALL).color(theme.muted).wrap().wrap_anywhere()
    });
    row().w_full().min_h(48.0).px(14.0).py(10.0).gap(12.0).center_y().child(
        col()
            .key("about")
            .grow(1.0)
            .min_w(0.0)
            .child(text(name.to_owned()).key("name").font(font::UI).color(theme.text).wrap())
            .children(detail),
    )
}
