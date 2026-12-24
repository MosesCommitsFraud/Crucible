//! What narrows the inbox to some of its notifications, and what is done to several of them at once.

use std::collections::{BTreeMap, HashSet};

use crucible_kit::{Button, Kind, Look, Size, chips, icon_button};
use crucible_proto::{Notice, NoticeAct, NoticeKind, NoticeWhy};
use crucible_theme::{font, icons, size};
use rune::{El, Tx, row, spacer, text};
use rune_kit::{Checkbox, Menu, MenuItem, MenuState};

use crate::app::App;
use crate::views::GAP;

/// What a notification is about, as the list is narrowed by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    PullRequests,
    Issues,
    Checks,
    Releases,
    Other,
}

impl Sort {
    fn of(it: &Notice) -> Self {
        match it.kind {
            _ if it.why == NoticeWhy::Checks => Self::Checks,
            NoticeKind::PullRequest => Self::PullRequests,
            NoticeKind::Issue => Self::Issues,
            NoticeKind::Release => Self::Releases,
            NoticeKind::Commit | NoticeKind::Discussion | NoticeKind::Other => Self::Other,
        }
    }

    fn name(self, look: &Look) -> &'static str {
        match self {
            Self::PullRequests => look.texts.pull_requests,
            Self::Issues => look.texts.issues,
            Self::Checks => look.texts.checks,
            Self::Releases => look.texts.releases,
            Self::Other => look.texts.inbox_other,
        }
    }
}

#[derive(Default)]
pub struct Sift {
    sort: Option<Sort>,
    repository: Option<String>,
    menu: MenuState,
    marked: HashSet<String>,
    /// Where a press with Shift begins.
    last: Option<String>,
}

impl Sift {
    pub fn takes(&self, it: &Notice) -> bool {
        self.sort.is_none_or(|sort| sort == Sort::of(it))
            && self.repository.as_ref().is_none_or(|name| *name == it.repository)
    }

    /// What is gone cannot be marked, and a filter that nothing is left for would only hide the rest.
    pub fn settle(&mut self, all: &[Notice]) {
        self.marked.retain(|id| all.iter().any(|it| it.id == *id));
        if !all.iter().any(|it| self.takes(it)) {
            (self.sort, self.repository) = (None, None);
        }
    }
}

impl App {
    /// The notifications in sight, in their order.
    pub fn sifted(&self) -> impl Iterator<Item = &Notice> {
        let all = self.inbox.known.iter().flatten().flatten();
        all.filter(|it| self.inbox.sift.takes(it))
    }

    /// Nothing out of sight stays marked.
    fn sift(&mut self, change: impl FnOnce(&mut Sift)) {
        change(&mut self.inbox.sift);
        self.unmark_notices();
    }

    fn unmark_notices(&mut self) {
        self.inbox.sift.marked.clear();
        self.inbox.sift.last = None;
    }

    /// With Shift, everything from the one before on becomes like that one.
    fn mark_notice(&mut self, id: &str, tx: &mut Tx) {
        let ids: Vec<String> = self.sifted().map(|it| it.id.clone()).collect();
        let sift = &mut self.inbox.sift;
        let on = !sift.marked.contains(id);
        let place = |id: &str| ids.iter().position(|it| it == id);
        let Some(at) = place(id) else { return };
        let from = sift.last.as_deref().filter(|_| tx.mods().shift).and_then(place).unwrap_or(at);
        for id in &ids[from.min(at)..=from.max(at)] {
            if on {
                sift.marked.insert(id.clone());
            } else {
                sift.marked.remove(id);
            }
        }
        sift.last = Some(id.to_owned());
    }

    fn mark_all_notices(&mut self) {
        let all: HashSet<String> = self.sifted().map(|it| it.id.clone()).collect();
        let marked = &mut self.inbox.sift.marked;
        *marked = if all.len() == marked.len() { HashSet::new() } else { all };
    }

    fn finish_marked_notices(&mut self) {
        let marked = std::mem::take(&mut self.inbox.sift.marked);
        self.finish_notices(|it| marked.contains(&it.id));
    }

    fn read_marked_notices(&mut self) {
        let marked = std::mem::take(&mut self.inbox.sift.marked);
        let mut read = Vec::new();
        for notice in self.notices_mut().into_iter().flatten() {
            if notice.unread && marked.contains(&notice.id) {
                notice.unread = false;
                read.push((notice.id.clone(), notice.updated));
            }
        }
        if !read.is_empty() {
            let ids = read.iter().map(|it| it.0.clone()).collect();
            self.inbox.read.extend(read);
            self.act_on_notices(ids, NoticeAct::Read);
            self.count_unread();
        }
    }
}

/// The kinds there are, and the repositories. Neither is there while it would leave no choice.
pub fn filters(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (sift, texts) = (&app.inbox.sift, look.texts);
    let all: Vec<&Notice> = app.inbox.known.iter().flatten().flatten().collect();
    let mut kinds: BTreeMap<Sort, usize> = BTreeMap::new();
    let mut places: BTreeMap<&str, usize> = BTreeMap::new();
    for it in all {
        // Each says how many there are with the other as it is.
        let here = sift.repository.as_ref().is_none_or(|name| *name == it.repository);
        *kinds.entry(Sort::of(it)).or_default() += usize::from(here);
        *places.entry(&it.repository).or_default() +=
            usize::from(sift.sort.is_none_or(|sort| sort == Sort::of(it)));
    }
    let by_kind = (kinds.len() > 1).then(|| {
        let sorts: Vec<Option<Sort>> = [None].into_iter().chain(kinds.keys().copied().map(Some)).collect();
        let name = |it: &Option<Sort>| match it {
            Some(sort) => (sort.name(look), Some(kinds[sort])),
            None => (texts.filter_all, None),
        };
        let options: Vec<_> = sorts.iter().map(name).collect();
        let chosen = sorts.iter().position(|it| *it == sift.sort).unwrap_or(0);
        chips(look, texts.inbox_of_kind, &options, chosen, |at| {
            let sort = sorts[at];
            move |app: &mut App| app.sift(|it| it.sort = sort)
        })
        .key("kinds")
    });
    let by_place = (places.len() > 1).then(|| {
        let now = sift.repository.as_deref();
        let said = format!("{}: {}", texts.inbox_of_repository, now.unwrap_or(texts.filter_all));
        let face = Button::new(now.unwrap_or(texts.inbox_of_repository)).glyph(&icons::FOLDER).said(&said);
        let face = face.kind(Kind::GhostMuted).size(Size::Sm).on(sift.menu.is_open()).face(look).max_w(224.0);
        let menu = Menu::new("inbox-by-repository")
            .label(texts.inbox_of_repository)
            .trigger(face)
            .gutter(GAP)
            .open_state(&sift.menu, |app: &mut App| &mut app.inbox.sift.menu);
        let item = |name: &str, count: Option<usize>, to: Option<String>| {
            let on = sift.repository == to;
            let item = MenuItem::new(name).key(name).selected(on).checked(on);
            let item = if let Some(count) = count { item.shortcut(count.to_string()) } else { item };
            item.on_select(move |app: &mut App| app.sift(|it| it.repository = to.clone()))
        };
        let all = item(texts.filter_all, None, None);
        let items = places.iter().map(|(name, count)| item(name, Some(*count), Some((*name).to_owned())));
        [all].into_iter().chain(items).fold(menu, Menu::item).build(&look.theme.kit, layer)
    });
    (by_kind.is_some() || by_place.is_some()).then(|| {
        row()
            .key("sift")
            .w_full()
            .gap(8.0)
            .center_y()
            .flex_wrap()
            .children(by_kind)
            .child(spacer())
            .children(by_place)
    })
}

/// How many are marked, and what can be done to them.
pub fn marked(app: &App, look: &Look) -> Option<El> {
    let (theme, texts, count) = (&look.theme, look.texts, app.inbox.sift.marked.len());
    if count == 0 {
        return None;
    }
    let every = count == app.sifted().count();
    let all = Checkbox::new(every)
        .indeterminate(!every)
        .label(texts.inbox_mark_all)
        .hide_label()
        .on_toggle(App::mark_all_notices)
        .build(&theme.kit);
    let all = large(all).key("every");
    let unread = app.sifted().any(|it| it.unread && app.inbox.sift.marked.contains(&it.id));
    let act = |label, key: &str, what: fn(&mut App)| {
        crucible_kit::button(look, label, false, true, what).key(key.to_owned())
    };
    let bar = row()
        .key("marked")
        .w_full()
        .h(40.0)
        .pl(10.0)
        .pr(6.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(theme.raised)
        .child(all)
        .child(text((texts.inbox_marked)(count)).key("count").font(font::UI).color(theme.text))
        .child(spacer())
        .children(unread.then(|| act(texts.inbox_read, "read", App::read_marked_notices)))
        .child(act(texts.inbox_done, "done", App::finish_marked_notices))
        .child(icon_button(look, &icons::X, texts.inbox_unmark).key("none").on_press(App::unmark_notices));
    Some(bar)
}

/// The box in front of a notification.
pub fn mark(app: &App, notice: &Notice, look: &Look) -> El {
    let id = notice.id.clone();
    let mark = Checkbox::new(app.inbox.sift.marked.contains(&id))
        .label(format!("{}: {}", look.texts.inbox_mark, notice.title))
        .hide_label()
        .on_toggle_tx(move |app: &mut App, tx: &mut Tx| app.mark_notice(&id, tx))
        .build(&look.theme.kit);
    large(mark).key("mark")
}

/// A box alone is smaller than what is easy to hit. What is around it stays where it is.
fn large(check: El) -> El {
    let around = (size::TARGET - 16.0) / 2.0;
    check.size(size::TARGET, size::TARGET).justify_center().ml(-around).mr(-around)
}
