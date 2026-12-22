//! The browser above the chat while the panel does not show it: opened by an agent, or left there when the panel
//! closed.

use std::collections::HashMap;

use crucible_proto::{BrowserAct, Item, ItemKind, ThreadId, ToolState};

use crate::app::App;
use crate::tabs::Tab;

pub mod frame;
pub mod view;

/// The tool agents open pages with. Providers put something of their own before its name.
const OPENS: &str = "browser_open";

/// Where the user put it, and how wide.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float {
    pub at: Option<(f32, f32)>,
    pub width: Option<f32>,
}

#[derive(Default)]
pub struct Floating {
    threads: HashMap<ThreadId, Float>,
    /// What there is to do with it is shown.
    pub ways: bool,
    /// Where it was when the pointer took hold of it.
    held: Option<frame::Frame>,
    /// The last call that opened a page. Its end can be told more than once.
    call: Option<String>,
}

impl App {
    /// The one of the open thread, unless the panel shows the browser.
    pub fn float(&self) -> Option<Float> {
        let docked = self.beside() && self.panel.shown == Tab::Browser;
        self.open.filter(|_| !docked).and_then(|it| self.floating.threads.get(&it)).copied()
    }

    fn change_float(&mut self, change: impl FnOnce(&mut Float)) {
        if let Some(float) = self.open.and_then(|it| self.floating.threads.get_mut(&it)) {
            change(float);
        }
    }

    pub fn close_float(&mut self) {
        self.floating.ways = false;
        if let Some(thread) = self.open {
            self.floating.threads.remove(&thread);
        }
    }

    /// Takes the browser out of the panel.
    pub fn float_browser(&mut self) {
        if let Some(thread) = self.open {
            self.floating.threads.entry(thread).or_default();
            self.close_beside();
        }
    }

    pub fn dock_float(&mut self) {
        self.close_float();
        self.show_beside(Tab::Browser);
    }

    /// The panel closed over the browser, which goes on above the chat if it shows a page.
    pub fn leave_floating(&mut self) {
        if self.settings.browsing.floats && self.panel.shown == Tab::Browser && self.browser.has_page() {
            self.open.map(|it| self.floating.threads.entry(it).or_default());
        }
    }

    /// An agent opened a page. Where the panel shows the browser, it is seen there.
    pub fn float_opened(&mut self, item: &Item) {
        let ItemKind::Tool(tool) = &item.kind else { return };
        if !self.settings.browsing.floats
            || tool.state != ToolState::Done
            || !tool.name.ends_with(OPENS)
            || tool.input["background"] == true
            || self.floating.call.as_ref() == Some(&tool.call)
        {
            return;
        }
        self.floating.call = Some(tool.call.clone());
        self.floating.threads.entry(item.thread).or_default();
        if self.open == Some(item.thread) && self.float().is_some() {
            self.open_browser();
            self.browser.shown = None;
            self.act_on_browser(BrowserAct::List);
        }
    }

    pub fn forget_float(&mut self, thread: ThreadId) {
        self.floating.threads.remove(&thread);
    }
}
