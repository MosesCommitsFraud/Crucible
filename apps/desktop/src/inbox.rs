//! The notifications of the forge in one inbox across all projects. One about a project here leads to its issue
//! or pull request in the window, others to the web. The system tells of a new review request or mention.

use std::collections::HashSet;

use crucible_kit::{Look, Texts, chips, icon_button, working};
use crucible_proto::{Failure, Notice, NoticeAct, NoticeKind, NoticeWhy, Time};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, el, icon, row, spacer, text};
use rune_kit::Switch;

use crate::app::App;
use crate::project::{Listed, hint};
use crate::reason::said;

/// How often the forge is asked again while the window is open.
pub const AGAIN: Time = 3 * 60 * 1000;
/// How long one that was marked done can be brought back before the forge hears of it.
const UNDO: Time = 6 * 1000;

#[derive(Default)]
pub struct Inbox {
    pub shown: bool,
    /// Also those that were read.
    pub all: bool,
    /// Only those about what the user takes part in.
    pub participating: bool,
    pub known: Option<Result<Vec<Notice>, Failure>>,
    asking: bool,
    /// Those the system has told of, or that were there when the window opened.
    told: Option<HashSet<String>>,
    /// Marked done, and when the forge is told so.
    pub leaving: Option<(Notice, Time)>,
    pub failed: Option<Failure>,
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

    pub fn toggle_inbox(&mut self) {
        self.inbox.shown = !self.inbox.shown;
        if self.inbox.shown {
            self.page = None;
            self.look_at_inbox();
        }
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
        // What was marked done stays away until the forge has heard of it.
        let leaving = self.inbox.leaving.as_ref().map(|it| it.0.id.clone());
        let found = found.map(|it| it.into_iter().filter(|it| Some(&it.id) != leaving.as_ref()).collect());
        self.inbox.known = Some(found);
        self.count_unread();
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

    fn act_on_notice(&mut self, id: &str, act: NoticeAct) {
        #[cfg(test)]
        if self.inbox.held {
            return;
        }
        if let Some(link) = &self.link {
            link.act_on_notice(id.to_owned(), act);
        }
    }

    pub fn notice_changed(&mut self, done: Result<(), Failure>) {
        if let Err(failure) = done {
            self.inbox.failed = Some(failure);
            self.look_at_inbox();
        }
    }

    fn notices_mut(&mut self) -> Option<&mut Vec<Notice>> {
        self.inbox.known.as_mut()?.as_mut().ok()
    }

    fn read_notice(&mut self, id: &str) {
        let Some(notice) = self.notices_mut().and_then(|it| it.iter_mut().find(|it| it.id == id)) else {
            return;
        };
        if notice.unread {
            notice.unread = false;
            self.act_on_notice(id, NoticeAct::Read);
            self.count_unread();
        }
    }

    /// Gone at once, but the forge only hears of it after a while, in which it can be brought back.
    fn finish_notice(&mut self, id: &str) {
        self.send_leaving();
        let Some(notices) = self.notices_mut() else { return };
        let Some(at) = notices.iter().position(|it| it.id == id) else { return };
        let notice = notices.remove(at);
        self.inbox.leaving = Some((notice, (self.clock)() + UNDO));
        self.count_unread();
    }

    fn bring_notice_back(&mut self) {
        let Some((notice, _)) = self.inbox.leaving.take() else { return };
        if let Some(notices) = self.notices_mut() {
            let at = notices.partition_point(|it| it.updated > notice.updated);
            notices.insert(at, notice);
        }
        self.count_unread();
    }

    fn send_leaving(&mut self) {
        if let Some((notice, _)) = self.inbox.leaving.take() {
            self.act_on_notice(&notice.id, NoticeAct::Done);
        }
    }

    /// From the clock: what was marked done long enough ago is sent, and the forge is asked again now and then.
    pub fn keep_inbox(&mut self, now: Time) {
        if self.inbox.leaving.as_ref().is_some_and(|it| it.1 <= now) {
            self.send_leaving();
        }
        // Only a real window tells the system, and so only there it is worth asking while nobody looks.
        let wanted = self.inbox.shown || self.herald.is_some();
        if wanted && now / AGAIN != self.now / AGAIN {
            self.look_at_inbox();
        }
    }

    fn unsubscribe_notice(&mut self, id: &str) {
        self.act_on_notice(id, NoticeAct::Unsubscribe);
        self.finish_notice(id);
        // That one is not to be brought back: it is already gone at the forge.
        self.send_leaving();
    }

    /// One about a project here opens in the window, others on the web.
    pub fn open_notice(&mut self, id: &str, tx: &mut Tx) {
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
                self.inbox.shown = false;
                self.new_thread(Some(project));
                self.list_on_page(Listed::Pulls);
                self.view_pull(number);
            }
            (Some(project), NoticeKind::Issue, Some(number)) if !self.has_issues_elsewhere(project) => {
                self.inbox.shown = false;
                self.new_thread(Some(project));
                self.list_on_page(Listed::Issues);
                self.view_issue(number);
            }
            _ if !notice.url.is_empty() => drop(tx.open_url(&notice.url)),
            _ => {}
        }
    }

    /// From a click on what the system showed.
    pub fn open_told_notice(&mut self, id: &str, tx: &mut Tx) {
        self.inbox.shown = true;
        self.page = None;
        self.open_notice(id, tx);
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

pub fn page(app: &App, look: &Look) -> Option<El> {
    if !app.inbox.shown {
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
        Some(Ok(all)) => all.iter().map(|it| entry(app, it, look)).collect(),
    };
    let undo = inbox.leaving.as_ref().map(|(notice, _)| {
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
                text(format!("{}: {}", texts.inbox_done, notice.title))
                    .font(font::UI)
                    .color(theme.text)
                    .shrink()
                    .truncate(),
            )
            .child(spacer())
            .child(crucible_kit::button(look, texts.undo, false, true, App::bring_notice_back).key("undo"))
    });
    let body = col()
        .key("middle")
        .w_full()
        .max_w(look.chat)
        .px(24.0)
        .py(16.0)
        .gap(8.0)
        .child(text(texts.inbox).key("name").font(font::TITLE).color(theme.text).pb(8.0))
        .child(controls)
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
    about.extend(notice.updated.and_then(|at| crate::overview::span(at, app.now)));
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
    let open = id.clone();
    row()
        .key(format!("notice-{id}"))
        .w_full()
        .py(8.0)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}, {}", notice.title, notice.repository))
        .focusable(true)
        .child(dot)
        .child(icon(kind(notice.kind), size::ICON).color(theme.muted).a11y_hidden())
        .child(words)
        .child(actions)
        .on_press(move |app: &mut App, tx: &mut Tx| app.open_notice(&open, tx))
}
