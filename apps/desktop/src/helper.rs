//! A subagent that its agent keeps to itself, in a tab: what is known of its work, only to read.

use crucible_chat::{Access, Agent, Around, Chat, GUTTER, transcript};
use crucible_kit::{Look, duration, so_far};
use crucible_proto::{ItemId, ToolState};
use crucible_theme::{font, icons, size};
use rune::{El, col, icon, row, spacer, text};

use crate::app::App;
use crate::tabs::Tab;
use crate::view::CHAT;
use crate::{emblem, sidebar};

/// Its bar is as high as this at least.
const BAR: f32 = 48.0;

pub struct Helper {
    pub chat: Chat,
    /// Whose work that is.
    shown: Option<ItemId>,
}

impl Default for Helper {
    fn default() -> Self {
        Self { chat: Chat::named("helper-transcript"), shown: None }
    }
}

const HELPER: Access<App> = Access {
    says_status: true,
    read: |app| &app.helper.chat,
    write: |app| &mut app.helper.chat,
    can_go_back: |_| false,
    can_branch_off: |_| false,
    can_rewind: |_, _| false,
    can_fork: |_, _| false,
    can_reply: |_| false,
    shows_changes: |_| false,
    ..CHAT
};

impl App {
    pub fn open_helper(&mut self, item: ItemId) {
        self.show_beside(Tab::Helper(item));
    }

    /// Whether this subagent works in the background.
    fn goes_on(&self, item: ItemId) -> bool {
        self.thread().is_some_and(|it| it.background.iter().any(|it| self.helper_of(it) == Some(item)))
    }

    /// Those of the open thread. One in the background is at work, though its call was answered.
    pub fn at_work<'a>(&self, mut agents: Vec<Agent<'a>>) -> Vec<Agent<'a>> {
        let background = self.thread().map_or(&[][..], |it| &it.background);
        for agent in &mut agents {
            if let Some(task) = background.iter().find(|it| it.call.as_deref() == Some(agent.call)) {
                agent.goes_on(Some(task.since), self.now);
            }
        }
        agents
    }

    /// Takes over what is new of the one in the tab that is shown.
    pub fn look_at_helper(&mut self) {
        let Tab::Helper(item) = self.panel.shown else { return };
        let Some(thread) = self.open.filter(|_| self.beside()) else { return };
        if self.helper.shown != Some(item) {
            self.helper.chat.clear();
            self.helper.shown = Some(item);
        }
        if let Some(work) = self.chat.of_agent(item, self.goes_on(item)) {
            self.helper.chat.show(thread, work);
        }
    }
}

pub fn pane(app: &App, item: ItemId, look: &Look) -> El {
    let page = col().key("helper").w_full().grow(1.0).min_h(0.0);
    let agent = app.chat.agent(item, app.now).into_iter().collect();
    let Some(agent) = app.at_work(agent).pop() else {
        return page.child(text(look.texts.no_subagents).key("gone").font(font::UI).padding(16.0));
    };
    let around = Around { before: from(app, look), after: None };
    page.child(transcript(&app.helper.chat, look, app.now, app.panel_width(), HELPER, around))
        .child(bar(app, &agent, look))
}

/// Stands where one would write, for it takes no messages.
fn bar(app: &App, agent: &Agent<'_>, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let account = app.thread().and_then(|it| app.account_of(it));
    let state = match agent.state {
        ToolState::Running => texts.says_working,
        ToolState::Failed => texts.failed,
        ToolState::Cancelled => texts.cancelled,
        ToolState::Done => texts.todo_done,
    };
    let lasted = if agent.state == ToolState::Running { so_far } else { duration };
    let took = agent.took.map(|it| format!(" · {}", lasted(texts, it))).unwrap_or_default();
    let quiet = |it: String| text(it).font(font::UI).color(t.muted_foreground);
    let name = account.map(|it| text(it.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground));
    let bar = row()
        .key("bar")
        .w_full()
        .max_w(look.chat)
        .min_h(BAR)
        .pl(20.0)
        .pr(16.0)
        .gap(12.0)
        .center_y()
        .radius(size::CARD_RADIUS)
        .children(account.map(|it| emblem::agent(&it.provider, look, size::ICON)))
        .children(name.map(|it| it.truncate().shrink()))
        .child(quiet(format!("{state}{took}")).key("state").truncate().shrink())
        .child(spacer())
        .child(quiet(texts.runs_on_its_own.to_owned()).key("alone"));
    row().key("dock").w_full().px(GUTTER).pb(20.0).justify_center().child(bar.shrink())
}

fn from(app: &App, look: &Look) -> Option<El> {
    let (t, of) = (&look.theme.t, app.thread()?);
    let word = |it: &str, ink| text(it.to_owned()).font(font::CHAT).color(ink);
    let title = word(sidebar::title_of(of, look), t.muted_foreground.alpha(0.7)).truncate().shrink();
    let line = row().key("from").w_full().px(6.0).py(6.0).gap(10.0).center_y();
    let line = line.child(icon(&icons::AGENT, size::ICON).color(t.icon_muted).a11y_hidden());
    Some(line.child(word(look.texts.subagent_of, t.muted_foreground)).child(title))
}
