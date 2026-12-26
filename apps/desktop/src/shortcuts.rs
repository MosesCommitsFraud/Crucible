//! What the keyboard does. The commands, their usual keys and when these work follow T3 Code, see
//! tools/licenses.toml; the user changes them on a page of the settings or in a file.

mod condition;
mod page;
mod rules;
mod when;

use std::time::Duration;

use crucible_kit::Texts;
use crucible_proto::{Answer, BrowserInput};
use rune::{Chord, ChordKey, ChordMod, Key, KeyEvent, KeyPlatform, Keybind, Tx};

pub use page::{Binding, page};
pub use rules::Shortcuts;

use crate::app::App;
use crate::choice::Of;
use crate::palette::View;
use crate::picker::{Wish, efforts_of};
use crate::settings::Page;
use crate::tabs::Tab;
use crate::terminals::Spot;
use crate::usage::{Period, Topic};
use crate::way::Board;

/// Keys and when they work, or always if that is empty.
type Usual = &'static [(&'static str, &'static str)];

/// The parts of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Navigation,
    Threads,
    Composer,
    Terminal,
    Preview,
    Appearance,
    Other,
}

impl Area {
    pub const ALL: [Self; 7] = [
        Self::Navigation,
        Self::Threads,
        Self::Composer,
        Self::Terminal,
        Self::Preview,
        Self::Appearance,
        Self::Other,
    ];

    pub fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Navigation => texts.keys_navigation,
            Self::Threads => texts.threads,
            Self::Composer => texts.keys_composer,
            Self::Terminal => texts.terminal,
            Self::Preview => texts.keys_preview,
            Self::Appearance => texts.appearance,
            Self::Other => texts.keys_other,
        }
    }
}

macro_rules! shortcuts {
    ($($name:ident $id:literal $area:ident $text:ident [$($usual:expr),*];)*) => {
        /// What a key can do.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Shortcut {
            $($name,)*
            /// Opens one of the first nine threads.
            Jump(u8),
            /// Takes one of the first nine models in the open list.
            Take(u8),
        }

        const NAMED: &[Shortcut] = &[$(Shortcut::$name,)*];

        impl Shortcut {
            /// How it is called in the file.
            pub fn id(self) -> &'static str {
                const JUMPS: [&str; 9] = [
                    "thread.jump.1", "thread.jump.2", "thread.jump.3", "thread.jump.4", "thread.jump.5",
                    "thread.jump.6", "thread.jump.7", "thread.jump.8", "thread.jump.9",
                ];
                const TAKES: [&str; 9] = [
                    "modelPicker.jump.1", "modelPicker.jump.2", "modelPicker.jump.3",
                    "modelPicker.jump.4", "modelPicker.jump.5", "modelPicker.jump.6",
                    "modelPicker.jump.7", "modelPicker.jump.8", "modelPicker.jump.9",
                ];
                match self {
                    $(Self::$name => $id,)*
                    Self::Jump(number) => JUMPS[usize::from(number.clamp(1, 9)) - 1],
                    Self::Take(number) => TAKES[usize::from(number.clamp(1, 9)) - 1],
                }
            }

            pub fn area(self) -> Area {
                match self {
                    $(Self::$name => Area::$area,)*
                    Self::Jump(_) => Area::Threads,
                    Self::Take(_) => Area::Composer,
                }
            }

            pub fn name(self, texts: &Texts) -> String {
                match self {
                    $(Self::$name => texts.$text.to_owned(),)*
                    Self::Jump(number) => format!("{} {number}", texts.key_jump),
                    Self::Take(number) => format!("{} {number}", texts.key_take_model),
                }
            }

            fn usual(self) -> Usual {
                const JUMPS: [Usual; 9] = [
                    &[("mod+1", JUMP)], &[("mod+2", JUMP)], &[("mod+3", JUMP)],
                    &[("mod+4", JUMP)], &[("mod+5", JUMP)], &[("mod+6", JUMP)],
                    &[("mod+7", JUMP)], &[("mod+8", JUMP)], &[("mod+9", JUMP)],
                ];
                const TAKES: [Usual; 9] = [
                    &[("mod+1", PICKS)], &[("mod+2", PICKS)], &[("mod+3", PICKS)],
                    &[("mod+4", PICKS)], &[("mod+5", PICKS)], &[("mod+6", PICKS)],
                    &[("mod+7", PICKS)], &[("mod+8", PICKS)], &[("mod+9", PICKS)],
                ];
                match self {
                    $(Self::$name => &[$($usual),*],)*
                    Self::Jump(number) => JUMPS[usize::from(number.clamp(1, 9)) - 1],
                    Self::Take(number) => TAKES[usize::from(number.clamp(1, 9)) - 1],
                }
            }
        }
    };
}

const JUMP: &str = "!modelPickerOpen";
const PICKS: &str = "modelPickerOpen";
const PAGE: &str = "previewFocus";
/// A shell needs these keys itself.
const NO_SHELL: &str = "!terminalFocus";
const SHELL: &str = "terminalFocus";
const USAGE: &str = "usagePageOpen";

shortcuts! {
    NextArea "workspace.focusNext" Navigation key_next_area [("f6", ""), ("mod+f6", "")];
    PreviousArea "workspace.focusPrevious" Navigation key_previous_area [("shift+f6", ""), ("mod+shift+f6", "")];
    Back "navigation.back" Navigation key_back [("mod+[", NO_SHELL)];
    Forward "navigation.forward" Navigation key_forward [("mod+]", NO_SHELL)];
    Palette "commandPalette.toggle" Navigation key_palette [("mod+k", NO_SHELL)];
    OpenEditor "editor.openFavorite" Navigation key_editor [("mod+o", "")];
    Files "files.toggle" Navigation key_files [("mod+e", NO_SHELL)];
    GoToFile "filePicker.toggle" Navigation key_go_to_file [("mod+p", NO_SHELL)];
    NextProject "project.next" Navigation key_next_project [("mod+alt+down", "")];
    PreviousProject "project.previous" Navigation key_previous_project [("mod+alt+up", "")];
    FindContents "projectSearch.toggle" Navigation key_find_contents [("mod+shift+f", NO_SHELL)];
    CloseRight "rightPanel.close" Navigation key_close_right [("mod+w", NO_SHELL)];
    NewRight "rightPanel.new" Navigation key_new_right [("mod+t", "rightPanelOpen && !terminalFocus")];
    RightPanel "rightPanel.toggle" Navigation key_right [("mod+alt+b", "")];
    ReopenClosed "view.reopenClosed" Navigation key_reopen_closed [("mod+shift+t", "")];
    MaximizeRight "rightPanel.toggleMaximized" Navigation key_maximize_right [("mod+alt+e", "")];
    Settings "settings.toggle" Navigation key_settings [("mod+comma", "")];
    Sidebar "sidebar.toggle" Navigation key_sidebar [("mod+b", "")];
    Info "threadPanel.toggle" Threads key_info [("mod+shift+b", NO_SHELL)];
    Find "chat.find" Threads key_find [("mod+f", "!terminalFocus && !previewFocus")];
    NewThread "chat.new" Threads key_new [("mod+n", NO_SHELL), ("mod+shift+o", NO_SHELL)];
    NewHere "chat.newLocal" Threads key_new_here [("mod+shift+n", NO_SHELL)];
    NewFree "chat.newWithoutProject" Threads key_new_free [("mod+alt+n", NO_SHELL)];
    NextMessage "message.next" Threads key_next_message [("alt+down", NO_SHELL)];
    PreviousMessage "message.previous" Threads key_previous_message [("alt+up", NO_SHELL)];
    Allow "request.allow" Threads key_allow [("mod+enter", "requestPending")];
    Deny "request.deny" Threads key_deny [("mod+shift+backspace", "requestPending")];
    NextThread "thread.next" Threads key_next_thread [("mod+shift+]", ""), ("ctrl+tab", "")];
    Pin "thread.pin" Threads key_pin [("mod+shift+p", NO_SHELL)];
    PreviousThread "thread.previous" Threads key_previous_thread [("mod+shift+[", ""), ("ctrl+shift+tab", "")];
    NextRecent "thread.recent.next" Threads key_next_recent [];
    PreviousRecent "thread.recent.previous" Threads key_previous_recent [];
    TurnRead "thread.toggleRead" Threads key_turn_read [];
    Retitle "thread.regenerateTitle" Threads key_retitle [];
    CopyThread "thread.copyReference" Threads key_copy_thread [("mod+shift+c", NO_SHELL)];
    Undo "thread.undo" Threads key_undo [("mod+z", "!terminalFocus && !editableFocus")];
    Settle "thread.settle" Threads key_settle [("mod+shift+s", NO_SHELL)];
    Stop "thread.stop" Threads key_stop [
        ("escape", "!terminalFocus && !previewFocus && (!editableFocus || (composerFocus && composerEmpty))")
    ];
    CopyNumber "pullRequest.copyNumber" Threads key_copy_number [("mod+shift+k", NO_SHELL)];
    SendQueued "thread.steerQueuedMessage" Composer key_send_queued [("mod+shift+enter", "!terminalFocus")];
    EditQueued "thread.editQueuedMessage" Composer key_edit_queued [("alt+up", "composerFocus")];
    Host "composer.host" Composer key_host [("mod+shift+h", NO_SHELL)];
    NextHost "composer.cycleHost" Composer key_next_host [];
    Workspace "composer.workspace" Composer key_workspace [("mod+shift+x", NO_SHELL)];
    SharedTree "composer.previousWorktree" Composer key_shared_tree [("mod+shift+l", NO_SHELL)];
    Branches "composer.branch" Composer key_branches [("mod+shift+g", NO_SHELL)];
    Mode "composer.mode" Composer key_mode [("mod+shift+a", NO_SHELL)];
    Effort "composer.effort" Composer key_effort [("mod+shift+e", NO_SHELL)];
    LessEffort "composer.decreaseEffort" Composer key_less_effort
        [("ctrl+shift+,", "!terminalFocus && !previewFocus && (!editableFocus || composerFocus)")];
    MoreEffort "composer.increaseEffort" Composer key_more_effort
        [("ctrl+shift+.", "!terminalFocus && !previewFocus && (!editableFocus || composerFocus)")];
    SendOther "composer.sendAlternate" Composer key_send_other
        [("mod+enter", "composerFocus && turnRunning")];
    SendBehind "composer.sendBackground" Composer key_send_behind
        [("mod+enter", "composerFocus && draftThreadRoute"), ("mod+alt+enter", "composerFocus && draftThreadRoute")];
    SendAndNew "composer.sendAndNewThread" Composer key_send_and_new
        [("mod+alt+enter", "composerFocus && !draftThreadRoute")];
    SendAndNext "composer.sendAndNextThread" Composer key_send_and_next
        [("mod+enter", "composerFocus && !draftThreadRoute && !turnRunning")];
    Cite "chat.citeSelection" Composer key_cite [];
    Stash "composer.stash" Composer key_stash [("mod+s", NO_SHELL)];
    Dictate "composer.dictation" Composer key_dictate [("mod+shift+d", NO_SHELL)];
    Model "modelPicker.toggle" Composer key_model [("mod+shift+m", NO_SHELL)];
    PreviousProvider "modelPicker.previousProvider" Composer key_previous_provider [("mod+shift+up", PICKS)];
    NextProvider "modelPicker.nextProvider" Composer key_next_provider [("mod+shift+down", PICKS)];
    CloseTerminal "terminal.close" Terminal key_terminal_close [("mod+w", SHELL)];
    NewTerminal "terminal.new" Terminal key_terminal_new [("mod+n", SHELL)];
    NextTerminal "terminal.next" Terminal key_terminal_next [
        ("ctrl+alt+]", "terminalFocus && !isMac"),
        ("super+shift+]", "terminalFocus && isMac")
    ];
    PreviousTerminal "terminal.previous" Terminal key_terminal_previous [
        ("ctrl+alt+[", "terminalFocus && !isMac"),
        ("super+shift+[", "terminalFocus && isMac")
    ];
    SplitBeside "terminal.split" Terminal key_terminal_split_beside [("mod+d", SHELL)];
    SplitTerminal "terminal.splitVertical" Terminal key_terminal_split [("mod+shift+d", SHELL)];
    Terminal "terminal.toggle" Terminal key_terminal [("mod+j", "")];
    Changes "diff.toggle" Preview key_changes [("mod+d", NO_SHELL)];
    Save "file.save" Preview key_save [("mod+s", "filesOpen && !terminalFocus && !composerFocus")];
    Browser "preview.toggle" Preview key_browser [("mod+shift+j", "")];
    FindInPage "preview.find" Preview find_in_page [("mod+f", PAGE)];
    ReloadPage "preview.refresh" Preview key_reload_page [("mod+r", PAGE)];
    PageAddress "preview.focusUrl" Preview key_page_address [("mod+l", PAGE)];
    // Without Shift too, where the plus needs it.
    PageLarger "preview.zoomIn" Preview key_page_larger [("mod+=", PAGE), ("mod+plus", PAGE)];
    PageSmaller "preview.zoomOut" Preview key_page_smaller [("mod+minus", PAGE)];
    PageSize "preview.resetZoom" Preview key_page_size [("mod+0", PAGE)];
    Brightness "appearance.cycle" Appearance key_brightness [("mod+alt+shift+a", NO_SHELL)];
    Theme "theme.select" Appearance key_theme [("mod+alt+a", NO_SHELL)];
    ThemeEditor "themeEditor.toggle" Appearance key_theme_editor [("mod+alt+shift+t", "")];
    Larger "zoom.in" Appearance key_larger [("mod+plus", "!previewFocus"), ("mod+=", "!previewFocus")];
    Smaller "zoom.out" Appearance key_smaller [("mod+minus", "!previewFocus")];
    NormalSize "zoom.reset" Appearance key_normal_size [("mod+0", "!previewFocus")];
    Usage "usage.open" Other key_usage [("mod+u", NO_SHELL)];
    UsageCost "usage.cost" Other key_usage_cost [("c", USAGE)];
    UsageTokens "usage.tokens" Other key_usage_tokens [("t", USAGE)];
    UsageLimits "usage.limits" Other key_usage_limits [("l", USAGE)];
    UsageDay "usage.period.day" Other key_usage_day [("mod+shift+1", USAGE)];
    UsageWeek "usage.period.week" Other key_usage_week [("mod+shift+2", USAGE)];
    // macOS takes screenshots with the usual ones.
    UsageMonth "usage.period.month" Other key_usage_month [
        ("mod+shift+3", "usagePageOpen && !isMac"),
        ("mod+alt+3", "usagePageOpen && isMac")
    ];
    UsageQuarter "usage.period.quarter" Other key_usage_quarter [
        ("mod+shift+4", "usagePageOpen && !isMac"),
        ("mod+alt+4", "usagePageOpen && isMac")
    ];
}

impl Shortcut {
    const COUNT: usize = NAMED.len() + 18;
    pub const ALL: [Self; Self::COUNT] = {
        let mut all = [Self::Jump(1); Self::COUNT];
        let mut at = 0;
        while at < NAMED.len() {
            all[at] = NAMED[at];
            at += 1;
        }
        let mut number = 1;
        while number <= 9 {
            all[NAMED.len() + number - 1] = Self::Jump(number as u8);
            all[NAMED.len() + number + 8] = Self::Take(number as u8);
            number += 1;
        }
        all
    };

    pub fn of(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.id() == id)
    }

    /// By the name it was kept under until the end of 2026.
    fn former(name: &str) -> Option<Self> {
        Some(match name {
            "palette" => Self::Palette,
            "new_thread" => Self::NewThread,
            "settle" => Self::Settle,
            "settings" => Self::Settings,
            "sidebar" => Self::Sidebar,
            "changes" => Self::Changes,
            "files" => Self::Files,
            "terminal" => Self::Terminal,
            "split_terminal" => Self::SplitTerminal,
            "find" => Self::Find,
            "find_contents" => Self::FindContents,
            "save" => Self::Save,
            "larger" => Self::Larger,
            "smaller" => Self::Smaller,
            "normal_size" => Self::NormalSize,
            "next_project" => Self::NextProject,
            "previous_project" => Self::PreviousProject,
            "next_message" => Self::NextMessage,
            "previous_message" => Self::PreviousMessage,
            "allow" => Self::Allow,
            "deny" => Self::Deny,
            _ => return None,
        })
    }

    pub fn works(self, app: &App) -> bool {
        match self {
            Self::Changes | Self::Files | Self::GoToFile | Self::FindContents | Self::Info => {
                app.open.is_some()
            }
            Self::Terminal => app.terminal_place().is_some(),
            Self::RightPanel | Self::Browser | Self::Pin => app.open.is_some(),
            Self::OpenEditor => app.own_folder().is_some(),
            Self::CloseRight | Self::NewRight | Self::MaximizeRight => app.beside(),
            Self::SplitTerminal | Self::SplitBeside => app.can_split(),
            Self::CloseTerminal | Self::NewTerminal | Self::NextTerminal | Self::PreviousTerminal => {
                app.shown_terminal().is_some()
            }
            Self::Settle => app.can_settle(),
            Self::ReopenClosed => !app.closed_tabs.is_empty() && app.palette.is_none(),
            Self::Undo => app.can_undo() && app.palette.is_none() && app.picker.is_none(),
            Self::CopyThread => app.reference().is_some(),
            Self::NextRecent | Self::PreviousRecent => app.palette.is_none(),
            Self::TurnRead => {
                let thread = app.thread();
                thread.is_some_and(|it| it.unread || app.can_mark_unread(it.id))
            }
            Self::Retitle => app.open.is_some() && app.writer(Wish::Writer).is_some(),
            Self::Stop => app.open.is_some() && app.chat.working() && !app.covered() && !app.list.marks.any(),
            Self::Back => app.can_go_to_last(),
            Self::Forward => app.can_go_to_next(),
            Self::CopyNumber => app.number_at_hand().is_some(),
            Self::Host | Self::NextHost => !app.covered() && !crate::run_on::places(app).is_empty(),
            Self::PreviousProvider | Self::NextProvider | Self::Take(_) => app.lists_models(),
            Self::ReloadPage
            | Self::FindInPage
            | Self::PageAddress
            | Self::PageLarger
            | Self::PageSmaller
            | Self::PageSize => app.browser.has_page(),
            Self::Find => {
                app.looks_beside()
                    || app.looks_at_chat()
                    || matches!(app.board, Some(Board::Pulls | Board::Issues))
            }
            Self::Save => app.beside() && app.panel.shown.is_files(),
            Self::NextProject | Self::PreviousProject => !app.state.projects.is_empty(),
            Self::NextMessage | Self::PreviousMessage => app.looks_at_chat(),
            Self::Allow | Self::Deny => app.decides().is_some(),
            Self::SendQueued => app.first_waiting().is_some(),
            Self::EditQueued => app.last_waiting().is_some(),
            Self::Cite => app.can_cite(),
            Self::SendBehind => app.open.is_none() && app.can_send(),
            Self::SendOther => app.sends_and_goes() && app.chat.working(),
            Self::SendAndNew => app.sends_and_goes(),
            Self::SendAndNext => app.sends_and_goes() && !app.chat.working(),
            Self::LessEffort | Self::MoreEffort => {
                app.page.is_none() && app.palette.is_none() && !efforts_of(app).is_empty()
            }
            Self::Model | Self::Effort | Self::Mode | Self::Stash => {
                app.page.is_none() && app.palette.is_none()
            }
            Self::Dictate => app.can_dictate(),
            Self::Workspace => app.starts_somewhere(),
            Self::Branches => app.starts_somewhere() && app.shared_tree().is_none(),
            Self::SharedTree => app.starts_somewhere() && app.previous_tree().is_some(),
            _ => true,
        }
    }

    /// Whether it is done again and again while its keys are held. Everything else happens once.
    fn goes_on(self) -> bool {
        matches!(
            self,
            Self::NextArea
                | Self::PreviousArea
                | Self::Back
                | Self::Forward
                | Self::NextMessage
                | Self::PreviousMessage
                | Self::NextRecent
                | Self::PreviousRecent
                | Self::NextTerminal
                | Self::PreviousTerminal
                | Self::Larger
                | Self::Smaller
                | Self::PageLarger
                | Self::PageSmaller
        )
    }

    pub fn run(self, app: &mut App, tx: &mut Tx) {
        match self {
            Self::Palette => app.toggle_palette(tx),
            Self::GoToFile => app.go_to_file(tx),
            Self::NewThread => app.ask_where(tx),
            Self::NewHere => {
                app.new_thread(None);
                app.write(tx);
            }
            Self::NewFree => app.new_free_thread(tx),
            Self::CopyThread => app.copy_reference(tx),
            Self::NextRecent => app.look_at_recent(true, tx),
            Self::PreviousRecent => app.look_at_recent(false, tx),
            Self::TurnRead => {
                if let Some(thread) = app.open {
                    app.turn_read(thread);
                }
            }
            Self::Retitle => {
                if let Some(thread) = app.open {
                    app.write_title(thread);
                }
            }
            Self::Theme => app.open_palette(Some(View::Themes), tx),
            Self::ThemeEditor => app.toggle_theme_editor(),
            Self::Settle => app.settle_open(),
            Self::Undo => app.undo(),
            Self::Pin => {
                if let Some(thread) = app.open {
                    app.pin(thread);
                }
            }
            Self::Stop => app.stop(),
            Self::NextArea => app.step_area(true, tx),
            Self::PreviousArea => app.step_area(false, tx),
            Self::Back => app.go_to_last(),
            Self::Forward => app.go_to_next(),
            Self::CopyNumber => {
                if let Some(number) = app.number_at_hand() {
                    let number = format!("#{number}");
                    tx.copy(number.clone());
                    app.say_copied(app.spoken().number_copied, number);
                }
            }
            Self::Host => app.open_places(tx),
            Self::NextHost => app.next_place_to_run(),
            Self::PreviousProvider => app.next_provider(true, tx),
            Self::NextProvider => app.next_provider(false, tx),
            Self::Take(number) => app.take_model(usize::from(number) - 1),
            Self::FindInPage => app.find_in_page(tx),
            Self::ReloadPage => app.browser.send(&BrowserInput::Reload),
            Self::PageAddress => tx.focus(crate::browser::ADDRESS, false),
            Self::PageLarger => app.zoom_page(Some(true)),
            Self::PageSmaller => app.zoom_page(Some(false)),
            Self::PageSize => app.zoom_page(None),
            Self::NextThread => app.step_thread(true, tx),
            Self::PreviousThread => app.step_thread(false, tx),
            Self::Jump(number) => app.open_numbered(usize::from(number) - 1, tx),
            Self::Info => app.toggle_info(),
            Self::OpenEditor => app.open_folder(tx),
            Self::Settings => app.toggle_settings(),
            Self::Usage if app.page == Some(Page::Usage) => app.close_settings(),
            Self::Usage => app.show_page(Page::Usage),
            Self::UsageCost => app.show_usage(Topic::Cost, tx),
            Self::UsageTokens => app.show_usage(Topic::Tokens, tx),
            Self::UsageLimits => app.show_usage(Topic::Limits, tx),
            Self::UsageDay => app.show_period(Period::Day),
            Self::UsageWeek => app.show_period(Period::Week),
            Self::UsageMonth => app.show_period(Period::Month),
            Self::UsageQuarter => app.show_period(Period::Quarter),
            Self::Sidebar => app.toggle_sidebar(),
            Self::RightPanel => app.toggle_beside(),
            Self::CloseRight => app.close_shown(),
            Self::NewRight => app.ask_for_surface(),
            Self::ReopenClosed => app.reopen_closed(tx),
            Self::MaximizeRight => app.toggle_maximized(),
            Self::Changes => app.toggle_tab(Tab::Changes),
            Self::Files => app.toggle_tab(Tab::Files),
            Self::Browser => app.toggle_browser(),
            Self::Terminal => app.toggle_terminal(tx),
            Self::NewTerminal => {
                let spot = app.terminals_at_hand().unwrap_or(Spot::Below);
                app.open_terminal(None, spot, tx);
            }
            Self::CloseTerminal => {
                if let Some(id) = app.shown_terminal().map(|it| it.id) {
                    app.close_terminal(id);
                }
            }
            Self::NextTerminal => app.step_terminal(true, tx),
            Self::PreviousTerminal => app.step_terminal(false, tx),
            Self::SplitTerminal | Self::SplitBeside => {
                if let Some(spot) = app.terminals_at_hand() {
                    app.split_terminal(spot, self == Self::SplitTerminal, tx);
                }
            }
            Self::Model if app.lists_models() => app.picker = None,
            Self::Model => app.pick(tx),
            Self::Effort if app.picker.is_some() && !app.lists_models() => app.picker = None,
            Self::Effort => app.pick_effort(tx),
            Self::LessEffort => app.step_effort(false),
            Self::MoreEffort => app.step_effort(true),
            Self::Mode => app.toggle_modes(tx),
            Self::Workspace => app.toggle_folders(tx),
            Self::Branches => app.toggle_choice(Of::Branches, tx),
            Self::SharedTree => {
                app.share_tree();
                app.write(tx);
            }
            Self::SendBehind => app.send_behind(tx),
            Self::SendOther => app.send_as(app.delivery(true)),
            Self::SendQueued => app.first_waiting().into_iter().for_each(|it| app.send_now(it)),
            Self::SendAndNew => app.send_and_new(tx),
            Self::SendAndNext => app.send_and_next(),
            Self::Cite => app.cite(tx),
            Self::Stash => app.stash_draft(tx),
            Self::Dictate => app.press_voice(tx),
            Self::Find if app.looks_beside() => app.find_beside(tx),
            Self::Find if app.board == Some(Board::Pulls) => app.search_pulls(tx),
            Self::Find if app.board == Some(Board::Issues) => app.search_issues(tx),
            Self::Find => app.chat.find(tx),
            Self::FindContents => app.find_contents(tx),
            Self::Save => app.save_files(),
            Self::Brightness => app.settings.brightness = app.settings.brightness.next(),
            Self::Larger | Self::Smaller | Self::NormalSize => {
                match self {
                    Self::Larger => app.settings.resize(true),
                    Self::Smaller => app.settings.resize(false),
                    _ => app.settings.size = 100,
                }
                app.fit_window(tx);
            }
            Self::NextProject => app.step_project(true, tx),
            Self::PreviousProject => app.step_project(false, tx),
            Self::EditQueued => {
                if let Some(turn) = app.last_waiting() {
                    app.edit_queued(turn, tx);
                }
            }
            Self::NextMessage => app.chat.step_message(true, tx),
            Self::PreviousMessage => app.chat.step_message(false, tx),
            Self::Allow => app.decide(Answer::Allow),
            Self::Deny => app.decide(Answer::Deny { reason: String::new() }),
        }
    }
}

impl Shortcuts {
    /// One by one and in the user's language.
    pub fn keycaps(&self, of: Shortcut, texts: &Texts) -> Option<Vec<String>> {
        Some(caps_of(self.keys(of)?, texts))
    }

    /// In one piece and in the user's language. macOS writes signs, which need none.
    pub fn said(&self, of: Shortcut, texts: &Texts) -> Option<String> {
        said_of(&self.keys(of)?.into(), texts)
    }
}

/// Keys in one piece and in the user's language.
pub fn said_of(keys: &Keybind, texts: &Texts) -> Option<String> {
    if KeyPlatform::current() == KeyPlatform::Mac {
        Some(keys.label())
    } else {
        Some(caps(keys, texts)?.join("+"))
    }
}

/// What was pressed, as it is written down.
pub fn pressed(key: &KeyEvent, tx: &Tx) -> Option<Chord> {
    let mac = KeyPlatform::current() == KeyPlatform::Mac;
    let mods = key.mods;
    let base = |it: char| tx.key_base().unwrap_or(it);
    let main = match &key.key {
        Key::Text(text) if text == " " => ChordKey::Char(' '),
        Key::Text(text) => ChordKey::Char(base(text.chars().next()?)),
        Key::Command(char) => ChordKey::Char(base(*char)),
        Key::Function(number) => ChordKey::Function(*number),
        Key::Enter => ChordKey::Enter,
        Key::Tab => ChordKey::Tab,
        Key::Escape => ChordKey::Escape,
        Key::Backspace => ChordKey::Backspace,
        Key::Delete => ChordKey::Delete,
        Key::Insert => ChordKey::Insert,
        Key::Home => ChordKey::Home,
        Key::End => ChordKey::End,
        Key::PageUp => ChordKey::PageUp,
        Key::PageDown => ChordKey::PageDown,
        Key::Left => ChordKey::Left,
        Key::Right => ChordKey::Right,
        Key::Up => ChordKey::Up,
        Key::Down => ChordKey::Down,
        _ => return None,
    };
    let with = [
        (mods.cmd, ChordMod::Primary),
        (mods.ctrl && mac, ChordMod::Ctrl),
        (mods.logo && !mac, ChordMod::Super),
        (mods.alt, ChordMod::Alt),
        (mods.shift, ChordMod::Shift),
    ];
    Some(with.into_iter().filter(|it| it.0).fold(Chord::new(main), |chord, it| chord.with(it.1)))
}

impl App {
    /// Does what the keys mean here. The last rule that fits counts.
    pub fn shortcut_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let fits = |it: &&rules::Rule| {
            it.keys.matches_tx(key, tx)
                && it.when.as_ref().is_none_or(|it| it.holds(&|name| self.knows(name, tx)))
                && it.of.works(self)
                // Programs such as tmux begin their own keys with it.
                && !(it.of == Shortcut::Sidebar && key.mods.ctrl && self.in_terminal())
        };
        let Some(found) = self.shortcuts.all().rev().find(fits).map(|it| it.of) else { return false };
        if tx.key_repeat() && !found.goes_on() {
            return true;
        }
        self.recents.held = key.mods.ctrl;
        found.run(self, tx);
        true
    }

    /// Whether these keys go on or back in the list of recent threads.
    pub fn steps_recent(&self, key: &KeyEvent, tx: &Tx) -> Option<bool> {
        let of =
            self.shortcuts.all().rev().filter(|it| it.keys.matches_tx(key, tx)).find_map(|it| match it.of {
                Shortcut::NextRecent => Some(true),
                Shortcut::PreviousRecent => Some(false),
                _ => None,
            });
        of.or((key.key == Key::Tab).then_some(!key.mods.shift))
    }

    /// Whether something lies above the chat that the keys are about.
    pub fn covered(&self) -> bool {
        self.page.is_some() || self.palette.is_some() || self.board.is_some()
    }

    /// Of the pull request or issue in front of the user.
    fn number_at_hand(&self) -> Option<u64> {
        match self.board {
            _ if self.page.is_some() => None,
            Some(Board::Pulls) => self.pulls.viewing.map(|it| it.1),
            Some(Board::Issues) => self.issues.viewing.map(|it| it.1),
            // The thread lies behind it.
            Some(_) => None,
            None => self.shown_pull().map(|it| it.number),
        }
    }

    /// The parts of the window that are there now, in the order the keyboard goes through them.
    pub fn areas(&self) -> Vec<&'static str> {
        let there = [
            ("sidebar", crate::sidebar::shown(self)),
            ("settings", self.page.is_some()),
            // A new thread is nothing but its composer.
            (
                if self.open.is_some() { "talk" } else { "chat" },
                self.page.is_none() && (self.open.is_some() || self.covered()),
            ),
            ("composer", self.board.is_none() && !self.covered()),
            (
                "info",
                self.page.is_none() && self.open.is_some() && self.roomy.get() && crate::info::shown(self),
            ),
            ("panel", self.page.is_none() && self.beside()),
            ("drawer-place", self.page.is_none() && self.shows_terminal()),
        ];
        there.into_iter().filter(|it| it.1).map(|it| it.0).collect()
    }

    /// Before something else takes the keyboard, from where one may want to go on.
    pub fn keep_area(&mut self, tx: &Tx) {
        self.area = self.areas().into_iter().find(|it| tx.focus_within(it));
    }

    /// Puts the keyboard into the next part of the window, or the one before.
    pub fn step_area(&mut self, on: bool, tx: &mut Tx) {
        let (areas, before) = (self.areas(), self.area.take());
        let at = areas.iter().position(|it| tx.focus_within(it));
        let at = at.or_else(|| areas.iter().position(|it| Some(*it) == before));
        let next = match at {
            Some(at) if on => (at + 1) % areas.len(),
            Some(at) => (at + areas.len() - 1) % areas.len(),
            None if on => 0,
            None => areas.len() - 1,
        };
        match areas[next] {
            "composer" => self.write(tx),
            "drawer-place" => tx.focus_when_shown_in("drawer-place", crucible_terminal::SCREEN, false),
            // It may be gone by now.
            area => match self.last_in.get(area).and_then(|it| it.rsplit_once('/')) {
                Some((within, key)) => {
                    tx.focus_in_path(within, key, true);
                    self.returning = Some((area, 3));
                    tx.wake_after(Duration::from_millis(16));
                }
                None => tx.focus_next_in(area, true),
            },
        }
    }

    /// Whether these keys are those of a shortcut, wherever the keyboard is.
    pub fn means(&self, key: &KeyEvent, of: Shortcut, tx: &Tx) -> bool {
        self.shortcuts.all().any(|it| it.of == of && it.keys.matches_tx(key, tx))
    }

    /// Before a terminal gets its keys, those that are meant for the window while one has the keyboard.
    pub fn terminal_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        self.in_terminal() && self.palette.is_none() && self.shortcut_key(key, tx)
    }

    pub fn in_terminal(&self) -> bool {
        let signing = self.agents.signing.as_ref().and_then(|it| it.pane.as_ref());
        self.seen.focused().is_some() || signing.is_some_and(|it| it.1.is_focused())
    }

    /// See [`when::KNOWN`].
    fn knows(&self, name: &str, tx: &Tx) -> bool {
        let beside = self.beside();
        match name {
            "true" | "isDesktop" => true,
            "isMac" => KeyPlatform::current() == KeyPlatform::Mac,
            "terminalFocus" => self.in_terminal(),
            "terminalOpen" => self.shows_terminal(),
            "previewOpen" => beside && self.panel.shown.is_browser(),
            "previewFocus" => tx.focus_within("browser"),
            "filesOpen" => beside && self.panel.shown.is_files(),
            "rightPanelOpen" => beside,
            "composerFocus" => tx.focus_within("composer"),
            "composerEmpty" => self.draft().text.trim().is_empty(),
            // What was just put away comes back first, even from a field.
            "editableFocus" => tx.text_focused() && !self.claims_undo(),
            "modelPickerOpen" => self.lists_models(),
            "threadOpen" => self.open.is_some(),
            "draftThreadRoute" => self.open.is_none(),
            "turnRunning" => self.open.is_some() && self.chat.working(),
            "requestPending" => self.decides().is_some(),
            "settingsOpen" => self.page.is_some_and(|it| it != Page::Usage),
            // Its plain letters are for the page alone, not for what lies above it.
            "usagePageOpen" => {
                let covered = self.palette.is_some() || self.spending.open.is_some() || tx.text_focused();
                self.page == Some(Page::Usage) && !covered
            }
            _ => false,
        }
    }
}

fn caps_of(keys: Chord, texts: &Texts) -> Vec<String> {
    caps(&keys.into(), texts).unwrap_or_default()
}

/// The keys of a shortcut, one by one and in the user's language.
pub fn caps(keys: &Keybind, texts: &Texts) -> Option<Vec<String>> {
    let keys = keys.chords().first()?.keycaps_on(KeyPlatform::current());
    let named = |it: String| match it.as_str() {
        "Ctrl" => texts.key_ctrl.to_owned(),
        "Shift" => texts.key_shift.to_owned(),
        "Enter" => texts.key_enter.to_owned(),
        "Space" => texts.key_space.to_owned(),
        "Backspace" => texts.key_backspace.to_owned(),
        "Delete" => texts.key_delete.to_owned(),
        "Insert" => texts.key_insert.to_owned(),
        "Home" => texts.key_home.to_owned(),
        "End" => texts.key_end.to_owned(),
        "Page Up" => texts.key_page_up.to_owned(),
        "Page Down" => texts.key_page_down.to_owned(),
        _ => it,
    };
    Some(keys.into_iter().map(named).collect())
}

/// What can be looked for, with the keys of the lines. Those without usual keys have no line of their own.
pub fn names(texts: &Texts) -> impl Iterator<Item = (String, String)> {
    let listed = Shortcut::ALL.into_iter().filter(|it| !it.usual().is_empty());
    listed.map(|it| (page::key_of(it), it.name(texts)))
}
