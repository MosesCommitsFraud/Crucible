//! What somebody said about a pull request, and what can be done with it.

use crucible_kit::{Button, Kind, Look, Segments, Size, Tone, badge};
use crucible_proto::{Discussing, Discussion, PullAct, PullDetail, ReactionKind, Remark, Reviewed};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, El, Icon, IntoPressHandler, Key, KeyEvent, TextStyle, Tx, col, icon, row, spacer, text,
};
use rune_kit::{Placement, Popover, TextArea};

use super::{asks, line, quiet, small, who};
use crate::app::App;
use crate::overview;
use crate::pull_list::filters::face;
use crate::pull_list::row::good;
use crate::pulls::{Field, Start};

const BODY: TextStyle = TextStyle::new(14.0, 400.0).lh(22.75);
const FIELD: &str = "pull-text-field";
/// From how long on a remark is cut, until it is unfolded.
const LONG: usize = 2_000;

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

    fn badge(self, look: &Look) -> El {
        let (tone, glyph) = match self {
            Self::Approved => (Tone::Success, &icons::CIRCLE_CHECK),
            Self::Refused => (Tone::Error, &icons::CIRCLE_X),
            Self::Dismissed => (Tone::Outline, &icons::CIRCLE_DASHED),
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

/// The button to write something anew, seen while the pointer is on what it changes.
pub fn pencil<M>(look: &Look, said: &str, on_press: impl IntoPressHandler<M>) -> El {
    let pencil = Button::sign(&icons::PENCIL, said).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0);
    pencil.build(look, on_press).key("edit").group_opacity(0.0, 1.0)
}

/// Opens the field for one of the texts.
pub fn write(app: &mut App, field: Field, now: &str, tx: &mut Tx) {
    app.write_on_pull(field, now);
    tx.focus_when_shown(FIELD, false);
}

/// Whether this text is being written anew.
pub fn is_writing(app: &App, field: &Field) -> bool {
    app.pulls.writing.as_ref().is_some_and(|it| it.0 == *field)
}

/// The frame around a field of several lines.
pub fn frame(look: &Look, field: El) -> El {
    crucible_kit::well(look).key("frame").w_full().px(11.0).py(6.0).child(field.grow(1.0))
}

pub fn is_send(key: &KeyEvent) -> bool {
    key.key == Key::Enter && (key.mods.ctrl || key.mods.cmd) && !key.mods.shift && !key.mods.alt
}

/// The field for a description or a remark, with a look at how it will be.
pub fn editor(app: &App, look: &Look, label: &str, example: &str) -> El {
    let texts = look.texts;
    let Some((_, words)) = &app.pulls.writing else { return row() };
    let saving = matches!(app.pulls.acting, Some(PullAct::Describe { .. } | PullAct::Reword { .. }));
    let preview = app.pulls.preview;
    let names = [texts.markdown_write, texts.markdown_preview];
    let modes = Segments::new("markdown-mode", texts.markdown_mode, &names, Some(usize::from(preview)))
        .build(look, |app: &mut App, at, tx: &mut Tx| {
            app.pulls.preview = at == 1;
            if at == 0 {
                tx.focus_when_shown(FIELD, false);
            }
        });
    let field = if preview {
        let empty = words.text.trim().is_empty();
        let muted = look.theme.t.muted_foreground;
        let body =
            if empty { small(texts.preview_nothing, muted) } else { body(app, "preview", &words.text, look) };
        let frame = col().key("preview").w_full().px(13.0).py(9.0).radius(size::CONTROL_RADIUS);
        frame.border(1.0, line(look)).child(body)
    } else {
        let field = TextArea::new(words)
            .plain()
            .label(label)
            .placeholder(example)
            .width(None)
            .auto_grow(6, 24)
            .return_inserts_newline(true)
            .on_edit(App::pull_writing)
            .on_key_preview(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
                if is_send(key) {
                    app.save_pull_writing();
                    return true;
                }
                key.key == Key::Escape && app.pulls.acting.is_none() && app.pulls.writing.take().is_some()
            })
            .build(&look.theme.kit)
            .key(FIELD);
        frame(look, field)
    };
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Xs).enabled(!saving);
    let words = if saving { texts.saving } else { texts.save };
    let save = Button::new(words).size(Size::Xs).enabled(!saving && app.can_save_pull_writing());
    let acts = row()
        .key("acts")
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(cancel.build(look, |app: &mut App| app.pulls.writing = None).key("cancel"))
        .child(save.build(look, App::save_pull_writing).key("save"));
    col().key("editor").w_full().gap(8.0).child(modes.key("modes")).child(field).child(acts)
}

/// Markdown of others, as it reads on this page.
pub fn body(app: &App, key: &str, said: &str, look: &Look) -> El {
    let page = app.viewed_pull().map_or("", |it| it.url.as_str());
    let color = look.theme.t.foreground;
    let style = look.theme.markdown().body_font(BODY).text(color.alpha(color.a * 0.9));
    crate::pulls::styled(key, &super::numbers::linked(said, page), style, look)
}

/// The words of a remark, or the field to change them.
pub fn words(app: &App, it: &Remark, look: &Look) -> Option<El> {
    let texts = look.texts;
    let field = Field::Remark(it.id.clone());
    if it.can_edit && is_writing(app, &field) {
        return Some(editor(app, look, texts.edit_comment, ""));
    }
    let said = it.body.trim();
    if said.is_empty() && !it.can_edit {
        return None;
    }
    let part = format!("whole-{}", it.id);
    let long = said.chars().count() > LONG;
    let open = app.pulls.is_open(&part, false);
    let shown: String = if long && !open { said.chars().take(LONG).collect() } else { said.to_owned() };
    let more = long.then(|| {
        let words = if open { texts.show_less } else { texts.show_more_text };
        let more = Button::new(words).kind(Kind::GhostMuted).size(Size::Xs);
        more.build(look, move |app: &mut App| app.pulls.turn(&part)).key("more")
    });
    let now = it.body.clone();
    let edit = it.can_edit.then(|| {
        pencil(look, texts.edit_comment, move |app: &mut App, tx: &mut Tx| {
            write(app, field.clone(), &now, tx);
        })
    });
    let said = body(app, &format!("remark-{}", it.id), &shown, look);
    let said = col().key("said").grow(1.0).w(0.0).gap(4.0).items_start().child(said.w_full()).children(more);
    Some(row().key("words").w_full().gap(4.0).items_start().child(said).children(edit))
}

fn picture(kind: ReactionKind) -> &'static str {
    match kind {
        ReactionKind::ThumbsUp => "\u{1f44d}",
        ReactionKind::ThumbsDown => "\u{1f44e}",
        ReactionKind::Laugh => "\u{1f604}",
        ReactionKind::Hooray => "\u{1f389}",
        ReactionKind::Confused => "\u{1f615}",
        ReactionKind::Heart => "\u{2764}\u{fe0f}",
        ReactionKind::Rocket => "\u{1f680}",
        ReactionKind::Eyes => "\u{1f440}",
    }
}

fn name(kind: ReactionKind, look: &Look) -> &'static str {
    let texts = look.texts;
    match kind {
        ReactionKind::ThumbsUp => texts.react_thumbs_up,
        ReactionKind::ThumbsDown => texts.react_thumbs_down,
        ReactionKind::Laugh => texts.react_laugh,
        ReactionKind::Hooray => texts.react_hooray,
        ReactionKind::Confused => texts.react_confused,
        ReactionKind::Heart => texts.react_heart,
        ReactionKind::Rocket => texts.react_rocket,
        ReactionKind::Eyes => texts.react_eyes,
    }
}

/// Which reactions a remark has, each to be joined, and one more to be given.
pub fn reactions(app: &App, it: &Remark, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    if it.reactions.is_empty() && !it.can_react {
        return None;
    }
    let t = &look.theme.t;
    let share = |color: Color, share: f32| color.alpha(color.a * share);
    let pill = |key: String, said: String| {
        row()
            .key(key)
            .h(size::TARGET)
            .min_w(28.0)
            .px(6.0)
            .gap(4.0)
            .center()
            .radius(size::TARGET / 2.0)
            .border(1.0, share(t.border, 0.7))
            .role("button")
            .label(said)
    };
    let live = |pill: El| {
        let pill = pill.cursor(Cursor::Pointer).focusable(true).focus_ring(2.0, 0.0, look.focus);
        pill.hover_border(share(t.primary, 0.6))
    };
    let react = |kind: ReactionKind, on: bool| {
        let id = it.id.clone();
        move |app: &mut App| {
            app.pulls.reacting = None;
            app.act_on_pull(PullAct::React { remark: id.clone(), kind, on });
        }
    };
    let given = it.reactions.iter().filter(|it| it.count > 0).map(|given| {
        let (kind, mine) = (given.kind, given.mine);
        let ink = if mine { t.foreground } else { t.muted_foreground };
        let count = given.count.to_string();
        let words = format!("{}, {count}", name(kind, look));
        let pill = pill(format!("reaction-{kind:?}"), words.clone())
            .help(words)
            .a11y_selected(mine)
            .fill(if mine { share(t.primary, 0.1) } else { share(t.muted, 0.4) })
            .child(text(picture(kind)).key("picture").font(font::SMALL).a11y_hidden())
            .child(text(count).key("count").font(font::even(font::SMALL)).color(ink));
        let pill = if mine { pill.border(1.0, share(t.primary, 0.6)) } else { pill };
        if it.can_react { live(pill).on_press(react(kind, !mine)) } else { pill }
    });
    let given: Vec<El> = given.collect();
    let add = it.can_react.then(|| {
        let id = it.id.clone();
        let open = app.pulls.reacting.as_ref() == Some(&it.id);
        let sign = icon(&icons::SMILE_PLUS, 14.0).color(t.muted_foreground).group_color(t.foreground);
        let trigger = live(pill("react".into(), look.texts.add_reaction.to_owned()))
            .hover_group()
            .child(sign.a11y_hidden())
            .on_press(move |app: &mut App| {
                app.pulls.reacting = if open { None } else { Some(id.clone()) };
            });
        let kinds = ReactionKind::ALL.into_iter().map(|kind| {
            let mine = it.reactions.iter().any(|it| it.kind == kind && it.mine);
            row()
                .key(format!("{kind:?}"))
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .fill(if mine { share(t.primary, 0.1) } else { Color::TRANSPARENT })
                .hover(t.accent)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(name(kind, look))
                .a11y_selected(mine)
                .focusable(true)
                .focus_ring(2.0, -2.0, look.focus)
                .child(text(picture(kind)).font(TextStyle::new(16.0, 400.0).lh(24.0)).a11y_hidden())
                .on_press(react(kind, !mine))
        });
        let popover = Popover::new(format!("react-{}", it.id))
            .trigger(trigger)
            .label(look.texts.add_reaction)
            .open(open)
            .on_close(|app: &mut App| app.pulls.reacting = None)
            .close_on_escape(true)
            .placement(Placement::TopStart)
            .padding(4.0);
        let popover = if open { popover.child(row().key("kinds").gap(2.0).children(kinds)) } else { popover };
        popover.build(&look.theme.kit, layer)
    });
    Some(row().key("reactions").gap(4.0).center_y().flex_wrap().justify_end().children(given).children(add))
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
fn to_answer(app: &App, it: &Discussion, look: &Look) -> Option<El> {
    let answering = app.pulls.answering.as_ref().is_some_and(|(id, _)| *id == it.id);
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
    let (_, said) = app.pulls.answering.as_ref().filter(|(id, _)| *id == it.id)?;
    let busy = app.pulls.discussing.is_some();
    let field = TextArea::new(said)
        .plain()
        .label(texts.discussion_answer_field)
        .placeholder(texts.discussion_answer_field)
        .width(None)
        .auto_grow(2, 12)
        .return_inserts_newline(true)
        .on_edit(App::discussion_answer)
        .on_key_preview(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            if is_send(key) {
                app.send_answer();
                return true;
            }
            key.key == Key::Escape && app.pulls.discussing.is_none() && app.pulls.answering.take().is_some()
        })
        .build(&look.theme.kit)
        .key("answer");
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Xs).enabled(!busy);
    let can = !busy && !said.text.trim().is_empty();
    let send = Button::new(texts.discussion_answer).size(Size::Xs).enabled(can);
    let acts = row()
        .key("acts")
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(cancel.build(look, |app: &mut App| app.pulls.answering = None).key("cancel"))
        .child(send.build(look, App::send_answer).key("send"));
    let key = format!("answer-{}", it.id);
    Some(col().key(key).w_full().gap(8.0).child(frame(look, field)).child(acts))
}

/// Gives a finding of a review to an agent.
fn fix(app: &App, look: &Look, write: impl Fn(&asks::About) -> String + 'static) -> El {
    let busy = app.pulls.starting.is_some();
    let words = if busy { look.texts.preparing } else { look.texts.fix_in_thread };
    let fix = quiet(words, &icons::HAMMER).enabled(!busy);
    fix.build(look, move |app: &mut App, tx: &mut Tx| app.hand_pull_over(Start::Work, &write, tx)).key("fix")
}

/// Who said it, and when, as a way to it on the server.
fn identity(app: &App, it: &Remark, look: &Look) -> El {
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
    // The reactions stand a little higher than the rest.
    let head = row()
        .key("head")
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .py(10.0)
        .gap(8.0)
        .items_start()
        .fill(t.muted.alpha(t.muted.a * 0.25))
        .child(identity(app, it, look).mt(7.0))
        .child(spacer())
        .children(said.map(|it| it.mt(8.0)))
        .children(fix.map(|it| it.mt(3.0)))
        .children(talk.and_then(|it| to_answer(app, it, look)).map(|it| it.mt(3.0)))
        .children(talk.map(|it| settle(app, it, look).mt(3.0)))
        .children(reactions(app, it, look, layer));
    let place = talk.map(|it| col().key("place").w_full().px(12.0).pt(8.0).child(location(it, look)));
    let words = words(app, it, look).map(|it| col().key("body").w_full().px(12.0).py(12.0).child(it));
    col()
        .key(format!("card-{}", it.id))
        .w_full()
        .radius(size::CONTROL_RADIUS)
        .border(1.0, line(look))
        .padding(1.0)
        .hover_group()
        .role("article")
        .child(head)
        .children(place)
        .children(words)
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
    let open = app.pulls.is_open(&part, false);
    let talk = if let Said::Talk(it) = said { Some(*it) } else { None };
    let words = if talk.is_some_and(|it| it.settled) { texts.resolved } else { texts.review_dismissed };
    let more = said.count() - 1;
    let more = (more > 0).then(|| small((texts.replies)(more), t.muted_foreground).key("replies"));
    let arrow = if open { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN };
    let turn = {
        let part = part.clone();
        move |app: &mut App| app.pulls.turn(&part)
    };
    let fold = row()
        .key("fold")
        .h(size::TARGET)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .hover_group()
        .hover(t.muted)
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
        .children(reactions(app, it, look, layer));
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
            .children(self::words(app, it, look))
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
