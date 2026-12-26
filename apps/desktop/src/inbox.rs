//! The notifications of the forge in one inbox across all projects. One about a project here leads to its issue
//! or pull request in the window, and one about checks to their run. The system tells of a new review request or mention.

mod sift;

use std::collections::{HashMap, HashSet};

use crucible_kit::{Look, Texts, chips, icon_button, working};
use crucible_proto::{Failure, Notice, NoticeAct, NoticeKind, NoticeWhy, ProjectId, Time};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, el, icon, row, spacer, text};
use rune_kit::Switch;

use crate::app::App;
use crate::project::{Listed, hint};
use crate::reason::said;
use crate::way::Board;

/// How often the forge is asked again while the window is open.
pub const AGAIN: Time = 3 * 60 * 1000;
/// How long one that was marked done can be brought back before the forge hears of it.
const UNDO: Time = 6 * 1000;
/// Behind so many there may be more.
const MOST: usize = 50;

#[derive(Default)]
pub struct Inbox {
    /// Also those that were read.
    pub all: bool,
    /// Only those about what the user takes part in.
    pub participating: bool,
    pub known: Option<Result<Vec<Notice>, Failure>>,
    asking: bool,
    /// Those the system has told of, or that were there when the window opened.
    told: Option<HashSet<String>>,
    /// Marked done, and when the forge is told so.
    pub leaving: Option<(Vec<Notice>, Time)>,
    /// What was marked done and read here, as of its last change. The forge may still name it for a while, and an
    /// answer from before may be on its way. Only something new brings one back.
    done: HashMap<String, Option<Time>>,
    read: HashMap<String, Option<Time>>,
    /// The one that says more, because nothing in the window is about it.
    open: Option<String>,
    pub failed: Option<Failure>,
    sift: sift::Sift,
    /// A test fills it itself, and what its notices lead to. The forge must hear of neither.
    #[cfg(test)]
    pub held: bool,
}

/// What the window tells the system. Only a real window has someone to tell.
pub enum Heard {
    /// Never what was said: others may see the screen.
    Notice { id: String, title: String, why: NoticeWhy },
    /// How many are unread, and how many threads were told of, for the sign of the program.
    Unread(u32),
}

pub type Herald = Box<dyn Fn(Heard)>;

impl App {
    pub fn look_at_inbox(&mut self) {
        #[cfg(test)]
        if self.inbox.held {
            return;
        }
        if let Some(link) = &self.link
            && !self.inbox.asking
        {
            self.inbox.asking = true;
            link.inbox(self.inbox.all, self.inbox.participating);
        }
    }

    /// Whether it is the page in front. The settings may still lie over it.
    pub fn shows_inbox(&self) -> bool {
        self.board == Some(Board::Inbox)
    }

    /// Wherever the user is, a thread and the settings make way for it.
    pub fn show_inbox(&mut self) {
        if !self.shows_inbox() {
            self.show_board(Board::Inbox);
        }
        self.page = None;
        self.look_at_inbox();
    }

    /// Leads back to where the user was if it is what they see.
    pub fn toggle_inbox(&mut self) {
        if self.shows_inbox() && self.page.is_none() { self.leave_board() } else { self.show_inbox() }
    }

    fn turn_inbox(&mut self, all: bool, participating: bool) {
        (self.inbox.all, self.inbox.participating, self.inbox.known) = (all, participating, None);
        self.inbox.asking = false;
        self.look_at_inbox();
    }

    /// An answer to an older question may come after the turn, and only the one asked now counts.
    pub fn inbox_known(&mut self, all: bool, participating: bool, found: Result<Vec<Notice>, Failure>) {
        if (all, participating) != (self.inbox.all, self.inbox.participating) {
            return;
        }
        self.inbox.asking = false;
        if let Ok(notices) = &found {
            self.tell_of(notices);
        }
        let leaving: HashSet<_> = self.inbox.leaving.iter().flat_map(|it| &it.0).map(|it| &it.id).collect();
        let (done, read) = (&self.inbox.done, &self.inbox.read);
        let known = |of: &HashMap<String, Option<Time>>, it: &Notice| {
            of.get(&it.id).is_some_and(|then| it.updated <= *then)
        };
        let found = found.map(|mut all| {
            all.retain(|it| !leaving.contains(&it.id) && !known(done, it));
            for it in &mut all {
                it.unread &= !known(read, it);
            }
            all
        });
        self.inbox.known = Some(found);
        self.settle_sift();
        self.count_unread();
    }

    fn settle_sift(&mut self) {
        if let Some(Ok(all)) = &self.inbox.known {
            self.inbox.sift.settle(all);
        }
    }

    /// New review requests and mentions, once each. What was there when the window opened is not new.
    fn tell_of(&mut self, notices: &[Notice]) {
        let wanted = self.settings.notices.forge;
        let fresh = self.inbox.told.is_some();
        let told = self.inbox.told.get_or_insert_default();
        let calls =
            |it: &&Notice| it.unread && matches!(it.why, NoticeWhy::ReviewRequested | NoticeWhy::Mention);
        for notice in notices.iter().filter(calls) {
            if told.insert(notice.id.clone())
                && fresh
                && wanted
                && let Some(herald) = &self.herald
            {
                herald(Heard::Notice { id: notice.id.clone(), title: notice.title.clone(), why: notice.why });
            }
        }
    }

    pub fn count_unread(&self) {
        let known = self.inbox.known.as_ref().and_then(|it| it.as_ref().ok());
        if let Some(herald) = &self.herald {
            let unread = known.map_or(0, |it| it.iter().filter(|it| it.unread).count()) + self.unseen.len();
            herald(Heard::Unread(u32::try_from(unread).unwrap_or(u32::MAX)));
        }
    }

    fn act_on_notices(&mut self, ids: Vec<String>, act: NoticeAct) {
        #[cfg(test)]
        if self.inbox.held {
            return;
        }
        if let Some(link) = &self.link {
            link.act_on_notices(ids, act);
        }
    }

    pub fn notices_changed(&mut self, ids: &[String], done: Result<(), Failure>) {
        let failed = done.is_err();
        self.inbox.failed = done.err();
        if failed {
            for id in ids {
                self.inbox.done.remove(id);
                self.inbox.read.remove(id);
            }
        }
        // Those behind them come into sight now.
        if failed || ids.len() >= MOST {
            self.look_at_inbox();
        }
    }

    fn notices_mut(&mut self) -> Option<&mut Vec<Notice>> {
        self.inbox.known.as_mut()?.as_mut().ok()
    }

    pub fn read_notice(&mut self, id: &str) {
        let Some(notice) = self.notices_mut().and_then(|it| it.iter_mut().find(|it| it.id == id)) else {
            return;
        };
        if notice.unread {
            notice.unread = false;
            let updated = notice.updated;
            self.inbox.read.insert(id.to_owned(), updated);
            self.act_on_notices(vec![id.to_owned()], NoticeAct::Read);
            self.count_unread();
        }
    }

    /// Gone at once, but the forge only hears of it after a while, in which it can be brought back.
    pub fn finish_notice(&mut self, id: &str) {
        self.finish_notices(|it| it.id == id);
    }

    /// The same with all that are in sight.
    fn finish_all_notices(&mut self) {
        let all: HashSet<String> = self.sifted().map(|it| it.id.clone()).collect();
        self.finish_notices(|it| all.contains(&it.id));
    }

    fn finish_notices(&mut self, which: impl Fn(&Notice) -> bool) {
        self.send_leaving();
        let Some(notices) = self.notices_mut() else { return };
        let gone: Vec<Notice> = notices.extract_if(.., |it| which(it)).collect();
        if !gone.is_empty() {
            self.inbox.leaving = Some((gone, (self.clock)() + UNDO));
            self.settle_sift();
            self.count_unread();
        }
    }

    fn bring_notices_back(&mut self) {
        let Some((back, _)) = self.inbox.leaving.take() else { return };
        if let Some(notices) = self.notices_mut() {
            for notice in back {
                let at = notices.partition_point(|it| it.updated >= notice.updated);
                notices.insert(at, notice);
            }
        }
        self.count_unread();
    }

    fn send_leaving(&mut self) {
        if let Some((notices, _)) = self.inbox.leaving.take() {
            let ids: Vec<_> = notices.iter().map(|it| it.id.clone()).collect();
            self.inbox.done.extend(notices.into_iter().map(|it| (it.id, it.updated)));
            self.act_on_notices(ids, NoticeAct::Done);
        }
    }

    /// From the clock: what was marked done long enough ago is sent, and the forge is asked again now and then.
    pub fn keep_inbox(&mut self, now: Time) {
        if self.inbox.leaving.as_ref().is_some_and(|it| it.1 <= now) {
            self.send_leaving();
        }
        // Only a real window tells the system, and so only there it is worth asking while nobody looks.
        let wanted = self.shows_inbox() || self.herald.is_some();
        if wanted && now / AGAIN != self.now / AGAIN {
            self.look_at_inbox();
        }
    }

    fn unsubscribe_notice(&mut self, id: &str) {
        self.act_on_notices(vec![id.to_owned()], NoticeAct::Unsubscribe);
        self.finish_notice(id);
        // That one is not to be brought back: it is already gone at the forge.
        self.send_leaving();
    }

    /// One about a project here opens in the window. Any other says where it can be seen, and never leads out by itself.
    pub fn open_notice(&mut self, id: &str) {
        let Some(notice) = self
            .inbox
            .known
            .as_ref()
            .and_then(|it| it.as_ref().ok())
            .and_then(|it| it.iter().find(|it| it.id == id).cloned())
        else {
            return;
        };
        self.read_notice(id);
        match (notice.project, notice.kind, notice.number) {
            (Some(project), NoticeKind::PullRequest, Some(number)) => {
                self.go_to_pull(project, number);
            }
            (Some(project), NoticeKind::Issue, Some(number)) => {
                self.go_to_issue(project, number);
            }
            (Some(project), NoticeKind::Release, _) => self.go_to_list(project, Listed::Releases),
            (Some(project), ..) if notice.why == NoticeWhy::Checks => {
                self.go_to_list(project, Listed::Runs);
                self.find_run(notice.title, notice.updated);
            }
            _ if self.inbox.open.as_deref() == Some(id) => self.inbox.open = None,
            _ => self.inbox.open = Some(id.to_owned()),
        }
    }

    fn go_to_list(&mut self, project: ProjectId, listed: Listed) {
        self.new_thread(Some(project));
        self.list_on_page(listed);
    }

    /// From a click on what the system showed.
    pub fn open_told_notice(&mut self, id: &str) {
        self.show_inbox();
        self.open_notice(id);
    }

    /// How many are unread, for the rail.
    pub fn unread_notices(&self) -> usize {
        self.inbox
            .known
            .as_ref()
            .and_then(|it| it.as_ref().ok())
            .map_or(0, |it| it.iter().filter(|it| it.unread).count())
    }
}

pub fn why(why: NoticeWhy, texts: &Texts) -> &'static str {
    match why {
        NoticeWhy::ReviewRequested => texts.inbox_review_requested,
        NoticeWhy::Mention => texts.inbox_mention,
        NoticeWhy::Assigned => texts.inbox_assigned,
        NoticeWhy::Author => texts.inbox_author,
        NoticeWhy::Comment => texts.inbox_comment,
        NoticeWhy::StateChange => texts.inbox_state_change,
        NoticeWhy::Checks => texts.inbox_checks,
        NoticeWhy::Watching => texts.inbox_watching,
    }
}

fn kind(kind: NoticeKind) -> &'static rune::Icon {
    match kind {
        NoticeKind::Issue => &icons::CIRCLE_DOT,
        NoticeKind::PullRequest => &icons::GIT_PULL_REQUEST,
        NoticeKind::Release => &icons::TAG,
        NoticeKind::Commit => &icons::GIT_COMMIT,
        NoticeKind::Discussion | NoticeKind::Other => &icons::BELL,
    }
}

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    if !app.shows_inbox() {
        return None;
    }
    let (theme, texts) = (&look.theme, look.texts);
    let inbox = &app.inbox;
    let participating = inbox.participating;
    let shown = inbox.known.as_ref().and_then(|it| it.as_ref().ok()).map(Vec::len);
    let counted = |all: bool| shown.filter(|_| inbox.all == all);
    let options = [(texts.inbox_unread, counted(false)), (texts.inbox_all, counted(true))];
    let which = chips(look, texts.inbox, &options, inbox.all as usize, |at| {
        move |app: &mut App| app.turn_inbox(at == 1, participating)
    })
    .key("which");
    let all = inbox.all;
    let mine = Switch::new(participating)
        .key("participating")
        .label(texts.inbox_participating)
        .on_toggle(move |app: &mut App| app.turn_inbox(all, !participating))
        .build(&theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let controls = row()
        .key("controls")
        .w_full()
        .gap(12.0)
        .center_y()
        .flex_wrap()
        .child(which)
        .child(mine)
        .child(spacer())
        .children(inbox.asking.then(|| working(look, theme.muted)))
        .children(shown.is_some_and(|it| it > 0).then(|| {
            crucible_kit::button(look, texts.inbox_clear, false, true, App::finish_all_notices).key("clear")
        }))
        .child(
            icon_button(look, &icons::REFRESH, texts.look_again).key("again").on_press(App::look_at_inbox),
        );
    let failed = inbox
        .failed
        .as_ref()
        .map(|it| text(said(it, texts)).key("failed").font(font::SMALL).color(theme.error).wrap());
    let rows = match &inbox.known {
        None => Vec::new(),
        Some(Err(failure)) => vec![hint(&said(failure, texts), look)],
        Some(Ok(all)) if all.is_empty() => vec![hint(texts.inbox_empty, look)],
        Some(Ok(_)) => app.sifted().map(|it| entry(app, it, look)).collect(),
    };
    let undo = inbox.leaving.as_ref().map(|(notices, _)| {
        let what = match notices.as_slice() {
            [one] => one.title.clone(),
            all => (texts.inbox_cleared)(all.len()),
        };
        row()
            .key("leaving")
            .w_full()
            .h(size::ROW)
            .px(12.0)
            .gap(10.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .fill(theme.raised)
            .child(
                text(format!("{}: {what}", texts.inbox_done))
                    .font(font::UI)
                    .color(theme.text)
                    .shrink()
                    .truncate(),
            )
            .child(spacer())
            .child(crucible_kit::button(look, texts.undo, false, true, App::bring_notices_back).key("undo"))
    });
    let body = col()
        .key("middle")
        .w_full()
        .max_w(look.chat)
        .px(24.0)
        .py(16.0)
        .gap(8.0)
        .child(controls)
        .children(sift::filters(app, look, layer))
        .children(sift::marked(app, look))
        .children(failed)
        .children(undo)
        .child(col().key("notices").w_full().gap(1.0).children(rows));
    Some(
        col()
            .key("inbox")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(rune::ScrollSpec::default())
            .child(row().key("center").w_full().justify_center().child(body)),
    )
}

fn entry(app: &App, notice: &Notice, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let id = notice.id.clone();
    let mut about = vec![notice.repository.clone(), why(notice.why, texts).to_owned()];
    about.extend(notice.updated.map(|at| crate::overview::ago(at, app.now, texts)));
    let dot = el().key("dot").size(8.0, 8.0).radius(4.0).fill(if notice.unread {
        theme.accent
    } else {
        rune::Color::TRANSPARENT
    });
    let title_color = if notice.unread { theme.text } else { theme.muted };
    let title_font = if notice.unread { font::UI_MEDIUM } else { font::UI };
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(notice.title.clone()).key("title").font(title_font).color(title_color).truncate())
        .child(text(about.join(" · ")).key("about").font(font::SMALL).color(theme.muted).truncate());
    let act = |glyph, label: &'static str, key: &str, what: fn(&mut App, &str)| {
        let id = id.clone();
        icon_button(look, glyph, label).key(key.to_owned()).on_press(move |app: &mut App| what(app, &id))
    };
    let actions = row()
        .key("actions")
        .gap(2.0)
        .center_y()
        .children(notice.unread.then(|| act(&icons::EYE, texts.inbox_read, "read", App::read_notice)))
        .child(act(&icons::BELL_OFF, texts.inbox_unsubscribe, "unsubscribe", App::unsubscribe_notice))
        .child(act(&icons::CHECK, texts.inbox_done, "done", App::finish_notice));
    let more = (app.inbox.open.as_ref() == Some(&id)).then(|| {
        let url = notice.url.clone();
        let browse = move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url));
        row()
            .key("more")
            .w_full()
            .pl(size::ICON + 64.0)
            .pr(10.0)
            .pb(10.0)
            .gap(12.0)
            .center_y()
            .child(text(texts.inbox_elsewhere).font(font::SMALL).color(theme.muted).wrap().shrink())
            .child(spacer())
            .children(
                (!notice.url.is_empty())
                    .then(|| crucible_kit::button(look, texts.in_browser, false, true, browse).key("browse")),
            )
    });
    let open = id.clone();
    let line = row()
        .key("line")
        .w_full()
        .py(8.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}, {}", notice.title, notice.repository))
        .focusable(true)
        .child(sift::mark(app, notice, look))
        .child(dot)
        .child(icon(kind(notice.kind), size::ICON).color(theme.muted).a11y_hidden())
        .child(words)
        .child(actions)
        .on_press(move |app: &mut App| app.open_notice(&open));
    col().key(format!("notice-{id}")).w_full().child(line).children(more)
}
