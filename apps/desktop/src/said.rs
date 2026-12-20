//! Looks for words in what was said, beside the names of the threads. The daemon reads the conversations, so
//! the hits arrive a little later.

use crucible_kit::Look;
use crucible_proto::{Failure, ItemId, Said, SaidLine, ThreadId};
use crucible_theme::{font, size};
use rune::{Cursor, El, Tx, col, text};
use rune_kit::search::{Fold, FoldScratch, FoldSearcher};

use crate::app::App;
use crate::overview::Only;

#[derive(Default)]
pub struct Hits {
    /// Whether an answer is on its way.
    asked: bool,
    /// For which words, within which limits, and where they are.
    found: Option<(String, Only, Said)>,
}

impl App {
    /// Asks for what the user looks for, unless an answer is still on its way.
    pub fn search_said(&mut self) {
        let (words, only) = (self.list.search.text.trim(), &self.list.only);
        let hits = &mut self.list.hits;
        if words.is_empty() {
            hits.found = None;
        } else if let Some(link) = &self.link
            && !hits.asked
            && hits.found.as_ref().is_none_or(|it| it.0 != words || it.1 != *only)
        {
            hits.asked = true;
            let threads = self.state.threads.values().filter(|it| only.has(it)).map(|it| it.id);
            link.search_threads(words.to_owned(), only.clone(), only.any().then(|| threads.collect()));
        }
    }

    pub fn said_found(&mut self, words: String, only: Only, result: Result<Said, Failure>) {
        let said = result.unwrap_or_else(|problem| {
            self.problem = Some(problem);
            Said::default()
        });
        self.list.hits = Hits { asked: false, found: Some((words, only, said)) };
        // The user may have typed on.
        self.search_said();
    }

    /// The answer will not come any more.
    pub fn said_lost(&mut self) {
        self.list.hits = Hits::default();
        self.search_said();
    }

    /// Opens the thread where this was said. The conversation may have to be loaded first.
    fn open_said(&mut self, thread: ThreadId, item: ItemId, tx: &mut Tx) {
        self.go_to(thread);
        self.chat.seek(thread, item);
        self.chat.arrive(tx);
    }
}

pub fn hits(app: &App, look: &Look) -> Vec<El> {
    let Some((words, _, said)) = &app.list.hits.found else { return Vec::new() };
    let words: Vec<_> = words.split_whitespace().map(|it| FoldSearcher::new(Fold::default(), it)).collect();
    said.lines.iter().filter_map(|it| line(app, it, &words, look)).collect()
}

fn line(app: &App, hit: &SaidLine, words: &[FoldSearcher], look: &Look) -> Option<El> {
    let theme = &look.theme;
    let title = &app.state.threads.get(&hit.thread)?.title;
    let title = if title.is_empty() { look.texts.new_thread } else { title };
    let mut marks: Vec<_> =
        words.iter().flat_map(|it| it.find(&hit.text, &mut FoldScratch::default())).collect();
    marks.sort_by_key(|it| it.start);
    // Where words overlap, the first one counts.
    let mut end = 0;
    marks.retain(|it| {
        let apart = it.start >= end;
        end = if apart { it.end } else { end };
        apart
    });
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
                .text_highlights(marks.into_iter().map(|it| theme.kit.find_highlight(it, false))),
        )
        .child(text(title.to_owned()).key("title").font(font::SMALL).color(theme.frame_muted).truncate())
        .on_press(move |app: &mut App, tx: &mut Tx| app.open_said(thread, item, tx));
    Some(line)
}
