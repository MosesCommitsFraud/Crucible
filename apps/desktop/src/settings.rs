//! What the user can set about the window, and the page for it. Its navigation takes the sidebar's place.

use crucible_kit::{Look, Texts};
use crucible_proto::Account;
use crucible_theme::{Named, Rgb, font, icons, size};
use rune::{Color, ColorScheme, Cursor, El, ScrollSpec, Spring, Tx, col, icon, row, spacer, text};
use rune_kit::SegmentedControl;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::overview::Grouping;
use crate::storage;

/// Every size on offer, in percent.
const SIZES: [u16; 4] = [90, 100, 110, 125];
const WIDTH: f32 = 680.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub brightness: Brightness,
    pub theme: Named,
    /// How large everything is, in percent.
    pub size: u16,
    /// Lines of the chat may get longer.
    pub wide: bool,
    pub lively: bool,
    /// Gigabytes. With less free space, or more build folders in one project, the sidebar says so.
    pub least_free: u64,
    pub most_builds: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            brightness: Brightness::System,
            theme: Named::default(),
            size: 100,
            wide: false,
            lively: false,
            least_free: 50,
            most_builds: 50,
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
    Storage,
}

impl Page {
    const ALL: [Self; 3] = [Self::Appearance, Self::Agents, Self::Storage];

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Appearance => texts.appearance,
            Self::Agents => texts.agents,
            Self::Storage => texts.storage,
        }
    }
}

impl App {
    pub fn toggle_settings(&mut self) {
        self.page = if self.page.is_some() { None } else { Some(Page::default()) };
    }

    pub fn show_page(&mut self, page: Page) {
        self.page = Some(page);
        if page == Page::Storage {
            self.measure_storage();
        }
    }
}

/// Stands where the sidebar's lists are otherwise.
pub fn navigation(page: Page, look: &Look) -> El {
    let back = crate::sidebar::line(&icons::ARROW_LEFT, look.texts.back, false, look);
    let pages = Page::ALL.into_iter().map(|it| {
        crate::sidebar::entry(it.name(look.texts), it == page, look)
            .key(format!("{it:?}"))
            .on_press(move |app: &mut App| app.show_page(it))
    });
    col()
        .child(back.key("back").on_press(|app: &mut App| app.page = None))
        .child(col().key("pages").w_full().pt(12.0).gap(1.0).children(pages))
}

pub fn page(app: &App, page: Page, look: &Look) -> El {
    let name = page.name(look.texts);
    let rows = match page {
        Page::Appearance => appearance(app, look),
        Page::Agents => app.accounts.iter().map(|it| agent(it, look)).collect(),
        Page::Storage => storage::page(app, look),
    };
    let content = col()
        .key("content")
        .w_full()
        .max_w(WIDTH)
        .shrink()
        .child(text(name).key("name").font(font::TITLE).color(look.theme.text).pb(12.0))
        .children(rows);
    col()
        .key("settings")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(row().key("bar").w_full().h(size::HEADER).window_drag())
        .child(
            col().key("page").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(
                row().key("place").w_full().px(24.0).pt(16.0).pb(48.0).justify_center().child(content),
            ),
        )
}

fn appearance(app: &App, look: &Look) -> Vec<El> {
    let (texts, now) = (look.texts, app.settings);
    let sizes = SIZES.map(|it| format!("{it} %"));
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
        themes(app, look),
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
            "motion",
            texts.motion,
            Some(texts.motion_detail),
            &[texts.calm, texts.lively],
            Some(now.lively.into()),
            |app, choice, _| app.settings.lively = choice == 1,
        ),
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
    ]
}

/// Every theme as a small window in its own colours.
fn themes(app: &App, look: &Look) -> El {
    let theme = &look.theme;
    let tiles = Named::ALL.into_iter().map(|it| {
        let (p, chosen) = (it.colors(theme.dark), app.settings.theme == it);
        let name = if it == Named::Monochrome { look.texts.monochrome.into() } else { format!("{it:?}") };
        let bar = |width: f32, color: Rgb| row().w(width).h(4.0).radius(2.0).fill(color.color());
        let card = col()
            .grow(1.0)
            .h_full()
            .radius(5.0)
            .fill(p.card.color())
            .border(1.0, p.line.color())
            .px(8.0)
            .py(8.0)
            .gap(6.0)
            .child(bar(38.0, p.text))
            .child(bar(52.0, p.muted))
            .child(spacer())
            .child(row().w_full().child(spacer()).child(bar(22.0, p.primary).h(10.0).radius(3.0)));
        let window = row()
            .w_full()
            .h(72.0)
            .radius(size::CONTROL_RADIUS)
            .fill(p.frame.color())
            .pt(5.0)
            .pb(5.0)
            .pl(8.0)
            .pr(5.0)
            .gap(7.0)
            .child(col().pt(6.0).gap(6.0).child(bar(16.0, p.text)).child(bar(13.0, p.frame_muted)))
            .child(card);
        col()
            .key(format!("{it:?}"))
            .w(0.0)
            .grow(1.0)
            .gap(6.0)
            .role("radio")
            .label(&name)
            .checked(chosen)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .on_press(move |app: &mut App| app.settings.theme = it)
            .child(
                // The ring keeps its room, so that nothing moves.
                row()
                    .w_full()
                    .px(3.0)
                    .py(3.0)
                    .radius(size::CONTROL_RADIUS + 3.0)
                    .border(1.5, if chosen { theme.text } else { Color::TRANSPARENT })
                    .child(window),
            )
            .child(row().w_full().justify_center().child(
                text(name).font(if chosen { font::UI_MEDIUM } else { font::UI }).color(if chosen {
                    theme.text
                } else {
                    theme.muted
                }),
            ))
    });
    col()
        .key("theme")
        .w_full()
        .py(10.0)
        .gap(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], theme.line)
        .child(text(look.texts.theme).font(font::UI).color(theme.text))
        .child(
            row().key("tiles").w_full().gap(8.0).role("radiogroup").label(look.texts.theme).children(tiles),
        )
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
    let control = SegmentedControl::new(choices, chosen)
        .key("choice")
        .label(name)
        .fit()
        .on_pick(choose)
        .build(&look.theme.kit);
    line(look, name, detail).key(key.to_owned()).child(control)
}

/// A name with something about it below, and room for a control at the end.
pub fn line(look: &Look, name: &str, detail: Option<&str>) -> El {
    let theme = &look.theme;
    let detail = detail.map(|it| {
        text(it.to_owned()).key("detail").font(font::SMALL).color(theme.muted).wrap().wrap_anywhere()
    });
    row()
        .w_full()
        .min_h(52.0)
        .py(10.0)
        .gap(16.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], theme.line)
        .child(
            col()
                .key("about")
                .grow(1.0)
                .min_w(0.0)
                .child(text(name.to_owned()).key("name").font(font::UI).color(theme.text).wrap())
                .children(detail),
        )
}

/// An agent's program as the daemon found it.
fn agent(account: &Account, look: &Look) -> El {
    let theme = &look.theme;
    let state = match (&account.problem, &account.version) {
        (Some(_), _) => None,
        (None, Some(version)) => Some(text(version.clone()).font(font::SMALL).color(theme.muted)),
        (None, None) => Some(text(look.texts.ready).font(font::SMALL).color(theme.muted)),
    };
    let problem = account
        .problem
        .as_ref()
        .map(|_| icon(&icons::ALERT_TRIANGLE, size::ICON).color(theme.error).label(look.texts.failed));
    line(look, &account.name, account.problem.as_deref())
        .key(account.id.clone())
        .child(spacer())
        .children(state.map(|it| it.key("version")))
        .children(problem)
}
