//! What the agent wants to know before it goes on.

use crucible_kit::{Look, button};
use crucible_proto::{Answer, Question, Request, RequestId, RequestKind, ToolClass};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::Markdown;

use crate::{Access, Chat};

/// What one open request asks, above where the user writes. `answer` sends the decision. `waiting` is how many
/// wait in all. `keys` are the keys that refuse and allow a permission or a plan, as far as there are some.
pub fn request<S: 'static>(
    chat: &Chat,
    request: &Request,
    look: &Look,
    access: Access<S>,
    answer: fn(&mut S, RequestId, Answer, &mut Tx),
    waiting: usize,
    keys: [Option<String>; 2],
) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let id = request.id;
    let asks_words = matches!(request.kind, RequestKind::Question { .. });
    let decide = |label: &str, main: bool, reply: Answer| {
        let button = button(look, label, main, true, move |state: &mut S, tx: &mut Tx| {
            answer(state, id, reply.clone(), tx)
        })
        .key(if main { "yes" } else { "no" });
        // The keys decide a permission and a plan, not a question.
        match keys[usize::from(main)].as_ref().filter(|_| !asks_words) {
            Some(keys) => button.help(keys.clone()),
            None => button,
        }
    };
    let count = (waiting > 1).then(|| {
        let said = texts.one_of.replacen("{}", "1", 1).replacen("{}", &waiting.to_string(), 1);
        text(said).key("count").font(font::SMALL).color(theme.muted)
    });
    let heading = |title: &str| {
        let title = text(title.to_owned()).key("title").font(font::UI_MEDIUM).color(theme.text);
        row().key("heading").w_full().gap(8.0).child(title.wrap().grow(1.0).shrink()).children(count.clone())
    };
    let deny = Answer::Deny { reason: String::new() };
    let card = col()
        .key(format!("request-{id}"))
        .w_full()
        .gap(10.0)
        .px(14.0)
        .py(12.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], theme.line);
    match &request.kind {
        RequestKind::Permission { tool, class, title, input } => {
            let code = matches!(class, ToolClass::Command);
            let what = text(title.clone())
                .font(if code { font::CODE } else { font::UI })
                .color(theme.text)
                .wrap()
                .wrap_anywhere()
                .selectable(true);
            // Why and where, as far as the agent says so.
            let said =
                |key: &str| input[key].as_str().map(str::trim).filter(|it| !it.is_empty() && it != title);
            let reason = said("reason").or_else(|| said("description"));
            let reason = reason.map(|it| {
                text(it.to_owned()).key("reason").font(font::UI).color(theme.muted).wrap().max_lines(3)
            });
            let origin = match said("cwd") {
                Some(place) => format!("{tool} · {place}"),
                None => tool.clone(),
            };
            card.child(heading(texts.permission))
                .children(reason)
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
                        .child(
                            text(origin).font(font::SMALL).color(theme.muted).truncate().grow(1.0).shrink(),
                        )
                        .child(decide(texts.deny, false, deny))
                        .child(decide(texts.allow, true, Answer::Allow)),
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
                    .child(decide(texts.reject_plan, false, deny))
                    .child(decide(texts.accept_plan, true, Answer::Allow)),
            ),
        RequestKind::Question { questions } => {
            let chosen = chat.chosen.get(&id);
            let of = |index: usize| chosen.and_then(|it| it.get(index)).map_or(&[][..], Vec::as_slice);
            let complete = (0..questions.len()).all(|index| !of(index).is_empty());
            let choices = (0..questions.len()).map(|index| of(index).to_vec()).collect();
            let reply = Answer::Choices { choices };
            let send = button(look, texts.answer, true, complete, move |state: &mut S, tx: &mut Tx| {
                answer(state, id, reply.clone(), tx)
            })
            .key("yes");
            let asked = questions.len();
            let open = chat.first_open(id, questions.len());
            card.children(count.map(|it| row().w_full().justify_end().child(it)))
                .children(questions.iter().enumerate().map(|(index, it)| {
                    question(it, of(index), look, access, (id, index, asked), index == open)
                }))
                .child(
                    row()
                        .key("actions")
                        .w_full()
                        .gap(8.0)
                        .justify_end()
                        .child(decide(texts.deny, false, deny))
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
    numbered: bool,
) -> El {
    let theme = &look.theme;
    let write = access.write;
    let multiple = question.multiple;
    col()
        .key(format!("question-{index}"))
        .w_full()
        .gap(6.0)
        .child(text(question.text.clone()).font(font::UI_MEDIUM).color(theme.text).wrap())
        .children(question.options.iter().enumerate().map(|(place, option)| {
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
                // The key that chooses it.
                .children((numbered && place < 9 && !on).then(|| {
                    text((place + 1).to_string()).key("number").font(font::SMALL).color(theme.muted)
                }))
                .children(on.then(|| icon(&icons::CHECK, size::ICON).color(theme.text).a11y_hidden()))
                .on_press(move |state: &mut S| write(state).choose((id, index, asked), &label, multiple))
        }))
}

impl Chat {
    /// The first question without an answer, or the last one.
    fn first_open(&self, id: RequestId, asked: usize) -> usize {
        let chosen = self.chosen.get(&id);
        let is_open = |index: &usize| chosen.and_then(|it| it.get(*index)).is_none_or(Vec::is_empty);
        (0..asked).find(is_open).unwrap_or(asked.saturating_sub(1))
    }

    /// Chooses what this number stands for. Returns whether there is such an option.
    pub fn choose_number(&mut self, request: &Request, number: usize) -> bool {
        let RequestKind::Question { questions } = &request.kind else { return false };
        let index = self.first_open(request.id, questions.len());
        let Some(question) = questions.get(index) else { return false };
        let Some(option) = question.options.get(number) else { return false };
        self.choose((request.id, index, questions.len()), &option.label, question.multiple);
        true
    }

    /// Answers the first open question in the user's own words.
    pub fn answer_in_words(&mut self, request: &Request, words: &str) {
        let RequestKind::Question { questions } = &request.kind else { return };
        let index = self.first_open(request.id, questions.len());
        let all = self.chosen.entry(request.id).or_default();
        all.resize(questions.len(), Vec::new());
        if let Some(chosen) = all.get_mut(index) {
            *chosen = vec![words.to_owned()];
        }
    }

    /// The answers to all questions, once there is one to each.
    pub fn answers(&self, request: &Request) -> Option<Answer> {
        let RequestKind::Question { questions } = &request.kind else { return None };
        let choices = self.chosen.get(&request.id)?;
        let complete = choices.len() == questions.len() && choices.iter().all(|it| !it.is_empty());
        complete.then(|| Answer::Choices { choices: choices.clone() })
    }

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
