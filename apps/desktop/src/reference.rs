//! What the keys for copying take: the address or the path of what stands beside the chat, or else the thread.

use crucible_diff::Source;
use crucible_kit::Texts;
use rune::Tx;

use crate::app::App;
use crate::desk::On;
use crate::tabs::Tab;

/// What is copied, and how the palette calls that.
#[derive(Debug, PartialEq)]
pub enum Reference {
    Words(&'static str, String),
    Thread(crucible_proto::ThreadId),
    /// Its address is not known yet, and something else is not meant.
    Awaited,
}

impl App {
    pub fn reference(&self, texts: &'static Texts) -> Option<Reference> {
        let link = |name, url: Option<&str>| match url.filter(|it| !it.is_empty()) {
            Some(url) => Reference::Words(name, url.to_owned()),
            None => Reference::Awaited,
        };
        if let Some(on) = self.beside_list() {
            return match on {
                On::Pull => Some(link(texts.copy_pull_link, self.viewed_pull().map(|it| it.url.as_str()))),
                On::Issue => Some(link(texts.copy_issue_link, self.viewed_issue().map(|it| it.url.as_str()))),
                On::New => None,
            };
        }
        let open = self.open.filter(|_| self.board.is_none() && self.page.is_none())?;
        let shown = self.beside().then_some(self.panel.shown);
        let beside = match shown {
            Some(Tab::Page(name)) => {
                let url = self.browser.page_of(name.text()).map(|it| it.0);
                url.filter(|it| it.contains("://")).map(|it| Reference::Words(texts.copy_page_link, it))
            }
            Some(Tab::Pull(project, number)) => {
                let pull = self.known_pull(project, number);
                Some(link(texts.copy_pull_link, pull.map(|it| it.url.as_str())))
            }
            Some(Tab::Issue(project, number)) => {
                let issue = self.known_issue(project, number);
                Some(link(texts.copy_issue_link, issue.map(|it| it.url.as_str())))
            }
            Some(Tab::File(name)) => {
                let (called, path) = match name.folder() {
                    Some(folder) => (texts.copy_folder_path, folder),
                    None => (texts.copy_file_path, name.text()),
                };
                Some(Reference::Words(called, self.whole_path(path)))
            }
            Some(Tab::Files) => {
                let folder = self.thread().map(|it| it.workdir.clone());
                folder.map(|it| Reference::Words(texts.copy_folder_path, it))
            }
            Some(Tab::Changes) => match self.review.source() {
                Source::Commit(it) => Some(Reference::Words(texts.copy_commit, it.id.clone())),
                _ => None,
            },
            Some(Tab::Thread(thread)) => Some(Reference::Thread(thread)),
            _ => None,
        };
        beside.or_else(|| (!self.chat.items().is_empty()).then_some(Reference::Thread(open)))
    }

    pub fn copy_reference(&self, tx: &mut Tx) {
        match self.reference(self.spoken()) {
            Some(Reference::Words(_, words)) => tx.copy(words),
            Some(Reference::Thread(thread)) => self.copy_thread(thread, tx),
            Some(Reference::Awaited) | None => {}
        }
    }
}
