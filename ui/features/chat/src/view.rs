//! The conversation as a column of rows that follows its end.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{FRESH, ItemId, ItemKind, Retry, SecretEnd, Time, ToolState, UNKEPT, compacted_in};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, GrowthSpec, ScrollSpec, Tx, col, row, text};

use crate::rows::Row;
use crate::{Access, Chat, earlier};

/// Above the first row and below the last one.
const END: f32 = 24.0;
/// From here on up, there is a button back to the end.
const FAR: f32 = 120.0;

/// Between two messages of the user that follow each other.
const JOINED: f32 = 2.0;

/// The space at the sides of the conversation and of what belongs to it.
pub const GUTTER: f32 = 48.0;

/// What comes below the last line.
pub type After<S> = fn(&S, &Look) -> Vec<El>;

/// What moves along with the conversation but is not said in it.
pub struct Around<S> {
    /// Above the first line.
    pub before: Option<El>,
    pub after: Option<After<S>>,
}

/// The whole conversation in `room` points, following its end while the user is there.
/// What still runs is timed up to `now`.
pub fn transcript<S: 'static>(
    chat: &Chat,
    look: &Look,
    now: Time,
    room: f32,
    access: Access<S>,
    Around { before, after }: Around<S>,
) -> El {
    // The pill of the window leads there too.
    let at_end = if access.says_status { scroll_to_end(chat, look) } else { None };
    let look = look.clone();
    let (read, write) = (access.read, access.write);
    let wide = (room - 2.0 * GUTTER).min(look.chat);
    let rows = chat.rows.len() + usize::from(after.is_some());
    let before = before.map(|it| {
        let it = col().w_full().max_w(look.chat).shrink().child(it);
        row().key("before").w_full().px(GUTTER).pt(8.0).justify_center().child(it)
    });
    let talk = col()
        .key(chat.place())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .opacity(if chat.waits_to_begin() { 0.0 } else { 1.0 })
        .scroll(ScrollSpec::stick_bottom())
        .on_scroll_tail_gap(FAR, move |state: &mut S, far| write(state).is_away(far))
        .children(before)
        .child(earlier::above(chat, &look, access).min_h(END))
        // The text does not break off hard above where the user writes.
        .child(
            col()
                .key("rows")
                .w_full()
                .growth(GrowthSpec::default())
                .on_selection_change(move |state: &mut S, change, tx: &mut Tx| {
                    if !write(state).selects(change) {
                        tx.live_only();
                    }
                })
                .virtual_rows(
                    rows,
                    60.0,
                    move |state: &S, index| {
                        read(state).rows.get(index).map_or_else(|| "after".into(), Row::key).into()
                    },
                    move |state: &S, index| {
                        let chat = read(state);
                        let Some(shown) = chat.rows.get(index) else {
                            let after = after.map(|it| it(state, &look)).unwrap_or_default();
                            let after = col().w_full().max_w(look.chat).shrink().gap(6.0).children(after);
                            return row().w_full().px(GUTTER).pb(END).justify_center().child(after);
                        };
                        let next = chat.rows.get(index + 1);
                        let closes = match next {
                            Some(next) => matches!(next, Row::User(_) | Row::OnItsOwn(_)),
                            None => !chat.working(),
                        };
                        let lane = match shown {
                            Row::Page(_) => (access.page_lane)(state, room - 2.0 * GUTTER),
                            _ => look.chat,
                        };
                        let rows =
                            Rows { chat, look: &look, wide, now, numbers: (access.numbers)(state), access };
                        let previous = index.checked_sub(1).and_then(|it| chat.rows.get(it));
                        let own = rows.is_own(Some(shown));
                        let joined = [previous, next].map(|it| own && rows.is_own(it));
                        let mut content = match shown {
                            Row::User(id) => rows.user(state, *id, joined),
                            Row::Page(id) => rows.page(state, *id, lane.min(room - 2.0 * GUTTER)),
                            _ => rows.row(state, shown, closes),
                        };
                        // What was gone to from elsewhere is marked as a whole. A search marks its words.
                        let is_sought = |it: &ItemId| chat.sought.is_some_and(|sought| sought.1 == *it);
                        if !chat.finds_words()
                            && matches!(shown, Row::User(it) | Row::Answer(it) if is_sought(it))
                        {
                            let mark = look.theme.found.bg.alpha(0.3);
                            content = content.fill(mark).radius(size::MESSAGE_RADIUS);
                        }
                        let last = if next.is_none() && after.is_none() { END } else { 0.0 };
                        let (above, below) = match shown {
                            // Nothing is there.
                            Row::Since(_) | Row::Working(_) if !access.says_status => (0.0, 0.0),
                            Row::User(_) if joined[1] => (0.0, JOINED),
                            _ => space(shown, next, closes),
                        };
                        row()
                            .w_full()
                            .px(GUTTER)
                            .pt(above)
                            .pb(below + last)
                            .justify_center()
                            .child(content.w_full().max_w(lane).shrink())
                    },
                )
                .on_visible_rows(move |state: &mut S, rows| write(state).sees(rows)),
        );
    col().key("talk").w_full().grow(1.0).min_h(0.0).child(talk).children(at_end)
}

/// Above and below a row.
fn space(row: &Row, next: Option<&Row>, closes: bool) -> (f32, f32) {
    match row {
        Row::User(_) => (0.0, 16.0),
        Row::Answer(_) => (2.0, if closes { 18.0 } else { 10.0 }),
        Row::Worked(..) | Row::Since(_) => (0.0, 6.0),
        Row::Update(id) if next == Some(&Row::Answer(*id)) => (0.0, 2.0),
        _ if next.is_some_and(Row::is_step) => (0.0, 0.0),
        Row::Ended(_) | Row::OnItsOwn(_) => (0.0, 16.0),
        _ => (0.0, 8.0),
    }
}

/// Only there while the end is out of sight.
fn scroll_to_end(chat: &Chat, look: &Look) -> Option<El> {
    let button = Button::new(look.texts.scroll_to_end).kind(Kind::Glass).size(Size::Xs);
    let button = button.glyph(&icons::CHEVRON_DOWN);
    let place = chat.place();
    chat.far.then(|| {
        let button = button.build(look, move |_: &mut (), tx: &mut Tx| tx.scroll_to_bottom(place));
        row().key("to-end").absolute(0.0, 0.0).w_full().h_full().child(button)
    })
}

pub(crate) struct Rows<'a, S> {
    pub(crate) chat: &'a Chat,
    pub(crate) look: &'a Look,
    /// How wide a row is.
    pub(crate) wide: f32,
    pub(crate) now: Time,
    /// Whether `#12` stands for a pull request or an issue.
    pub(crate) numbers: bool,
    pub(crate) access: Access<S>,
}

impl<S: 'static> Rows<'_, S> {
    /// `closes` says that nothing of the same turn comes after it.
    fn row(&self, state: &S, shown: &Row, closes: bool) -> El {
        match shown {
            Row::User(id) => self.user(state, *id, [false, false]),
            Row::Answer(id) => self.answer(state, *id, closes),
            Row::Steps(ids) if self.is_going_on(ids) => self.activity(state, shown.key(), ids),
            Row::Steps(ids) => self.steps(state, shown.key(), ids),
            Row::Todo(id) => self.step(state, *id, false),
            Row::Task(id, children) => self.task(*id, children),
            Row::Flow(id) => self.flow(*id),
            Row::Notice(id) => self.notice(state, *id),
            Row::Page(id) => self.page(state, *id, self.wide),
            Row::Compacts(turn) => self.compacts(*turn),
            Row::OnItsOwn(_) => self.line(None, self.look.texts.on_its_own),
            Row::Worked(turn) => self.worked(shown.key(), *turn),
            Row::Update(id) => self.update(shown.key(), *id),
            Row::Since(_) | Row::Working(_) if !self.access.says_status => col(),
            Row::Since(turn) => self.since(*turn),
            Row::Working(_) => self.working(),
            Row::Ended(turn) => self.ended(*turn),
        }
    }

    /// That the provider did not answer, how often it was asked again, and why.
    fn retry(&self, retry: &Retry) -> El {
        let texts = self.look.texts;
        let tries = match retry.most {
            Some(most) => format!("{}/{most}", retry.attempt),
            None => retry.attempt.to_string(),
        };
        let said = match retry.state {
            ToolState::Running => texts.provider_retrying,
            ToolState::Done => texts.provider_recovered,
            ToolState::Failed if retry.limited => texts.provider_limited,
            ToolState::Failed => texts.provider_failed_after,
            ToolState::Cancelled => texts.provider_retry_stopped,
        };
        let mut said = format!("{} · {}", said.replacen("{}", &tries, 1), retry.why);
        if let Some(wait) = retry.wait.filter(|it| *it > 0 && retry.state == ToolState::Running) {
            // Tenths of a second say enough.
            let tenths = wait.div_ceil(100);
            let wait = if tenths.is_multiple_of(10) {
                (tenths / 10).to_string()
            } else {
                format!("{}{}{}", tenths / 10, texts.decimal_point, tenths % 10)
            };
            said.push(' ');
            said.push_str(&texts.provider_retry_in.replacen("{}", &wait, 1));
        }
        self.line(Some(&icons::REFRESH), &said)
    }

    fn notice(&self, state: &S, id: ItemId) -> El {
        let text = match self.chat.item(id).map(|it| &it.kind) {
            Some(ItemKind::Notice { text }) => text,
            Some(ItemKind::Retry(retry)) => return self.retry(retry),
            _ => return col(),
        };
        if let Some(rest) = compacted_in(text) {
            let texts = self.look.texts;
            let says = rest.map(|it| texts.compacted_after.replacen("{}", it, 1));
            return self.compacted(says.as_deref().unwrap_or(texts.compacted), None);
        }
        if text == crucible_proto::UNTOLD {
            return self.line(Some(&icons::INFO), self.look.texts.session_untold);
        }
        if text == crucible_proto::LOST {
            return self.line(Some(&icons::INFO), self.look.texts.session_lost);
        }
        if text == FRESH {
            return self.line(Some(&icons::ERASER), self.look.texts.new_session);
        }
        if text == UNKEPT {
            return self.line(Some(&icons::INFO), self.look.texts.files_unkept);
        }
        if let Some(server) = crucible_proto::wants_sign_in(text) {
            let said = self.look.texts.server_wants_sign_in.replacen("{}", server, 1);
            let line = self.line(Some(&icons::INFO), &said);
            let act = (self.access.can_sign_in)(state).then(|| self.sign_in(server));
            return line.children(act);
        }
        if let Some((label, how)) = crucible_proto::ended_secret(text) {
            let (sign, said) = match how {
                SecretEnd::Saved => (&icons::CHECK, self.look.texts.secret_saved),
                SecretEnd::Declined => (&icons::MINUS, self.look.texts.secret_declined),
                SecretEnd::Ended => (&icons::MINUS, self.look.texts.secret_ended),
            };
            return self.line(Some(sign), &format!("{label} · {said}"));
        }
        let omitted = crucible_proto::omitted_in(text).map(self.look.texts.messages_omitted);
        self.line(Some(&icons::INFO), omitted.as_deref().unwrap_or(text))
    }

    fn sign_in(&self, server: &str) -> El {
        let (look, act) = (self.look, self.access.sign_in);
        let (words, server) = (look.texts, server.to_owned());
        let said = text(words.sign_in).font(font::UI_MEDIUM).color(look.theme.t.foreground);
        row()
            .key("sign-in")
            .h(size::TARGET)
            .my(-1.0)
            .center_y()
            .cursor(Cursor::Pointer)
            .role("button")
            .label(words.sign_in_to.replacen("{}", &server, 1))
            .focusable(true)
            .focus_ring(2.0, 2.0, look.focus)
            .child(said)
            .on_press(move |state: &mut S| act(state, &server))
    }
}
