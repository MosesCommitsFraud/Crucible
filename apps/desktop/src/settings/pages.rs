//! The pages of the settings, in the order and the groups of DevBench.

use crucible_kit::{Look, Texts};
use crucible_theme::icons;
use rune::{El, Icon, TextEdit};

use super::{archive, browser, chat, diffs, general, looks, projects, providers, repos, threads, trees};
use crate::app::App;
use crate::{about, access, environments, licenses, local, shortcuts, usage};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Page {
    #[default]
    General,
    Appearance,
    Chat,
    Voice,
    Diffs,
    Shortcuts,
    Agents,
    Mcp,
    Threads,
    Browser,
    Machines,
    Teams,
    Projects,
    SourceControl,
    Storage,
    Environments,
    Access,
    Secrets,
    About,
    /// Whose work is in Crucible. The page about it leads there.
    Licenses,
    Archive,
    /// The graphics cards and models of this computer. The palette and the search lead there.
    Local,
    /// Stands alone, without the list of the others.
    Usage,
}

/// What the pages are sorted by in the list. Room between them tells them apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Group {
    General,
    Agents,
    Code,
    Connections,
    Program,
}

impl Group {
    pub(super) const ALL: [Self; 5] =
        [Self::General, Self::Agents, Self::Code, Self::Connections, Self::Program];
}

impl Page {
    /// In the order of the list.
    pub const ALL: [Self; 20] = [
        Self::General,
        Self::Appearance,
        Self::Chat,
        Self::Voice,
        Self::Diffs,
        Self::Shortcuts,
        Self::Agents,
        Self::Mcp,
        Self::Threads,
        Self::Browser,
        Self::Machines,
        Self::Teams,
        Self::Projects,
        Self::SourceControl,
        Self::Storage,
        Self::Environments,
        Self::Access,
        Self::Secrets,
        Self::About,
        Self::Archive,
    ];

    /// The page that leads to it, which the list shows in its place.
    pub(super) fn above(self) -> Option<Self> {
        (self == Self::Licenses).then_some(Self::About)
    }

    pub(super) fn group(self) -> Group {
        match self {
            Self::General | Self::Appearance | Self::Chat | Self::Voice | Self::Diffs | Self::Shortcuts => {
                Group::General
            }
            Self::Agents
            | Self::Mcp
            | Self::Threads
            | Self::Browser
            | Self::Machines
            | Self::Teams
            | Self::Usage => Group::Agents,
            Self::Projects | Self::SourceControl | Self::Storage => Group::Code,
            Self::Environments | Self::Access | Self::Secrets | Self::Local => Group::Connections,
            Self::About | Self::Licenses | Self::Archive => Group::Program,
        }
    }

    pub fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::General => texts.general,
            Self::Appearance => texts.appearance,
            Self::Chat => texts.chat_page,
            Self::Voice => texts.voice_page,
            Self::Diffs => texts.diffs_page,
            Self::Shortcuts => texts.shortcuts,
            Self::Agents => texts.providers,
            Self::Mcp => texts.part_tools,
            Self::Threads => texts.threads,
            Self::Browser => texts.browser,
            Self::Machines => texts.machines,
            Self::Teams => texts.team_templates,
            Self::Projects => texts.projects,
            Self::SourceControl => texts.source_control,
            Self::Storage => texts.worktrees,
            Self::Environments => texts.environments,
            Self::Access => texts.remote_access,
            Self::Secrets => texts.secrets_page,
            Self::Local => texts.local_models,
            Self::About => texts.about_page,
            Self::Licenses => texts.open_licenses,
            Self::Archive => texts.archive_page,
            Self::Usage => texts.usage,
        }
    }

    pub fn sign(self) -> &'static Icon {
        match self {
            Self::General => &icons::SETTINGS_2,
            Self::Appearance => &icons::PALETTE,
            Self::Chat => &icons::MESSAGE_SQUARE_TEXT,
            Self::Voice => &icons::MIC,
            Self::Diffs => &icons::FILE_DIFF,
            Self::Shortcuts => &icons::KEYBOARD,
            Self::Agents => &icons::AGENT,
            Self::Mcp => &icons::PLUG,
            Self::Threads => &icons::MESSAGES_SQUARE,
            Self::Browser => &icons::WORLD,
            Self::Machines => &icons::HARD_DRIVE,
            Self::Teams => &icons::GIT_FORK,
            Self::Projects => &icons::PANELS_TOP_LEFT,
            Self::SourceControl => &icons::GIT_BRANCH,
            Self::Storage => &icons::FOLDER_TREE,
            Self::Environments => &icons::SERVER,
            Self::Access => &icons::SHIELD_CHECK,
            Self::Secrets => &icons::KEY_ROUND,
            Self::Local => &icons::CHIP,
            Self::About | Self::Licenses => &icons::INFO_CIRCLE,
            Self::Archive => &icons::ARCHIVE,
            Self::Usage => &icons::USAGE,
        }
    }

    /// `room` is how wide its rows are, and `high` how high the window is.
    pub(super) fn rows(
        self,
        app: &App,
        look: &Look,
        (room, high): (f32, f32),
        layer: &mut Vec<El>,
    ) -> Vec<El> {
        match self {
            Self::General => general::page(app, look, layer),
            Self::Appearance => looks::page(app, look, room, layer),
            Self::Chat => chat::page(app, look, layer),
            Self::Voice => super::voice::page(app, look, layer),
            Self::Diffs => diffs::page(app, look, layer),
            Self::Shortcuts => shortcuts::page(app, look, room, layer),
            Self::Agents => providers::page(app, look, room, high, layer),
            Self::Mcp => super::tools::page(app, look, layer),
            Self::Threads => threads::page(app, look, layer),
            Self::Browser => browser::page(app, look, layer),
            Self::Machines => crate::hosts::page(app, look, layer),
            Self::Teams => crate::templates::page(app, look),
            Self::Projects => projects::page(app, look, layer),
            Self::SourceControl => repos::page(app, look, layer),
            Self::Storage => trees::page(app, look, room, layer),
            Self::Environments => environments::page(app, look, room, layer),
            Self::Access => access::page(app, look, layer),
            Self::Secrets => super::secrets::page(app, look, layer),
            Self::Local => local::page(app, look, layer),
            Self::About => about::page(app, look, layer),
            Self::Licenses => licenses::page(app, look),
            Self::Archive => archive::page(app, look, high, layer),
            Self::Usage => usage::page(app, look, room, layer),
        }
    }
}

impl App {
    pub fn toggle_settings(&mut self) {
        if self.page.is_some() {
            self.close_settings();
        } else {
            self.show_page(Page::default());
            self.page_list = true;
            self.page_stepped = false;
        }
    }

    pub fn close_settings(&mut self) {
        self.page = None;
        self.binding = Default::default();
        self.stop_searching_settings();
        self.picks.clear();
    }

    pub(super) fn stop_searching_settings(&mut self) {
        (self.page_search, self.page_hit, self.page_searching) = (TextEdit::new(""), 0, false);
    }

    pub fn show_page(&mut self, page: Page) {
        if self.page.is_none() {
            self.stop_searching_settings();
        }
        // Only what follows on a step of the user moves.
        self.page_stepped = self.page.replace(page).is_some();
        (self.page_list, self.agents.step) = (false, false);
        self.jumped = None;
        self.binding = Default::default();
        self.picks.clear();
        self.popped = None;
        self.archive = Default::default();
        self.licenses = Default::default();
        if matches!(page, Page::Threads | Page::Agents | Page::SourceControl | Page::Storage | Page::Secrets)
        {
            self.ask_writing();
        }
        match page {
            Page::Voice => self.look_at_voice(),
            Page::Threads => {
                self.sort_laters();
                self.ask_machine();
                self.ask_upkeep();
            }
            Page::Storage => self.measure_storage(),
            Page::Agents => {
                self.agents.placed.clear();
                self.fields_known();
                self.look_at_extensions();
                self.ask_care(false);
                self.ask_secret_stores();
                self.ask_quotas();
            }
            Page::Usage => {
                self.ask_spent();
                self.ask_year(false);
            }
            // It says what reads from each account.
            Page::Secrets => {
                self.ask_secret_stores();
                self.look_at_services();
                self.ask_quotas();
                self.ask_hosts();
            }
            Page::SourceControl => {
                self.ask_forges();
                self.look_at_services();
            }
            Page::Environments | Page::Access | Page::Local => self.ask_machine(),
            Page::Mcp => {
                self.look_at_mcp();
                self.find_mcp();
                self.look_at_troubles();
                self.ask_machine();
            }
            Page::Browser => {
                self.write_browser_wishes();
                self.ask_tool_groups();
            }
            Page::Machines => {
                self.ask_hosts();
                self.ask_vms();
            }
            Page::Teams => self.look_at_templates(),
            _ => {}
        }
    }

    fn ask_quotas(&self) {
        if let Some(link) = &self.link {
            link.quotas(None, crucible_proto::Call::Quotas { read: false });
        }
    }
}
