//! What somebody said about a pull request, and what can be done with it.

use crucible_kit::{Button, Kind, Look, Size, Tone, badge};
use crucible_proto::{Discussing, Discussion, PullDetail, Remark, Reviewed};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Key, KeyEvent, Tx, col, icon, row, spacer, text};
use rune_kit::TextArea;

use super::asks;
use crate::app::App;
use crate::desk::panel::{line, quiet, small, who};
use crate::desk::reactions::reactions;
use crate::desk::{On, talk, words};
use crate::overview;
use crate::pull_list::filters::face;
use crate::pull_list::row::good;
use crate::pulls::Start;

/// The field for an answer.
/// The key of the field for an answer. There may be several at once.
pub fn field(discussion: &str) -> String {
    format!("answer-field-{discussion}")
}

/// How a review decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Approved,
    Refused,
    Dismissed,
}

impl Outcome {
    pub fn of(it: &Remark) -> Option<Self> {
        match it.review {
            _ if it.dismissed => Some(Self::Dismissed),
            Some(Reviewed::Approved) => Some(Self::Approved),
            Some(Reviewed::Refused) => Some(Self::Refused),
            Some(Reviewed::Needed) | None => None,
        }
    }

    pub fn words(self, look: &Look) -> &'static str {
        match self {
            Self::Approved => look.texts.review_approved,
            Self::Refused => look.texts.review_refused,
            Self::Dismissed => look.texts.review_dismissed,
        }
    }

    /// The same after the name of who decided.
    pub fn did(self, look: &Look) -> &'static str {
        match self {
            Self::Approved => look.texts.approved_this,
            Self::Refused => look.texts.refused_this,
            Self::Dismissed => look.texts.dismissed_this,
        }
    }

    /// The same of one that was before the newest commit.
    pub fn stale(self, look: &Look) -> &'static str {
        match self {
            Self::Approved => look.texts.approved_earlier,
            Self::Refused => look.texts.refused_earlier,
            Self::Dismissed => look.texts.dismissed_earlier,
        }
    }

    pub fn color(self, look: &Look) -> Color {
        let t = &look.theme.t;
        match self {
            Self::Approved => good(look),
            Self::Refused => t.destructive,
            Self::Dismissed => t.muted_foreground.alpha(t.muted_foreground.a * 0.7),
        }
    }

    pub fn mark(self) -> &'static Icon {
        match self {
            Self::Approved => &icons::CHECK,
            Self::Refused | Self::Dismissed => &icons::X,
        }
    }

    /// The same in a circle of its own.
    pub fn glyph(self) -> &'static Icon {
        match self {
            Self::Approved => &icons::CIRCLE_CHECK,
            Self::Refused => &icons::CIRCLE_X,
            Self::Dismissed => &icons::CIRCLE_DASHED,
        }
    }

    fn badge(self, look: &Look) -> El {
        let (tone, glyph) = match self {
            Self::Approved => (Tone::Success, self.glyph()),
            Self::Refused => (Tone::Error, self.glyph()),
            Self::Dismissed => (Tone::Outline, self.glyph()),
        };
        let t = &look.theme.t;
        let ink = match self {
            Self::Approved => t.success_foreground,
            Self::Refused => t.destructive_foreground,
            Self::Dismissed => t.foreground,
        };
        // The picture stands within the badge, before its words.
        let sign = icon(glyph, 12.0).key("sign").absolute(4.0, 2.0).color(ink.alpha(ink.a * 0.8));
        badge(look, tone, self.words(look), true).key("outcome").pl(20.0).child(sign.a11y_hidden())
    }
}

/// Settles a discussion, or opens it again.
pub fn settle(app: &App, it: &Discussion, look: &Look) -> El {
    let (words, act) = if it.settled {
        (look.texts.discussion_reopen, Discussing::Reopen)
    } else {
        (look.texts.discussion_settle, Discussing::Settle)
    };
    let id = it.id.clone();
    let button = Button::new(words).kind(Kind::Ghost).size(Size::Xs).enabled(app.pulls.discussing.is_none());
    button.build(look, move |app: &mut App| app.discuss(id.clone(), act.clone())).key("settle")
}

/// The button to answer in a discussion.
pub fn to_answer(app: &App, it: &Discussion, look: &Look) -> Option<El> {
    let answering = app.pulls.answer(&it.id).is_some();
    let id = it.id.clone();
    let button = Button::new(look.texts.discussion_answer).kind(Kind::Ghost).size(Size::Xs);
    let button = button.enabled(app.pulls.discussing.is_none());
    (!answering).then(|| {
        let answer = move |app: &mut App, tx: &mut Tx| app.answer_discussion(id.clone(), tx);
        button.build(look, answer).key("to-answer")
    })
}

/// The answer that is being written.
pub fn answer(app: &App, it: &Discussion, look: &Look) -> Option<El> {
    let texts = look.texts;
    let said = app.pulls.answer(&it.id)?;
    let [edited, pressed, dropped, sent] = std::array::from_fn(|_| it.id.clone());
    let busy = app.pulls.discussing.is_some();
    let field = TextArea::new(said)
        .plain()
        .label(texts.discussion_answer_field)
        .placeholder(texts.discussion_answer_field)
        .width(None)
        .auto_grow(2, 12)
        .return_inserts_newline(true)
        .on_edit(move |app: &mut App| app.discussion_answer(&edited))
        .on_key_preview(move |app: &mut App, key: &KeyEvent, _: &mut Tx| {
            if app.completing_key(key) {
                return true;
            }
            if words::is_send(key) {
                app.send_answer(&pressed);
                return true;
            }
            key.key == Key::Escape && app.drop_answer(&pressed)
        })
        .build(&look.theme.kit)
        .key(self::field(&it.id));
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Xs).enabled(!busy);
    let cancel = cancel.build(look, move |app: &mut App| {
        app.drop_answer(&dropped);
    });
    let can = !busy && !said.text.trim().is_empty();
    let send = Button::new(texts.discussion_answer).size(Size::Xs).enabled(can);
    let acts = row()
        .key("acts")
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(cancel.key("cancel"))
        .child(send.build(look, move |app: &mut App| app.send_answer(&sent)).key("send"));
    let key = format!("answer-{}", it.id);
    Some(col().key(key).w_full().gap(8.0).child(words::frame(look, field)).child(acts))
}

/// Gives a finding of a review to an agent.
pub fn fix(app: &App, look: &Look, write: impl Fn(&asks::About) -> String + 'static) -> El {
    let busy = app.pulls.starting.is_some();
    let words = match app.pull_beside_chat() {
        _ if busy => look.texts.preparing,
        true => look.texts.fix_it,
        false => look.texts.fix_in_thread,
    };
    let fix = quiet(words, &icons::HAMMER).enabled(!busy);
    fix.build(look, move |app: &mut App, tx: &mut Tx| app.hand_pull_over(Start::Work, &write, tx)).key("fix")
}

/// Quotes it, with the talk it opened, in the message to the chat beside it.
pub fn to_chat(app: &App, it: &Remark, talk: Option<&Discussion>, button: Button, look: &Look) -> Option<El> {
    let says = |it: &Remark| !it.body.trim().is_empty();
    let has_words = talk.map_or_else(|| says(it), |it| it.remarks.iter().any(says));
    if !app.pull_beside_chat() || !has_words {
        return None;
    }
    let (it, talk) = (it.clone(), talk.cloned());
    let tell = move |app: &mut App, tx: &mut Tx| {
        app.hand_pull_over(Start::Ask, |about| asks::said(about, &it, talk.as_ref()), tx);
    };
    Some(button.build(look, tell).key("to-chat"))
}

/// Who said it, and when, as a way to it on the server.
pub fn identity(app: &App, it: &Remark, look: &Look) -> El {
    let t = &look.theme.t;
    let login = who(&it.author);
    let when = small(overview::ago(it.at, app.now, look.texts), t.muted_foreground);
    let when = match it.url.clone() {
        Some(url) => row()
            .key("when")
            .min_h(size::TARGET)
            .my(-4.0)
            .center_y()
            .hover_group()
            .cursor(Cursor::Pointer)
            .role("link")
            .label(look.texts.open_comment)
            .help(look.texts.open_comment)
            .focusable(true)
            .focus_ring(2.0, 0.0, look.focus)
            .child(when.group_color(t.foreground))
            .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url))),
        None => when.key("when"),
    };
    let name = text(login.to_owned()).key("author").font(font::SMALL_MEDIUM).color(t.foreground);
    row()
        .key("identity")
        .min_w(0.0)
        .shrink()
        .gap(8.0)
        .center_y()
        .child(
            row()
                .key("who")
                .min_w(0.0)
                .shrink()
                .gap(6.0)
                .center_y()
                .child(face(look, login, 16.0))
                .child(name.truncate().shrink()),
        )
        .child(when)
}

fn location(it: &Discussion, look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    let place = format!("{}:{}", it.path, it.line);
    let code = text(place.clone()).key("place").font(font::SMALL.mono()).color(muted).truncate().shrink();
    let old = it.outdated.then(|| small(look.texts.discussion_outdated, muted).key("outdated"));
    row().key("location").w_full().gap(8.0).center_y().child(code.help(place)).children(old)
}

/// One remark in its frame. `talk` is the discussion it begins.
fn card(
    app: &App,
    it: &Remark,
    talk: Option<&Discussion>,
    is_answer: bool,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let said = match Outcome::of(it) {
        Some(outcome) => Some(outcome.badge(look)),
        None if it.reviews && talk.is_none() && !is_answer => {
            Some(small(texts.reviewed_commented, t.muted_foreground).key("commented"))
        }
        None => None,
    };
    let fix = match talk {
        Some(talk) => {
            let talk = talk.clone();
            Some(fix(app, look, move |about| asks::thread(about, &talk)))
        }
        None if !is_answer && asks::is_finding(it) => {
            let remark = it.clone();
            Some(fix(app, look, move |about| asks::remark(about, &remark)))
        }
        None => None,
    };
    let chat = to_chat(app, it, talk, quiet(texts.add_to_chat, &icons::MESSAGE_SQUARE_PLUS), look);
    // The reactions stand a little higher than the rest.
    let acts = row()
        .key("acts")
        .gap(8.0)
        .items_start()
        .children(said.map(|it| it.mt(8.0)))
        .children(fix.map(|it| it.mt(3.0)))
        .children(chat.map(|it| it.mt(3.0)))
        .children(talk.and_then(|it| to_answer(app, it, look)).map(|it| it.mt(3.0)))
        .children(talk.map(|it| settle(app, it, look).mt(3.0)))
        .children(reactions(app, On::Pull, it, look, layer));
    // Where both have no room, the buttons go below who said it.
    let head =
        talk::card_head(look).flex_wrap().child(identity(app, it, look).mt(7.0)).child(spacer()).child(acts);
    let place = talk.map(|it| col().key("place").w_full().px(12.0).pt(8.0).child(location(it, look)));
    let words = words::words(app, On::Pull, it, look)
        .map(|it| col().key("body").w_full().px(12.0).py(12.0).child(it));
    talk::card(format!("card-{}", it.id), look).child(head).children(place).children(words)
}

/// Something that was said: a remark, or a discussion with its answers.
pub enum Said<'a> {
    Remark(&'a Remark),
    Talk(&'a Discussion),
}

impl<'a> Said<'a> {
    /// All that was said, the newest first. Remarks on lines are in their discussions, where those are known.
    pub fn all(detail: &'a PullDetail) -> Vec<Self> {
        let known = !detail.discussions.is_empty();
        let alone = detail.remarks.iter().filter(|it| !known || it.on.is_none());
        // A review without words and without a verdict only holds remarks on lines.
        let alone = alone.filter(|it| !it.body.trim().is_empty() || Outcome::of(it).is_some());
        let talks = detail.discussions.iter().filter(|it| !it.remarks.is_empty());
        let mut all: Vec<_> = alone.map(Said::Remark).chain(talks.map(Said::Talk)).collect();
        all.sort_by_key(|it| std::cmp::Reverse(it.first().at));
        all
    }

    pub fn first(&self) -> &'a Remark {
        match self {
            Self::Remark(it) => it,
            Self::Talk(it) => &it.remarks[0],
        }
    }

    /// How many remarks it is.
    pub fn count(&self) -> usize {
        match self {
            Self::Remark(_) => 1,
            Self::Talk(it) => it.remarks.len(),
        }
    }

    fn is_done(&self) -> bool {
        self.first().dismissed || matches!(self, Self::Talk(it) if it.settled)
    }

    /// Whether the filter lets it through. What a program decided always counts.
    pub fn is_shown(&self, bots: bool, done: bool) -> bool {
        let first = self.first();
        let quiet = first.bot && Outcome::of(first).is_none_or(|it| it == Outcome::Dismissed);
        (bots || !quiet) && (done || !self.is_done())
    }

    pub fn draw(&self, app: &App, look: &Look, layer: &mut Vec<El>) -> El {
        if self.is_done() {
            return folded(app, self, look, layer);
        }
        match self {
            Self::Remark(it) => card(app, it, None, false, look, layer),
            Self::Talk(it) => col()
                .key(format!("talk-{}", it.id))
                .w_full()
                .gap(8.0)
                .child(card(app, &it.remarks[0], Some(it), false, look, layer))
                .children(answers(app, it, look, layer))
                .children(answer(app, it, look)),
        }
    }
}

fn answers(app: &App, it: &Discussion, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let answers: Vec<El> =
        it.remarks.iter().skip(1).map(|it| card(app, it, None, true, look, layer)).collect();
    let edge = [0.0, 0.0, 0.0, 2.0];
    let answers = (!answers.is_empty()).then(|| {
        col()
            .key("answers")
            .w(0.0)
            .grow(1.0)
            .pl(14.0)
            .gap(8.0)
            .border_sides(edge, line(look))
            .children(answers)
    });
    answers.map(|it| row().key("indent").w_full().pl(16.0).child(it))
}

/// One that is settled or was set aside, on two lines until it is unfolded.
fn folded(app: &App, said: &Said, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts, it) = (&look.theme.t, look.texts, said.first());
    let part = format!("done-{}", it.id);
    let open = app.pulls.desk.is_open(&part, false);
    let talk = if let Said::Talk(it) = said { Some(*it) } else { None };
    let words = if talk.is_some_and(|it| it.settled) { texts.resolved } else { texts.review_dismissed };
    let more = said.count() - 1;
    let more = (more > 0).then(|| small((texts.replies)(more), t.muted_foreground).key("replies"));
    let arrow = if open { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN };
    let turn = {
        let part = part.clone();
        move |app: &mut App| app.pulls.desk.turn(&part)
    };
    let fold = row()
        .key("fold")
        .h(size::TARGET)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .hover_group()
        .hover(look.theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(words)
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(small(words, t.muted_foreground).group_color(t.foreground))
        .child(icon(arrow, 14.0).color(t.muted_foreground).a11y_hidden())
        .on_press(turn.clone());
    let head = row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(identity(app, it, look))
        .child(spacer())
        .children(more)
        .children(talk.filter(|_| open).map(|it| settle(app, it, look)))
        .child(fold)
        .children(reactions(app, On::Pull, it, look, layer));
    let first = it.body.lines().map(str::trim).find(|it| !it.is_empty() && !it.starts_with("<!--"));
    let short = first.filter(|_| !open).map(|it| {
        let short = small(it.to_owned(), t.muted_foreground).truncate().shrink().group_color(t.foreground);
        row()
            .key("short")
            .w_full()
            .min_h(size::TARGET)
            .center_y()
            .hover_group()
            .cursor(Cursor::Pointer)
            .child(short)
            .on_press(turn)
    });
    let rest = open.then(|| {
        col()
            .key("rest")
            .w_full()
            .pt(8.0)
            .gap(12.0)
            .children(words::words(app, On::Pull, it, look))
            .children(talk.and_then(|it| answers(app, it, look, layer)))
    });
    col()
        .key(part)
        .w_full()
        .px(12.0)
        .py(9.0)
        .gap(4.0)
        .radius(size::CONTROL_RADIUS)
        .border(1.0, line(look))
        .hover_group()
        .role("article")
        .child(head)
        .children(talk.map(|it| location(it, look)))
        .children(short)
        .children(rest)
}
