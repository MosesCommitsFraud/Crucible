//! What the keys for copying take: the address or the path of what stands beside the chat, or else the thread.

use crucible_diff::Source;
use crucible_kit::Texts;
use rune::Tx;

use crate::app::App;
use crate::desk::On;
use crate::tabs::Tab;

/// What the words are that are copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Copies {
    PullLink,
    IssueLink,
    PageLink,
    Folder,
    File,
    Commit,
}

impl Copies {
    /// How the palette calls it, and what is said once it is done.
    pub fn said(self, texts: &Texts) -> (&'static str, &'static str) {
        match self {
            Self::PullLink => (texts.copy_pull_link, texts.pull_link_copied),
            Self::IssueLink => (texts.copy_issue_link, texts.issue_link_copied),
            Self::PageLink => (texts.copy_page_link, texts.page_link_copied),
            Self::Folder => (texts.copy_folder_path, texts.folder_path_copied),
            Self::File => (texts.copy_file_path, texts.file_path_copied),
            Self::Commit => (texts.copy_commit, texts.commit_copied),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Reference {
    Words(Copies, String),
    Thread(crucible_proto::ThreadId),
    /// Its address is not known yet, and something else is not meant.
    Awaited,
}

impl App {
    pub fn reference(&self) -> Option<Reference> {
        let link = |name, url: Option<&str>| match url.filter(|it| !it.is_empty()) {
            Some(url) => Reference::Words(name, url.to_owned()),
            None => Reference::Awaited,
        };
        if let Some(on) = self.beside_list() {
            return match on {
                On::Pull => Some(link(Copies::PullLink, self.viewed_pull().map(|it| it.url.as_str()))),
                On::Issue => Some(link(Copies::IssueLink, self.viewed_issue().map(|it| it.url.as_str()))),
                On::New => None,
            };
        }
        let open = self.open.filter(|_| self.board.is_none() && self.page.is_none())?;
        let shown = self.beside().then_some(self.panel.shown);
        let beside = match shown {
            Some(Tab::Page(name)) => {
                let url = self.browser.page_of(name.text(), self.settings.browsing.view()).map(|it| it.0);
                url.filter(|it| it.contains("://")).map(|it| Reference::Words(Copies::PageLink, it))
            }
            Some(Tab::Pull(project, number)) => {
                let pull = self.known_pull(project, number);
                Some(link(Copies::PullLink, pull.map(|it| it.url.as_str())))
            }
            Some(Tab::Issue(project, number)) => {
                let issue = self.known_issue(project, number);
                Some(link(Copies::IssueLink, issue.map(|it| it.url.as_str())))
            }
            Some(Tab::File(name)) => {
                let (called, path) = match name.folder() {
                    Some(folder) => (Copies::Folder, folder),
                    None => (Copies::File, name.text()),
                };
                Some(Reference::Words(called, self.whole_path(path)))
            }
            Some(Tab::Files) => {
                let folder = self.thread().map(|it| it.workdir.clone());
                folder.map(|it| Reference::Words(Copies::Folder, it))
            }
            Some(Tab::Changes) => match self.review.source() {
                Source::Commit(it) => Some(Reference::Words(Copies::Commit, it.id.clone())),
                _ => None,
            },
            Some(Tab::Thread(thread)) => Some(Reference::Thread(thread)),
            _ => None,
        };
        beside.or_else(|| (!self.chat.items().is_empty()).then_some(Reference::Thread(open)))
    }

    /// Copies it and says so, as nothing else shows that the keys did something.
    pub fn copy_reference(&mut self, tx: &mut Tx) {
        match self.reference() {
            Some(Reference::Words(what, words)) => self.copy_words(what, words, tx),
            Some(Reference::Thread(thread)) => {
                self.said_when_copied = Some(thread);
                self.copy_thread(thread, tx);
            }
            Some(Reference::Awaited) | None => {}
        }
    }

    pub fn copy_words(&mut self, what: Copies, words: String, tx: &mut Tx) {
        tx.copy(words.clone());
        self.say_copied(what.said(self.spoken()).1, words);
    }
}
