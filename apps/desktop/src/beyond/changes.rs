//! The changes of another repository of the project, in place of those of the thread's own.

use crucible_diff::{Comment, Review, Source};
use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Changes, Compared, Failure, Span, TrackedFolder};
use crucible_theme::{font, icons};
use rune::{El, Tx, row, text};
use rune_kit::{Menu, MenuItem, Placement};

use crate::against::head_and_arrow;
use crate::app::App;
use crate::link::{News, Spot};
use crate::others::below;
use crate::{against, view};

/// Another repository while its changes are shown.
pub struct Looked {
    folder: TrackedFolder,
    pub review: Review,
    /// What was asked for and is not there yet.
    asked: Option<(Span, bool)>,
    /// Something happened since.
    again: bool,
    compared: Option<Compared>,
}

impl Looked {
    fn wanted(&self) -> (Span, bool) {
        let span = match self.review.source() {
            Source::Commit(commit) => Span::Commit { id: commit.id.clone() },
            Source::Uncommitted => Span::Uncommitted,
            _ => Span::All,
        };
        (span, self.review.ignores_space())
    }
}

/// The changes that are shown for the open thread.
pub const REVIEW: crucible_diff::Access<App> = crucible_diff::Access {
    read: App::shown_review,
    write: App::shown_review_mut,
    choose: App::choose_beyond,
    refresh: App::look_at_looked,
    ignore_space: |app, ignore| {
        app.shown_review_mut().ignore_space(ignore);
        app.look_at_looked();
    },
    shared: |_| false,
    // Nothing is kept of these that could bring it back.
    can_discard: |_| false,
    discard: |_, _, _| {},
    open_file: App::open_beyond,
    quote: |app, it, texts, tx| {
        // The agent works in another folder, so the file is named in full.
        let path = app.beyond.looked.as_ref().map(|looked| below(&looked.folder.path, &it.path));
        app.quote_change(Comment { path: path.unwrap_or_else(|| it.path.clone()), ..it }, texts, tx);
    },
    scopes: Some(crucible_diff::Scopes { offers: App::offered_beyond, against: bar }),
    ..view::REVIEW
};

impl App {
    pub fn shown_review(&self) -> &Review {
        self.beyond.looked.as_ref().map_or(&self.review, |it| &it.review)
    }

    pub fn shown_review_mut(&mut self) -> &mut Review {
        match &mut self.beyond.looked {
            Some(looked) => &mut looked.review,
            None => &mut self.review,
        }
    }

    /// `None` for the repository the thread works in.
    pub fn look_into(&mut self, folder: Option<TrackedFolder>) {
        let source = self.shown_review().source().clone();
        self.leave_looked();
        // A commit of the one before says nothing in the next.
        let source = if matches!(source, Source::Commit(_)) { Source::Thread } else { source };
        match folder {
            None => self.choose_changes(source),
            Some(folder) => {
                let mut review = self.new_review();
                review.ignore_space(self.review.ignores_space());
                review.set_source(source);
                self.beyond.looked =
                    Some(Looked { folder, review, asked: None, again: false, compared: None });
                self.look_at_looked();
            }
        }
    }

    /// What was written about its lines stays with the thread.
    pub fn leave_looked(&mut self) {
        let comments = self.comments_beyond();
        self.beyond.looked = None;
        if !comments.is_empty() {
            let all = self.review.comments().into_iter().chain(comments);
            self.review.set_comments(all.collect());
        }
    }

    /// The agent works in another folder, so they name their files in full.
    pub fn comments_beyond(&self) -> Vec<Comment> {
        let Some(looked) = &self.beyond.looked else { return Vec::new() };
        let full = |it: Comment| Comment { path: below(&looked.folder.path, &it.path), ..it };
        looked.review.comments().into_iter().map(full).collect()
    }

    fn choose_beyond(&mut self, source: Source) {
        self.note_extent(&source);
        if matches!(source, Source::LastTurn | Source::Turn { .. }) {
            // What a turn changed is only known of the thread's own folder.
            self.leave_looked();
            return self.choose_changes(source);
        }
        self.shown_review_mut().set_source(source);
        self.look_at_looked();
    }

    pub fn look_at_looked(&mut self) {
        let (Some(thread), Some(looked)) = (self.open, &mut self.beyond.looked) else { return };
        if looked.asked.is_some() {
            looked.again = true;
            return;
        }
        let (span, ignore_space) = looked.wanted();
        (looked.asked, looked.again) = (Some((span.clone(), ignore_space)), false);
        let at = Spot { thread, within: Some(looked.folder.path.clone()) };
        if let Some(link) = &self.link {
            link.changes(at.clone(), span, ignore_space, None);
            link.compared(at, None);
        }
    }

    /// Takes what is about the changes of the repository that is shown.
    pub fn looked_known(&mut self, within: &str, news: News) -> Option<News> {
        match news {
            News::Changes(thread, found) => {
                if self.open == Some(thread) {
                    self.changes_beyond(within, found);
                }
                None
            }
            News::Compared(thread, found) => {
                let looked = self.beyond.looked.as_mut().filter(|it| it.folder.path == within);
                if let Some(looked) = looked.filter(|_| self.open == Some(thread)) {
                    looked.compared = found.ok().flatten();
                }
                None
            }
            news => Some(news),
        }
    }

    fn changes_beyond(&mut self, within: &str, found: Result<Option<Changes>, Failure>) {
        let Some(looked) = self.beyond.looked.as_mut().filter(|it| it.folder.path == within) else { return };
        let Some(asked) = looked.asked.take() else { return };
        // The user may want to see something else meanwhile.
        let wanted = asked == looked.wanted();
        match found {
            Ok(changes) if wanted => looked.review.show(changes),
            Ok(_) => {}
            Err(problem) => self.problem = Some(problem),
        }
        if looked.again || !wanted {
            self.look_at_looked();
        }
    }

    fn offered_beyond(&self, texts: &'static crucible_kit::Texts) -> crucible_diff::Offers {
        let looked = self.beyond.looked.as_ref();
        self.offered_with(looked.and_then(|it| it.compared.as_ref()), None, texts)
    }

    /// The files beside the chat are those of the thread's own folder.
    fn open_beyond(&mut self, path: &str, _line: Option<usize>, tx: &mut Tx) {
        if let Some(looked) = &self.beyond.looked {
            let path = below(&looked.folder.path, path);
            self.open_in_usual(&path, tx);
        }
    }
}

/// Which repository it is about, and what its changes are compared to.
pub fn bar(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let which = repository(app, look, layer);
    let against = match &app.beyond.looked {
        None => against::bar(app, look, which.is_some(), layer),
        Some(looked) => compared(looked, look),
    };
    let parts: Vec<_> = which.into_iter().chain(against).collect();
    (!parts.is_empty())
        .then(|| row().key("repository-and-base").min_w(0.0).shrink().gap(12.0).center_y().children(parts))
}

fn compared(looked: &Looked, look: &Look) -> Option<El> {
    if looked.review.source() != &Source::Thread {
        return None;
    }
    let found = looked.compared.as_ref()?;
    let (head, base) = (found.head.as_deref().unwrap_or("HEAD"), found.base.as_deref()?);
    let ink = look.theme.t.muted_foreground;
    let small = |said: &str| text(said.to_owned()).font(font::SMALL).color(ink);
    let first = if looked.review.names_both() {
        head_and_arrow(head, ink)
    } else {
        small(look.texts.against).key("head")
    };
    let first = (!looked.review.names_neither()).then_some(first);
    let base_name = row().key("base").min_w(0.0).max_w(192.0).shrink().child(small(base).truncate());
    let both = row().key("compared").min_w(0.0).shrink().gap(8.0).center_y();
    Some(both.children(first).child(base_name).help(format!("{head} → {base}")))
}

/// Only where the changes are those of a repository, and there is another one.
fn repository(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let texts = look.texts;
    let of_git =
        matches!(app.shown_review().source(), Source::Thread | Source::Uncommitted | Source::Commit(_));
    let others = if of_git && app.reaches_beyond() { app.all_beyond() } else { Vec::new() };
    if others.is_empty() {
        return None;
    }
    let project = app.thread().and_then(|it| it.project).and_then(|it| app.state.projects.get(&it));
    let own = project.map_or("", |it| it.name.as_str());
    let shown = app.beyond.looked.as_ref().map(|it| &it.folder);
    let name = shown.map_or(own, |it| it.name.as_str());
    let trigger = Button::new(name)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .after(&icons::CHEVRON_DOWN)
        .face(look)
        .label(texts.repository_is.replacen("{}", name, 1))
        .min_w(56.0)
        .shrink()
        .max_w(192.0);
    let item = |name: &str, folder: Option<TrackedFolder>| {
        let chosen = shown.map(|it| &it.path) == folder.as_ref().map(|it| &it.path);
        let key = folder.as_ref().map_or_else(|| "own".to_owned(), |it| it.path.replace('/', "|"));
        MenuItem::new(name)
            .key(key)
            .radio(chosen)
            .on_select(move |app: &mut App| app.look_into(folder.clone()))
    };
    let menu = Menu::new("looked-into")
        .label(texts.repositories)
        .trigger(trigger)
        .open_state(&app.beyond.choosing, |app: &mut App| &mut app.beyond.choosing)
        .placement(Placement::BottomStart)
        .max_width(288.0);
    let own = app.lacks_repository().is_none().then(|| item(own, None));
    let menu = own.into_iter().fold(menu, Menu::item);
    let menu = others.into_iter().map(|it| item(&it.name.clone(), Some(it))).fold(menu, Menu::item);
    Some(menu.build(&look.theme.kit, layer))
}
