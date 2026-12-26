//! Looks for words in what was said on both sides.

use crucible_kit::Look;
use crucible_proto::{ItemId, ItemKind, ThreadId, beside_quotes, without_sender};
use rune::{El, TextEdit, Tx};
use rune_kit::markdown::{self, Dialect};
use rune_kit::search::{Fold, FoldScratch, FoldSearcher};
use rune_kit::{Case, FindBar, FindBarAppearance};

use crate::named::{self, Writer};
use crate::{Access, Chat};

const FIELD: &str = "chat-find-field";

/// What the user looks for and which messages and answers have it.
#[derive(Default)]
pub(crate) struct Finding {
    field: TextEdit,
    hits: Vec<ItemId>,
    current: usize,
    /// The one to begin at, which may still have to be loaded.
    first: Option<(ThreadId, ItemId)>,
}

impl Finding {
    pub(crate) fn begins_in(&self, thread: ThreadId) -> bool {
        self.first.is_some_and(|it| it.0 == thread)
    }
}

impl Chat {
    /// Shows the field to look for something, or goes back to it.
    pub fn find(&mut self, tx: &mut Tx) {
        self.finding.get_or_insert_default();
        tx.focus_when_shown(FIELD, tx.focus_visible());
    }

    /// Looks for words and begins with this message or answer.
    pub fn find_in(&mut self, thread: ThreadId, item: ItemId, words: &str, tx: &mut Tx) {
        let first = Some((thread, item));
        // All of it is selected, so that one can type something else at once.
        let mut field = TextEdit::new(words);
        field.anchor = 0;
        self.finding = Some(Finding { field, first, ..Finding::default() });
        self.seek(thread, item);
        self.search();
        self.arrive(tx);
        tx.focus_when_shown(FIELD, tx.focus_visible());
    }

    /// The words that are looked for in the thread, and where they are shown now.
    pub fn finds(&self) -> Option<(&str, Option<ItemId>)> {
        let finding = self.finding.as_ref()?;
        Some((&finding.field.text, finding.hits.get(finding.current).copied()))
    }

    /// Finds everything again after the words or the conversation are others.
    pub(crate) fn search(&mut self) {
        let Some(mut finding) = self.finding.take() else { return };
        let words = FoldSearcher::new(Fold::default(), &finding.field.text);
        let current = finding.hits.get(finding.current).copied();
        let mut scratch = FoldScratch::default();
        let query = &finding.field.text;
        let shown = named::transform(Writer::Agent, false, true, false);
        // An answer counts where its shown text has the words, so every hit is marked.
        let mut has = |kind: &ItemKind| match kind {
            ItemKind::User { text, .. } => {
                !words.find(&beside_quotes(without_sender(text)), &mut scratch).is_empty()
            }
            ItemKind::Text { text } => {
                !markdown::find_with_transform(text, query, Case::Insensitive, Dialect::new(), &shown)
                    .is_empty()
            }
            _ => false,
        };
        let hits = self.items().iter().filter(|it| !words.is_empty() && has(&it.kind));
        finding.hits = hits.map(|it| it.id).collect();
        // Others may have come in above it.
        let same = finding.hits.iter().position(|it| Some(*it) == current);
        finding.current = same.unwrap_or(finding.current).min(finding.hits.len().saturating_sub(1));
        let first = finding.first.and_then(|(_, item)| finding.hits.iter().position(|it| *it == item));
        if let Some(at) = first {
            (finding.current, finding.first) = (at, None);
        }
        self.finding = Some(finding);
    }

    fn typed(&mut self, tx: &mut Tx) {
        self.search();
        // What was said last matters most.
        if let Some(finding) = &mut self.finding {
            finding.current = finding.hits.len().saturating_sub(1);
            finding.first = None;
        }
        self.show_hit(tx);
    }

    fn step(&mut self, forward: bool, tx: &mut Tx) {
        if let Some(finding) = self.finding.as_mut().filter(|it| !it.hits.is_empty()) {
            let count = finding.hits.len();
            finding.current = (finding.current + if forward { 1 } else { count - 1 }) % count;
        }
        self.show_hit(tx);
    }

    fn show_hit(&mut self, tx: &mut Tx) {
        let hit = self.finding.as_ref().and_then(|it| it.hits.get(it.current)).copied();
        match (self.thread(), hit) {
            (Some(thread), Some(hit)) => {
                self.seek(thread, hit);
                self.arrive(tx);
            }
            _ => self.sought = None,
        }
    }

    /// Looks for words as if they had been typed.
    #[cfg(test)]
    pub(crate) fn look_for(&mut self, words: &str) {
        self.finding.get_or_insert_default().field = TextEdit::new(words);
        self.search();
    }

    /// The words looked for, if this message or answer has them, and whether it is the one shown.
    pub(crate) fn found_in(&self, item: ItemId) -> Option<(&str, bool)> {
        let finding = self.finding.as_ref().filter(|it| !it.field.text.is_empty())?;
        let place = finding.hits.iter().position(|it| *it == item)?;
        Some((finding.field.text.as_str(), place == finding.current))
    }

    /// Where in what the user wrote the words stand, as they were looked for.
    pub(crate) fn found_where(words: &str, said: &str) -> Vec<std::ops::Range<usize>> {
        FoldSearcher::new(Fold::default(), words).find(said, &mut FoldScratch::default())
    }

    /// Whether a search with words is open: then the words are marked and not what holds them.
    pub(crate) fn finds_words(&self) -> bool {
        self.finding.as_ref().is_some_and(|it| !it.field.text.is_empty())
    }

    fn stop_finding(&mut self) {
        self.finding = None;
        self.sought = None;
    }
}

/// The field with the number of hits and ways to the others.
pub fn find_bar<S: 'static>(chat: &Chat, look: &Look, access: Access<S>) -> Option<El> {
    let (texts, finding) = (look.texts, chat.finding.as_ref()?);
    let (count, write) = (finding.hits.len(), access.write);
    let place = match count {
        _ if finding.field.text.is_empty() => String::new(),
        _ if !chat.is_whole() => texts.loading.to_owned(),
        0 => texts.nothing_found.to_owned(),
        _ => format!("{} / {count}", finding.current + 1),
    };
    let bar = FindBar::new(&finding.field)
        .appearance(FindBarAppearance::Inline)
        .key("finding")
        .input_key(FIELD)
        .label(texts.find_in_thread)
        .placeholder(texts.find_in_thread)
        .previous_label(texts.previous_hit)
        .next_label(texts.next_hit)
        .close_label(texts.close)
        .matches(Some(finding.current), count)
        .status_text(place)
        .on_edit_opt(move |state: &mut S| write(state).finding.as_mut().map(|it| &mut it.field))
        .on_change(move |state: &mut S, tx: &mut Tx| write(state).typed(tx))
        .on_step(move |state: &mut S, forward, tx: &mut Tx| write(state).step(forward, tx))
        .on_close(move |state: &mut S, _: &mut Tx| write(state).stop_finding())
        .build(&look.theme.kit);
    Some(bar)
}
