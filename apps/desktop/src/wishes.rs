//! Something secret that an agent asks for, while the user fills it in. What is typed is only in memory, and goes to
//! the daemon alone, which keeps it in a file for the commands of the agent.

mod reason;
mod view;

use std::collections::{BTreeMap, HashMap, HashSet};

use crucible_proto::{Call, Failure, RequestId, RequestKind, SecretReference, SecretWish, ThreadId};
use rune::TextEdit;

pub use view::{card, menus};

use crate::app::App;

#[derive(Default)]
pub struct Wishes {
    filled: HashMap<RequestId, Filled>,
    blank: TextEdit,
}

/// What stands in one card.
#[derive(Default)]
struct Filled {
    /// By the names of the fields.
    values: HashMap<String, TextEdit>,
    /// The fields that show what they hold.
    seen: HashSet<String>,
    /// Where it lies in a password manager, and the account there.
    place: TextEdit,
    store: Option<String>,
    sending: bool,
    problem: Option<Problem>,
    /// Whether the note about where it goes is open.
    noted: bool,
}

enum Problem {
    /// The place is none.
    Misplaced,
    Failed(Failure),
}

impl Filled {
    fn typed(&self) -> BTreeMap<String, String> {
        let typed = self.values.iter().map(|(name, it)| (name.clone(), it.text.trim().to_owned()));
        typed.filter(|it| !it.1.is_empty()).collect()
    }

    fn from(&self) -> Option<SecretReference> {
        let store = self.store.clone()?;
        Some(SecretReference { store, path: self.place.text.trim().to_owned() })
    }

    fn answers(&self, wish: &SecretWish) -> bool {
        match &self.store {
            Some(_) => !self.place.text.trim().is_empty(),
            None => wish.takes(&self.typed()),
        }
    }
}

impl Wishes {
    fn of(&self, id: RequestId) -> Option<&Filled> {
        self.filled.get(&id)
    }

    fn of_mut(&mut self, id: RequestId) -> &mut Filled {
        self.filled.entry(id).or_default()
    }

    /// Forgets what was typed for those that are over.
    pub fn keep(&mut self, open: impl Fn(&RequestId) -> bool) {
        self.filled.retain(|it, _| open(it));
    }
}

impl App {
    fn wish(&self, id: RequestId) -> Option<(ThreadId, &SecretWish)> {
        let request = self.state.requests.get(&id)?;
        match &request.kind {
            RequestKind::Secret(wish) => Some((request.thread, wish)),
            _ => None,
        }
    }

    fn can_give(&self, id: RequestId) -> bool {
        let filled = self.wishes.of(id).filter(|it| !it.sending);
        let wish = self.wish(id).map(|it| it.1);
        self.link.is_some() && filled.zip(wish).is_some_and(|(filled, wish)| filled.answers(wish))
    }

    fn give_secret(&mut self, id: RequestId) {
        if !self.can_give(id) {
            return;
        }
        let (Some((thread, _)), Some(link)) = (self.wish(id), &self.link) else { return };
        let filled = self.wishes.filled.entry(id).or_default();
        let from = filled.from();
        if from.as_ref().is_some_and(|it| !it.is_fine()) {
            filled.problem = Some(Problem::Misplaced);
            return;
        }
        let values = if from.is_some() { BTreeMap::new() } else { filled.typed() };
        (filled.sending, filled.problem) = (true, None);
        link.give_secret(thread, id, Call::AnswerSecret { thread, request: id, values, from });
    }

    pub fn secret_given(&mut self, id: RequestId, answer: Result<(), Failure>) {
        match answer {
            Ok(()) => drop(self.wishes.filled.remove(&id)),
            Err(failure) => {
                if let Some(filled) = self.wishes.filled.get_mut(&id) {
                    (filled.sending, filled.problem) = (false, Some(Problem::Failed(failure)));
                }
            }
        }
    }

    /// Puts a key that was pasted into the message where an agent waits for one. Says whether there is such a place.
    pub fn fill_wish(&mut self, key: &str) -> bool {
        let Some(thread) = self.open else { return false };
        let empty = |request: &crucible_proto::Request| {
            let RequestKind::Secret(wish) = &request.kind else { return None };
            let filled = self.wishes.of(request.id);
            if filled.is_some_and(|it| it.sending || it.store.is_some()) {
                return None;
            }
            let typed = filled.map(Filled::typed).unwrap_or_default();
            let field = wish.inputs().into_iter().find(|it| !it.plain && !typed.contains_key(&it.name))?;
            Some((request.id, field.name))
        };
        let Some((id, name)) = self.state.requests_of(thread).filter_map(empty).last() else { return false };
        self.wishes.of_mut(id).values.insert(name, TextEdit::new(key));
        true
    }
}

#[cfg(test)]
impl Wishes {
    /// Whether a field of the card shows what it holds.
    pub fn is_shown(&self, id: RequestId, name: &str) -> bool {
        self.of(id).is_some_and(|it| it.seen.contains(name))
    }
}
