//! The pages of the browser as tabs of the panel. There is one browser for each project, so every thread of it that
//! shows the browser has all of its pages.

use std::sync::Arc;

use crucible_proto::BrowserAct;

use super::{Browsing, View, lock, pointer};
use crate::app::App;
use crate::tabs::{Name, Tab};

impl Browsing {
    /// Where a page is, and how it is looked at.
    /// A tab that nobody changed looks as is `usual`.
    pub fn page_of(&self, id: &str, usual: View) -> Option<(String, View)> {
        let page = self.tabs.iter().find(|it| it.id == id)?;
        Some((page.url.clone(), self.views.get(id).copied().unwrap_or(usual)))
    }

    /// The title of a page, or else where it is from.
    pub fn name_of(&self, id: &str) -> Option<&str> {
        let page = self.tabs.iter().find(|it| it.id == id)?;
        let named = !page.title.trim().is_empty() && page.title != "about:blank";
        let name = if named { &page.title } else { super::visits::host(&page.url) };
        (named || page.url.contains("://")).then_some(name)
    }

    fn has(&self, id: &str) -> bool {
        self.tabs.iter().any(|it| it.id == id)
    }

    /// The one in sight may have come after the others were told.
    fn is_there(&self, id: &str) -> bool {
        self.has(id) || self.fresh.as_deref() == Some(id)
    }

    /// The browser told its pages. One that is being closed may still be among them.
    pub(super) fn take_tabs(&mut self, mut tabs: Vec<crucible_proto::BrowserTab>) {
        self.closing.retain(|it| tabs.iter().any(|tab| tab.id == *it));
        tabs.retain(|it| !self.closing.contains(&it.id));
        if self.shown.as_ref().is_some_and(|shown| tabs.iter().all(|it| it.id != *shown)) {
            self.back_to = self.opener();
        }
        self.tabs = tabs;
        if self.fresh.as_ref().is_some_and(|it| self.has(it)) {
            self.fresh = None;
        }
        if self.shown.as_ref().is_some_and(|it| !self.is_there(it)) {
            self.shown = None;
        }
    }
}

impl Browsing {
    #[cfg(test)]
    pub fn next(&self) -> Option<&str> {
        self.next_page().map(|it| it.id.as_str())
    }

    /// The page that opened the one that is shown.
    fn opener(&self) -> Option<String> {
        let shown = self.tabs.iter().find(|it| Some(&it.id) == self.shown.as_ref())?;
        shown.opener.clone()
    }

    /// The one to show where none is: the one that had opened the last, or else the newest.
    pub(super) fn next_page(&self) -> Option<&crucible_proto::BrowserTab> {
        let opener = self.tabs.iter().find(|it| Some(&it.id) == self.back_to.as_ref());
        opener.or(self.tabs.last())
    }
}

impl App {
    /// The tab of the page that is shown, or else of the browser.
    pub fn page_tab(&self) -> Tab {
        let tabs = &self.panel.tabs;
        let shown = self.browser.shown.as_deref().map(|it| Tab::Page(Name::of(it)));
        let shown = shown.filter(|it| tabs.contains(it));
        shown.or_else(|| tabs.iter().copied().find(|it| it.is_browser())).unwrap_or(Tab::Browser)
    }

    pub fn toggle_browser(&mut self) {
        if self.beside() && self.panel.shown.is_browser() {
            self.close_beside();
        } else {
            self.show_beside(self.page_tab());
        }
    }

    /// Another page, unless the thread has no browser yet.
    pub fn add_page(&mut self) {
        let has = self.panel.tabs.iter().any(|it| matches!(it, Tab::Page(_)));
        self.show_beside(self.page_tab());
        if has {
            self.new_browser_tab();
        }
    }

    /// The same page once more.
    pub fn duplicate_page(&mut self, id: Name) {
        if let Some((url, view)) = self.browser.page_of(id.text(), self.settings.browsing.view()) {
            self.show_beside(self.page_tab());
            self.act_on_browser(BrowserAct::Open { url });
            self.browser.next = Some(view);
        }
    }

    /// The browser came into sight beside the chat.
    pub fn look_into_browser(&mut self) {
        self.open_browser();
        self.follow_pages(false);
    }

    /// Every page has a tab, and none has one that is gone. `begun` says that the pages were not known before.
    pub(super) fn follow_pages(&mut self, begun: bool) {
        let ours = self.browser.listed && self.browser.place == self.browser_place();
        if !ours || !self.panel.tabs.iter().any(|it| it.is_browser()) {
            return;
        }
        let all: Vec<_> = self.browser.tabs.iter().map(|it| it.id.as_str()).collect();
        let all = all.into_iter().chain(self.browser.fresh.as_deref());
        let all: Vec<_> = all.map(|it| Tab::Page(Name::of(it))).collect();
        let tabs = &mut self.panel.tabs;
        let new: Vec<_> = all.iter().filter(|it| !tabs.contains(it)).copied().collect();
        let place = tabs.iter().position(|it| *it == Tab::Browser).unwrap_or(tabs.len());
        tabs.splice(place..place, new);
        let mut gone: Vec<_> =
            tabs.iter().filter(|it| it.is_browser() && !all.contains(it)).copied().collect();
        let left = self.panel.shown.is_browser() && !all.contains(&self.panel.shown);
        if left {
            let shown = self.browser.shown.as_deref().map(|it| Tab::Page(Name::of(it)));
            // Whoever watched a page another one opened is back there once it closes.
            let back = self.browser.back_to.as_deref().map(|it| Tab::Page(Name::of(it)));
            let there = |it: &Tab| all.contains(it);
            let shown = shown.filter(there).or(back.filter(there)).or(all.last().copied());
            // What a browser had that was started anew since then is gone. The user can still go somewhere.
            if let Some(shown) = shown.or_else(|| begun.then_some(Tab::Browser)) {
                self.panel.show(shown);
            }
        }
        if all.is_empty() {
            let waits = self.panel.shown;
            gone.retain(|it| *it != Tab::Browser || waits != Tab::Browser);
        }
        if !gone.is_empty() {
            self.drop_tabs(&gone);
        }
        if let Tab::Page(id) = self.panel.shown
            && self.panel.open
            && self.browser.shown.as_deref() != Some(id.text())
            && self.browser.is_there(id.text())
        {
            self.show_browser_tab(id.text().to_owned());
        }
    }

    /// The page that is shown now is that of the tab, if the panel shows the browser.
    pub(super) fn turn_to_page(&mut self, id: &str) {
        if self.beside() && self.panel.shown.is_browser() {
            if !self.browser.has(id) {
                self.browser.fresh = Some(id.to_owned());
            }
            self.panel.show(Tab::Page(Name::of(id)));
            self.follow_pages(false);
        }
    }

    /// Whether an agent does something in this page right now. It is known of the one that is shown.
    pub fn agent_browses(&self, tab: Tab) -> bool {
        let browsing = &self.browser;
        let shown = matches!(tab, Tab::Page(id) if browsing.shown.as_deref() == Some(id.text()));
        shown
            && !browsing.controlled
            && lock(&browsing.live).agent.is_some_and(|it| it.since.elapsed() < pointer::AT_WORK)
    }

    /// The pages of tabs the user closed end for all threads of the project.
    pub fn end_pages(&mut self, gone: &[Tab]) {
        let pages: Vec<_> =
            gone.iter().filter_map(|it| if let Tab::Page(id) = it { Some(*id) } else { None }).collect();
        if pages.is_empty() {
            return;
        }
        // Another thread's browser may have been shown last.
        self.open_browser();
        // Whoever closes a page another one opened is back there.
        let in_sight = gone.contains(&self.panel.shown).then(|| self.browser.opener()).flatten();
        let back = in_sight.filter(|it| self.browser.has(it) && !pages.iter().any(|page| page.text() == it));
        for page in pages {
            let id = page.text().to_owned();
            let browsing = &mut self.browser;
            browsing.tabs.retain(|it| it.id != id);
            browsing.views.remove(&id);
            browsing.fresh.take_if(|it| *it == id);
            browsing.closing.insert(id.clone());
            if browsing.shown.as_ref() == Some(&id) {
                (browsing.shown, browsing.live, browsing.screening) = (None, Arc::default(), Arc::default());
            }
            self.act_on_browser(BrowserAct::Close { tab: id });
        }
        if let Some(back) = back {
            self.panel.show(Tab::Page(Name::of(&back)));
            self.show_browser_tab(back);
        }
    }
}
