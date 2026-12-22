//! Looks for words in what was said, beside the names of the threads. The daemon reads the conversations, so
//! the hits arrive a little later.

use std::ops::Range;

use crucible_kit::Look;
use crucible_proto::{Failure, ItemId, Said, SaidLine, ThreadId};
use crucible_theme::{font, size};
use rune::{Cursor, El, Tx, col, text};
use rune_kit::search::{Fold, FoldScratch, FoldSearcher};

use crate::app::App;
use crate::others::Thing;
use crate::overview::Only;

#[derive(Default)]
pub struct Hits {
    /// Whether an answer is on its way.
    asked: bool,
    /// For which words, within which limits, and where they are.
    found: Option<(String, Only, Said)>,
}

/// Who wants to know where something was said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seeker {
    /// The list of the threads, within these limits.
    List(Only),
    /// The page of the settled threads.
    Settled,
    /// The palette.
    Palette,
}

impl App {
    /// Asks for what the user looks for, unless an answer is still on its way.
    pub fn search_said(&mut self) {
        let (words, only) = (self.list.search.text.trim(), &self.limits());
        let hits = &mut self.list.hits;
        if words.is_empty() {
            hits.found = None;
        } else if let Some(link) = &self.link
            && !hits.asked
            && hits.found.as_ref().is_none_or(|it| it.0 != words || it.1 != *only)
        {
            hits.asked = true;
            let threads = self
                .state
                .threads
                .values()
                .filter(|it| only.has(it) && !self.leaves_out(Thing::Thread(it.id)));
            let threads = threads.map(|it| it.id);
            let among = only.any().then(|| threads.collect());
            link.search_threads(words.to_owned(), Seeker::List(only.clone()), among);
        }
    }

    pub fn said_found(&mut self, words: String, seeker: Seeker, result: Result<Said, Failure>) {
        let said = result.unwrap_or_else(|problem| {
            self.problem = Some(problem);
            Said::default()
        });
        let only = match seeker {
            Seeker::List(only) => only,
            Seeker::Settled => return self.settled_found(words, said),
            Seeker::Palette => return self.palette_found(words, said),
        };
        self.list.hits = Hits { asked: false, found: Some((words, only, said)) };
        // The user may have typed on.
        self.search_said();
    }

    /// The answer will not come any more.
    pub fn said_lost(&mut self) {
        self.list.hits = Hits::default();
        self.search_said();
        self.settled_lost();
        self.palette_lost();
    }

    /// Opens the thread where this was said. The conversation may have to be loaded first.
    pub fn open_said(&mut self, thread: ThreadId, item: ItemId, tx: &mut Tx) {
        self.go_to(thread);
        self.chat.seek(thread, item);
        self.chat.arrive(tx);
    }
}

pub fn hits(app: &App, look: &Look) -> Vec<El> {
    let Some((words, _, said)) = &app.list.hits.found else { return Vec::new() };
    said.lines.iter().filter_map(|it| line(app, it, words, look)).collect()
}

/// Where the words are in a text.
pub fn marks(words: &str, text: &str) -> Vec<Range<usize>> {
    let words = words.split_whitespace().map(|it| FoldSearcher::new(Fold::default(), it));
    let mut marks: Vec<_> = words.flat_map(|it| it.find(text, &mut FoldScratch::default())).collect();
    marks.sort_by_key(|it| it.start);
    // Where words overlap, the first one counts.
    let mut end = 0;
    marks.retain(|it| {
        let apart = it.start >= end;
        end = if apart { it.end } else { end };
        apart
    });
    marks
}

fn line(app: &App, hit: &SaidLine, words: &str, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let title = &app.state.threads.get(&hit.thread)?.title;
    let title = if title.is_empty() { look.texts.new_thread } else { title };
    let marks = marks(words, &hit.text);
    let (thread, item) = (hit.thread, hit.item);
    let line = col()
        .key(format!("said-{item}"))
        .w_full()
        .h(size::THREAD)
        .px(10.0)
        .justify_center()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.frame_hover)
        .cursor(Cursor::Pointer)
        .role("treeitem")
        .label(format!("{title}: {}", hit.text))
        .focusable(true)
        .child(
            text(hit.text.clone())
                .key("said")
                .font(font::UI)
                .color(theme.frame_text)
                .truncate()
                .text_highlights(marks.into_iter().map(|it| theme.found.highlight(it, false))),
        )
        .child(text(title.to_owned()).key("title").font(font::SMALL).color(theme.frame_muted).truncate())
        .on_press(move |app: &mut App, tx: &mut Tx| app.open_said(thread, item, tx));
    Some(line)
}
