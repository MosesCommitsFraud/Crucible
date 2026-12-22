//! What the changes of the open thread are compared to: the branch that was chosen, or else the one that is meant by
//! itself, and what beside it can be shown. How it is chosen is in the file beside this one.

mod view;

use crucible_diff::{Offers, PastCommit, Source};
use crucible_kit::Texts;
use crucible_proto::{Compared, Failure, ThreadId, TurnId};
use rune::{TextEdit, Tx};

use crate::app::App;
use crate::overview::ago;

pub use view::bar;
pub(crate) use view::head_and_arrow;

/// The field that searches the branches.
const SEARCH: &str = "against-search";

/// What the daemon said about the open thread.
#[derive(Default)]
pub struct Against {
    of: Option<ThreadId>,
    found: Option<Compared>,
    /// The list of the branches, while it is open.
    choosing: Option<Choosing>,
}

#[derive(Default)]
struct Choosing {
    search: TextEdit,
    /// The line the arrow keys are on.
    line: usize,
}

/// A branch, here and on a server.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ref {
    label: String,
    here: Option<String>,
    there: Option<String>,
}

impl Ref {
    /// Which of the two is meant when the line is taken.
    fn meant(&self, chosen: Option<&str>) -> &str {
        let there = self.there.as_deref();
        let there = there.filter(|it| self.here.is_none() || chosen == Some(*it));
        there.or(self.here.as_deref()).unwrap_or(&self.label)
    }
}

/// The server that has a branch of this name, and what it is called there.
fn there<'a>(name: &'a str, servers: &'a [String]) -> Option<(&'a str, &'a str)> {
    servers.iter().find_map(|it| Some((it.as_str(), name.strip_prefix(it.as_str())?.strip_prefix('/')?)))
}

/// The branches with what servers have of them, and then those only a server has.
fn paired(branches: &[String], servers: &[String], head: Option<&str>) -> Vec<Ref> {
    let (remote, local): (Vec<&String>, Vec<&String>) =
        branches.iter().partition(|it| there(it, servers).is_some());
    let mut used = Vec::new();
    let mut refs: Vec<Ref> = Vec::new();
    for name in local.into_iter().filter(|it| Some(it.as_str()) != head) {
        let same = |it: &&&String| there(it, servers).is_some_and(|it| it.1 == name);
        let first =
            remote.iter().find(|it| same(it) && there(it, servers).is_some_and(|it| it.0 == "origin"));
        let found = first.or_else(|| remote.iter().find(same)).map(|it| (*it).clone());
        used.extend(found.clone());
        refs.push(Ref { label: name.clone(), here: Some(name.clone()), there: found });
    }
    let rest = remote.into_iter().filter(|it| !used.contains(it));
    refs.extend(rest.map(|it| Ref { label: it.clone(), here: None, there: Some(it.clone()) }));
    refs
}

impl App {
    /// The branch the user chose for the open thread.
    pub fn against(&self) -> Option<&String> {
        self.compared_to.get(&self.open?)
    }

    fn compared(&self) -> Option<&Compared> {
        self.against.found.as_ref().filter(|_| self.against.of == self.open)
    }

    pub fn compared_known(&mut self, thread: ThreadId, found: Result<Option<Compared>, Failure>) {
        if self.open == Some(thread) {
            // A branch that is gone is told by the changes, which cannot be read then either.
            self.against.found = found.ok().flatten();
            self.against.of = Some(thread);
        }
    }

    /// `None` lets the daemon choose.
    fn compare_with(&mut self, name: Option<String>) {
        let Some(thread) = self.open else { return };
        match name {
            Some(name) => self.compared_to.insert(thread, name),
            None => self.compared_to.remove(&thread),
        };
        self.look_at_changes();
    }

    /// What the menu of the changes has besides the usual ones.
    pub fn offered_changes(&self, texts: &'static Texts) -> Offers {
        let page = self.repository_in_front().and_then(|it| it.home.as_deref());
        self.offered_with(self.compared(), page, texts)
    }

    /// The commits are those of the repository that is shown, the turns those of the thread.
    pub fn offered_with(
        &self,
        found: Option<&Compared>,
        page: Option<&str>,
        texts: &'static Texts,
    ) -> Offers {
        let now = (self.clock)();
        let page = |id: &str| page.map(|it| format!("https://{it}/commit/{id}"));
        let commits = found.map(|it| it.commits.iter()).map(|all| {
            all.map(|it| PastCommit {
                id: it.id.clone(),
                title: it.title.clone(),
                when: ago(it.at, now, texts),
                page: page(&it.id),
            })
            .collect()
        });
        let kept_turns = self.compared().map_or(&[][..], |it| &it.turns);
        let turns = self.chat.ended_turns();
        let kept = turns.into_iter().filter(|it| kept_turns.contains(&it.0));
        let turns = kept.map(|(id, number, at)| (id, number, crucible_kit::clock(texts, at, now)));
        Offers {
            turns: turns.collect::<Vec<_>>().into_iter().rev().collect(),
            commits,
            more: found.is_some_and(|it| it.more),
        }
    }

    /// How the changes of this turn are named, if they were kept. The newest one has a name of its own.
    pub fn source_of(&self, turn: TurnId) -> Option<Source> {
        if self.chat.last_turn().is_some_and(|it| it.id == turn) {
            return Some(Source::LastTurn);
        }
        let kept = self.compared().is_some_and(|it| it.turns.contains(&turn));
        let number = self.chat.ended_turns().into_iter().find(|it| it.0 == turn)?.1;
        kept.then_some(Source::Turn { turn, number })
    }

    fn refs(&self) -> Vec<Ref> {
        let Some(found) = self.repository_in_front() else { return Vec::new() };
        let head = self.compared().and_then(|it| it.head.as_deref());
        let search = self.against.choosing.as_ref().map(|it| it.search.text.trim().to_lowercase());
        let search = search.unwrap_or_default();
        let mut refs = paired(&found.branches, &found.servers, head);
        let fits =
            |name: &Option<String>| name.as_ref().is_some_and(|it| it.to_lowercase().contains(&search));
        refs.retain(|it| fits(&it.here) || fits(&it.there));
        refs
    }

    /// Whether the first line stands for the choice of the daemon.
    fn offers_automatic(&self) -> bool {
        self.against.choosing.as_ref().is_some_and(|it| it.search.text.trim().is_empty())
    }

    pub fn toggle_against(&mut self, tx: &mut Tx) {
        if self.against.choosing.take().is_none() {
            self.against.choosing = Some(Choosing::default());
            tx.focus_when_shown(SEARCH, false);
        }
    }

    fn take_ref(&mut self, line: usize) {
        let first = usize::from(self.offers_automatic());
        let name = match line.checked_sub(first) {
            Some(at) => match self.refs().get(at) {
                Some(it) => Some(it.meant(self.against().map(String::as_str)).to_owned()),
                None => return,
            },
            None => None,
        };
        self.against.choosing = None;
        self.compare_with(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_branch_stands_with_what_its_server_has() {
        let names = |it: &[&str]| it.iter().map(|it| (*it).to_owned()).collect::<Vec<_>>();
        let branches = names(&["work", "main", "fork/main", "origin/main", "origin/old", "next"]);
        let refs = paired(&branches, &names(&["fork", "origin"]), Some("work"));
        let shown: Vec<_> =
            refs.iter().map(|it| (it.label.as_str(), it.here.is_some(), it.there.as_deref())).collect();
        assert_eq!(
            shown,
            [
                ("main", true, Some("origin/main")),
                ("next", true, None),
                ("fork/main", false, Some("fork/main")),
                ("origin/old", false, Some("origin/old")),
            ]
        );
        assert_eq!((refs[0].meant(None), refs[0].meant(Some("origin/main"))), ("main", "origin/main"));
        assert_eq!(refs[3].meant(None), "origin/old");
    }
}
