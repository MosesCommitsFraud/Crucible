//! Looks for words in what was said, beside the names of the threads. The daemon reads the conversations, so
//! the hits arrive a little later.

use std::ops::Range;

use crucible_kit::Look;
use crucible_proto::{Failure, ItemId, Said, SaidLine, ThreadId};
use crucible_theme::{font, size};
use rune::{Cursor, El, Key, KeyEvent, Tx, col, el, text};
use rune_kit::search::{Fold, FoldScratch, FoldSearcher};

use crate::app::App;
use crate::others::Thing;
use crate::overview::{self, Only};

#[derive(Default)]
pub struct Hits {
    /// Whether an answer is on its way.
    asked: bool,
    /// For which words, within which limits, and where they are.
    found: Option<(String, Only, Said)>,
}

/// A row of what was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Thread(ThreadId),
    Said(ItemId),
}

impl Hit {
    fn key(self) -> String {
        match self {
            Self::Thread(it) => it.to_string(),
            Self::Said(it) => format!("said-{it}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picked {
    pub hit: Hit,
    pub by_key: bool,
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

    /// Opens the thread where this was said, and finds there what was looked for. The conversation may have to be
    /// loaded first.
    pub fn open_said(&mut self, hit: &SaidLine, words: &str, tx: &mut Tx) {
        self.go_to(hit.thread);
        self.chat.find_in(hit.thread, hit.item, &to_find(words, &hit.text), tx);
        // The keyboard is where one goes from hit to hit, also if one was writing in that thread before.
        self.entered = false;
        self.draft_mut().focused = false;
    }

    /// What was found, from top to bottom.
    fn found_hits(&self) -> Vec<Hit> {
        let search = self.list.search.text.trim();
        if search.is_empty() {
            return Vec::new();
        }
        let threads = overview::matching(self, search).into_iter().map(|it| Hit::Thread(it.id));
        let said = self.list.hits.found.iter().flat_map(|it| &it.2.lines);
        let said = said.filter(|it| self.state.threads.contains_key(&it.thread));
        threads.chain(said.map(|it| Hit::Said(it.item))).collect()
    }

    /// The hit that Enter opens: the first one until another is chosen.
    pub fn picked_hit(&self) -> Option<Picked> {
        let hits = self.found_hits();
        let picked = self.list.picked.filter(|it| hits.contains(&it.hit));
        picked.or_else(|| Some(Picked { hit: *hits.first()?, by_key: false }))
    }

    /// The arrows go through the hits while the keyboard stays in the field.
    pub fn hit_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let hits = self.found_hits();
        match key.key {
            Key::Escape if self.list.search.text.is_empty() => tx.blur(),
            Key::Escape => self.stop_search(),
            Key::Up | Key::Down if !hits.is_empty() => {
                let picked = self.picked_hit();
                let at = picked.and_then(|it| hits.iter().position(|hit| *hit == it.hit)).unwrap_or(0);
                let step = if key.key == Key::Down { 1 } else { hits.len() - 1 };
                let hit = hits[(at + step) % hits.len()];
                self.list.picked = Some(Picked { hit, by_key: true });
                tx.scroll_into_view_in("column", hit.key());
            }
            Key::Enter => match self.picked_hit() {
                Some(picked) => self.open_hit(picked.hit, tx),
                None => return false,
            },
            _ => return false,
        }
        true
    }

    fn open_hit(&mut self, hit: Hit, tx: &mut Tx) {
        match hit {
            Hit::Thread(thread) => self.open(thread),
            Hit::Said(item) => {
                let Some((words, _, said)) = &self.list.hits.found else { return };
                let Some(line) = said.lines.iter().find(|it| it.item == item).cloned() else { return };
                self.open_said(&line, &words.clone(), tx);
            }
        }
    }
}

/// All the words if they stand together, else the longest of them that is there.
fn to_find(words: &str, text: &str) -> String {
    let words = words.trim();
    let has =
        |it: &str| !FoldSearcher::new(Fold::default(), it).find(text, &mut FoldScratch::default()).is_empty();
    if has(words) {
        return words.to_owned();
    }
    let longest = words.split_whitespace().filter(|it| has(it)).max_by_key(|it| it.chars().count());
    longest.unwrap_or(words).to_owned()
}

/// Marks the hit that Enter would open. The pointer chooses, too.
pub fn pickable(hit: Hit, picked: Option<Picked>, row: El, look: &Look) -> El {
    let by_key = picked.is_some_and(|it| it.by_key);
    let picked = picked.is_some_and(|it| it.hit == hit);
    let ring = (picked && by_key).then(|| {
        let ring = el().key("picked").absolute(0.0, 0.0).w_full().h_full();
        ring.radius(size::SMALL_ROW_RADIUS).border(2.0, look.focus)
    });
    let row = if picked { row.fill(look.theme.t.row_active) } else { row };
    row.radius(size::SMALL_ROW_RADIUS)
        .on_hover_change(move |app: &mut App, inside, _| {
            if inside && !picked {
                app.list.picked = Some(Picked { hit, by_key: false });
            }
        })
        .children(ring)
}

pub fn hits(app: &App, picked: Option<Picked>, look: &Look) -> Vec<El> {
    let Some((words, _, said)) = &app.list.hits.found else { return Vec::new() };
    said.lines.iter().filter_map(|it| line(app, it, words, picked, look)).collect()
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

fn line(app: &App, hit: &SaidLine, words: &str, picked: Option<Picked>, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let title = &app.state.threads.get(&hit.thread)?.title;
    let title = if title.is_empty() { look.texts.new_thread } else { title };
    let marks = marks(words, &hit.text);
    let (item, found, words) = (hit.item, hit.clone(), words.to_owned());
    let line = col()
        .key(Hit::Said(item).key())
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
        .on_press(move |app: &mut App, tx: &mut Tx| app.open_said(&found, &words, tx));
    Some(pickable(Hit::Said(item), picked, line, look))
}
