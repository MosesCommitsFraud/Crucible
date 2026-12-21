//! What is chosen for the questions of a request, which are asked one after the other.

use std::collections::HashMap;

use crucible_proto::{Request, RequestId};

use crate::Chat;

#[derive(Default)]
pub(crate) struct Asking(HashMap<RequestId, Chosen>);

#[derive(Default)]
struct Chosen {
    /// The labels for each question, as far as it was seen.
    labels: Vec<Vec<String>>,
    /// Which question is shown.
    at: usize,
    folded: bool,
}

impl Chat {
    pub fn question_at(&self, id: RequestId) -> usize {
        self.asking.0.get(&id).map_or(0, |it| it.at)
    }

    pub fn turn_to_question(&mut self, id: RequestId, index: usize) {
        let asking = self.asking.0.entry(id).or_default();
        (asking.at, asking.folded) = (index, false);
    }

    pub fn is_question_folded(&self, id: RequestId) -> bool {
        self.asking.0.get(&id).is_some_and(|it| it.folded)
    }

    pub fn fold_question(&mut self, id: RequestId) {
        let asking = self.asking.0.entry(id).or_default();
        asking.folded = !asking.folded;
    }

    pub fn chosen(&self, id: RequestId, index: usize) -> &[String] {
        self.asking.0.get(&id).and_then(|it| it.labels.get(index)).map_or(&[], Vec::as_slice)
    }

    /// Chooses an answer to the question that is shown. Of `multiple` ones, choosing it again takes it away.
    pub fn choose(&mut self, id: RequestId, label: &str, multiple: bool) {
        let asking = self.asking.0.entry(id).or_default();
        if asking.labels.len() <= asking.at {
            asking.labels.resize(asking.at + 1, Vec::new());
        }
        let chosen = &mut asking.labels[asking.at];
        if !multiple {
            *chosen = vec![label.to_owned()];
        } else if let Some(place) = chosen.iter().position(|it| it == label) {
            chosen.remove(place);
        } else {
            chosen.push(label.to_owned());
        }
    }

    /// Forgets choices for requests that are closed.
    pub fn keep_choices<'a>(&mut self, open: impl Iterator<Item = &'a Request>) {
        let open: Vec<_> = open.map(|it| it.id).collect();
        self.asking.0.retain(|id, _| open.contains(id));
    }
}
