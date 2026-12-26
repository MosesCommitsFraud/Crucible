//! The tabs that were closed last, to open them again. After DevBench, see tools/licenses.toml.

use crucible_proto::{Cookies, ThreadId};
use rune::Tx;
use serde::{Deserialize, Serialize};

use super::Tab;
use crate::app::App;
use crate::browser::View;

const MOST: usize = 20;

/// Newest first.
pub type Closed = Vec<Gone>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gone {
    thread: ThreadId,
    tab: Tab,
    /// Where a page was and how it was looked at. It gets another id when it is opened again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page: Option<(String, View)>,
}

impl App {
    /// Before the user closes them. Terminals have ended, and private pages leave no trace.
    pub(super) fn remember_closed(&mut self, tabs: &[Tab]) {
        let Some(thread) = self.open else { return };
        let private = self.profile_beside() == Cookies::Incognito;
        // The one in sight comes back first.
        let (shown, others): (Vec<_>, Vec<_>) = tabs.iter().partition(|it| **it == self.panel.shown);
        for tab in others.into_iter().chain(shown) {
            let page = match tab {
                Tab::New | Tab::Browser | Tab::Terminal(_) => continue,
                Tab::Page(_) if private => continue,
                Tab::Page(id) => match self.browser.page_of(id.text(), self.settings.browsing.view()) {
                    Some(it) => Some(it),
                    None => continue,
                },
                _ => None,
            };
            self.closed_tabs.retain(|it| (it.thread, it.tab) != (thread, tab));
            self.closed_tabs.insert(0, Gone { thread, tab, page });
        }
        self.closed_tabs.truncate(MOST);
    }

    /// Opens the tab that was closed last, in its thread.
    pub fn reopen_closed(&mut self, tx: &mut Tx) {
        let Some(at) = self.closed_tabs.iter().position(|it| self.comes_back(it)) else { return };
        let Gone { thread, tab, page } = self.closed_tabs.remove(at);
        self.open(thread);
        match page {
            Some((url, view)) => {
                self.open_in_browser(url, tx);
                self.browser.next = Some(view);
            }
            None => self.show_tab(tab, tx),
        }
    }

    /// It is not open again yet, and what it showed is still there.
    fn comes_back(&self, it: &Gone) -> bool {
        let there = |thread: ThreadId| self.state.threads.contains_key(&thread);
        let whole = !matches!(it.tab, Tab::Thread(thread) if !there(thread));
        let panel =
            if self.open == Some(it.thread) { Some(&self.panel) } else { self.panels.get(&it.thread) };
        let open = panel.is_some_and(|panel| panel.open && panel.at(it.tab).is_some());
        there(it.thread) && whole && !open
    }
}
