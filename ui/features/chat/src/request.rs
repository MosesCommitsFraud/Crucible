//! What the agent wants to know before it goes on.

use crucible_kit::Look;
use crucible_proto::{Answer, Question, Request, RequestId, RequestKind, ToolClass};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, spacer, text};
use rune_kit::{Button, ButtonVariant, Markdown};

use crate::{Access, Chat};

/// The card for one open request. `answer` sends the user's decision.
pub fn request<S: 'static>(
    chat: &Chat,
    request: &Request,
    look: &Look,
    access: Access<S>,
    answer: fn(&mut S, RequestId, Answer, &mut Tx),
) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let id = request.id;
    let button = |label: &str, main: bool, reply: Answer| {
        Button::new(label)
            .variant(if main { ButtonVariant::Contrast } else { ButtonVariant::Ghost })
            .on_press(move |state: &mut S, tx: &mut Tx| answer(state, id, reply.clone(), tx))
            .build(&theme.kit)
            .key(if main { "yes" } else { "no" })
    };
    let heading =
        |title: &str| text(title.to_owned()).key("title").font(font::UI_MEDIUM).color(theme.text).wrap();
    let deny = Answer::Deny { reason: String::new() };
    let card = col()
        .key(format!("request-{id}"))
        .w_full()
        .gap(10.0)
        .padding(14.0)
        .radius(size::MESSAGE_RADIUS)
        .border(1.0, theme.line);
    match &request.kind {
        RequestKind::Permission { tool, class, title, .. } => {
            let code = matches!(class, ToolClass::Command);
            let what = text(title.clone())
                .font(if code { font::CODE } else { font::UI })
                .color(theme.text)
                .wrap()
                .wrap_anywhere()
                .selectable(true);
            card.child(heading(texts.permission))
                .child(
                    col()
                        .key("what")
                        .w_full()
                        .max_h(200.0)
                        .scroll(ScrollSpec::default())
                        .radius(size::CONTROL_RADIUS)
                        .fill(theme.code)
                        .child(col().w_full().px(12.0).py(8.0).child(what)),
                )
                .child(
                    row()
                        .key("actions")
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(text(tool.clone()).font(font::SMALL).color(theme.muted))
                        .child(spacer())
                        .child(button(texts.deny, false, deny))
                        .child(button(texts.allow, true, Answer::Allow)),
                )
        }
        RequestKind::Plan { plan } => card
            .child(heading(texts.plan))
            .child(
                col().key("plan").w_full().max_h(360.0).scroll(ScrollSpec::default()).child(
                    Markdown::new(plan.clone())
                        .key(format!("plan-{id}"))
                        .style(theme.markdown())
                        .selectable(true)
                        .build(&theme.kit),
                ),
            )
            .child(
                row()
                    .key("actions")
                    .w_full()
                    .gap(8.0)
                    .justify_end()
                    .child(button(texts.reject_plan, false, deny))
                    .child(button(texts.accept_plan, true, Answer::Allow)),
            ),
        RequestKind::Question { questions } => {
            let chosen = chat.chosen.get(&id);
            let of = |index: usize| chosen.and_then(|it| it.get(index)).map_or(&[][..], Vec::as_slice);
            let complete = (0..questions.len()).all(|index| !of(index).is_empty());
            let choices = (0..questions.len()).map(|index| of(index).to_vec()).collect();
            let send = Button::new(texts.answer)
                .variant(ButtonVariant::Contrast)
                .disabled(!complete)
                .on_press({
                    let reply = Answer::Choices { choices };
                    move |state: &mut S, tx: &mut Tx| answer(state, id, reply.clone(), tx)
                })
                .build(&theme.kit)
                .key("yes");
            let asked = questions.len();
            card.children(
                questions
                    .iter()
                    .enumerate()
                    .map(|(index, it)| question(it, of(index), look, access, (id, index, asked))),
            )
            .child(
                row()
                    .key("actions")
                    .w_full()
                    .gap(8.0)
                    .justify_end()
                    .child(button(texts.deny, false, deny))
                    .child(send),
            )
        }
    }
}

fn question<S: 'static>(
    question: &Question,
    chosen: &[String],
    look: &Look,
    access: Access<S>,
    (id, index, asked): (RequestId, usize, usize),
) -> El {
    let theme = &look.theme;
    let write = access.write;
    let multiple = question.multiple;
    col()
        .key(format!("question-{index}"))
        .w_full()
        .gap(6.0)
        .child(text(question.text.clone()).font(font::UI_MEDIUM).color(theme.text).wrap())
        .children(question.options.iter().map(|option| {
            let on = chosen.contains(&option.label);
            let label = option.label.clone();
            row()
                .key(label.clone())
                .w_full()
                .px(10.0)
                .py(7.0)
                .gap(8.0)
                .radius(size::CONTROL_RADIUS)
                .border(1.0, if on { theme.text } else { theme.line })
                .hover(theme.raised)
                .cursor(Cursor::Pointer)
                .role(if multiple { "checkbox" } else { "radio" })
                .checked(on)
                .label(label.clone())
                .focusable(true)
                .child(
                    col()
                        .grow(1.0)
                        .shrink()
                        .child(text(label.clone()).font(font::UI).color(theme.text).wrap())
                        .children((!option.description.is_empty()).then(|| {
                            text(option.description.clone()).font(font::SMALL).color(theme.muted).wrap()
                        })),
                )
                .children(on.then(|| icon(&icons::CHECK, size::ICON).color(theme.text).a11y_hidden()))
                .on_press(move |state: &mut S| write(state).choose((id, index, asked), &label, multiple))
        }))
}

impl Chat {
    pub(crate) fn choose(
        &mut self,
        (id, index, asked): (RequestId, usize, usize),
        label: &str,
        multiple: bool,
    ) {
        let all = self.chosen.entry(id).or_default();
        all.resize(asked, Vec::new());
        let chosen = &mut all[index];
        if let Some(place) = chosen.iter().position(|it| it == label) {
            chosen.remove(place);
            return;
        }
        if !multiple {
            chosen.clear();
        }
        chosen.push(label.to_owned());
    }
}
