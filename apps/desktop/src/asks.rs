//! What the agent wants to know before it goes on, and how it gets its answer.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use crucible_proto::{
    Answer, Attachment, Command, Delivery, Question, Request, RequestId, RequestKind, ThreadId,
};
use rune::{Key, KeyEvent, TextEdit, Tx};
use rune_kit::MenuState;

use crate::app::App;

/// So long the choice is seen before the next question takes its place.
const SEEN: Duration = Duration::from_millis(200);

#[derive(Default)]
pub struct Asks {
    /// The user's own words for each question.
    own: HashMap<(RequestId, usize), TextEdit>,
    /// Under which name the files for each question are kept among those of the messages.
    files: HashMap<(RequestId, usize), ThreadId>,
    /// When the next question comes by itself.
    goes_on: Option<Instant>,
    /// What else there is to answer to each permission, or to do with a plan.
    menus: HashMap<RequestId, MenuState>,
    closed: MenuState,
    /// Which of those that threads beneath the open one ask is on the pill. The first without.
    pub picked: Option<RequestId>,
    /// Those that were there already when the user came or went on.
    pub met: HashSet<RequestId>,
    /// The long plans that are shown in full.
    pub unfolded: Vec<RequestId>,
    pub saving: Option<crate::plan::save::Saving>,
    /// Where to, as it is being written.
    pub save_as: TextEdit,
}

impl Asks {
    /// Whether this is no thread but the name for the files of a question.
    pub fn names(&self, it: ThreadId) -> bool {
        self.files.values().any(|name| *name == it)
    }

    pub fn menu(&self, id: RequestId) -> &MenuState {
        self.menus.get(&id).unwrap_or(&self.closed)
    }

    pub fn menu_mut(&mut self, id: RequestId) -> &mut MenuState {
        self.menus.entry(id).or_default()
    }
}

/// How an agent is told of a file in an answer.
fn told(file: &Attachment) -> String {
    let kind = if file.image { "image" } else { "file" };
    let quoted = |it: &str| serde_json::Value::from(it).to_string();
    format!("Attached {kind} {}: {}", quoted(&file.name), quoted(&file.path))
}

impl App {
    /// The request that keys and words answer: the first one. A secret is only given in its card.
    pub fn asked(&self) -> Option<&Request> {
        let open = self.open?;
        let own = || self.state.requests_of(open);
        // A plan of the thread itself does not hide it.
        let waits = || own().any(|it| !matches!(it.kind, RequestKind::Plan { .. }));
        // Words that were begun for a thread beneath this one never end up as an answer to another.
        let beneath = self.asked_beneath().filter(|it| self.answers_in_words(it.id) || !waits());
        beneath.or_else(|| own().find(|it| !matches!(it.kind, RequestKind::Secret(_))))
    }

    /// Whether something is written as an answer to it.
    pub fn answers_in_words(&self, id: RequestId) -> bool {
        self.asks.own.iter().any(|(it, words)| it.0 == id && !words.text.trim().is_empty())
    }

    /// What waits in a card of its own.
    pub fn to_decide(&self, thread: ThreadId) -> impl Iterator<Item = &Request> {
        self.state.requests_of(thread).filter(|it| !matches!(it.kind, RequestKind::Question { .. }))
    }

    /// The question that is shown: its place among all of the request.
    pub fn question(&self) -> Option<(RequestId, usize, &[Question])> {
        let request = self.asked()?;
        let RequestKind::Question { questions } = &request.kind else { return None };
        let last = questions.len().checked_sub(1)?;
        Some((request.id, self.chat.question_at(request.id).min(last), questions))
    }

    /// What is written as an answer, in place of the draft of a message.
    pub fn own_answer(&self) -> Option<Option<&TextEdit>> {
        self.question().map(|(id, at, _)| self.asks.own.get(&(id, at)))
    }

    pub fn own_answer_mut(&mut self) -> Option<&mut TextEdit> {
        let (id, at, _) = self.question()?;
        // Others may come while it is being answered.
        if self.asked_beneath().is_some_and(|it| it.id == id) {
            self.asks.picked = Some(id);
        }
        Some(self.asks.own.entry((id, at)).or_insert_with(|| TextEdit::new("")))
    }

    /// To what the files belong that are attached now: to the question that is shown, or to the message.
    pub fn takes_files(&self) -> Option<ThreadId> {
        let question = self.question().and_then(|(id, at, _)| self.asks.files.get(&(id, at)));
        question.copied().or(self.open)
    }

    /// The same before the first one comes.
    pub fn take_files(&mut self) -> Option<ThreadId> {
        if let Some((id, at, _)) = self.question() {
            self.asks.files.entry((id, at)).or_insert_with(ThreadId::new);
        }
        self.takes_files()
    }

    fn files_for(&self, id: RequestId, at: usize) -> Option<&crate::attach::Attached> {
        self.attached.get(&Some(*self.asks.files.get(&(id, at))?))
    }

    /// Own words count more than what is chosen. Files go along by their paths, as no agent takes them otherwise.
    fn answer_to(&self, id: RequestId, at: usize) -> Option<Vec<String>> {
        let own = self.asks.own.get(&(id, at)).map(|it| it.text.trim()).filter(|it| !it.is_empty());
        let files = self.files_for(id, at).map(|it| it.files.as_slice()).unwrap_or_default();
        let files: Vec<_> = files.iter().map(told).collect();
        let files = Some(files.join("\n")).filter(|it| !it.is_empty());
        let answer = match (own, files) {
            (Some(own), Some(files)) => vec![format!("{own}\n\n{files}")],
            (Some(own), None) => vec![own.to_owned()],
            (None, files) => self.chat.chosen(id, at).iter().cloned().chain(files).collect(),
        };
        Some(answer).filter(|it| !it.is_empty())
    }

    /// Whether the question that is shown has its answer, and before the answers are sent every one.
    pub fn is_answered(&self) -> bool {
        self.question().is_some_and(|(id, at, all)| {
            let last = at + 1 == all.len();
            let ready = |at| self.files_for(id, at).is_none_or(|it| it.pending == 0);
            (if last { 0..all.len() } else { at..at + 1 })
                .all(|it| ready(it) && self.answer_to(id, it).is_some())
        })
    }

    /// Goes on to the next question, and after the last one sends the answers.
    pub fn next_question(&mut self) {
        self.asks.goes_on = None;
        let Some((id, at, all)) = self.question().filter(|_| self.is_answered()) else { return };
        let asked = all.len();
        if at + 1 < asked {
            return self.turn_to_question(id, at + 1);
        }
        self.answer(id, Answer::Choices { choices: self.answers() });
    }

    /// What was answered to the questions so far.
    pub fn answers(&self) -> Vec<Vec<String>> {
        let Some((id, _, all)) = self.question() else { return Vec::new() };
        (0..all.len()).filter_map(|it| self.answer_to(id, it)).collect()
    }

    pub fn previous_question(&mut self) {
        if let Some((id, at, _)) = self.question().filter(|it| it.1 > 0) {
            self.asks.goes_on = None;
            self.turn_to_question(id, at - 1);
        }
    }

    /// Looks at the one after or before, answered or not.
    pub fn skip_question(&mut self, on: bool) {
        let Some((id, at, all)) = self.question() else { return };
        let to = if on { Some(at + 1).filter(|it| *it < all.len()) } else { at.checked_sub(1) };
        if let Some(to) = to {
            self.asks.goes_on = None;
            self.turn_to_question(id, to);
        }
    }

    fn turn_to_question(&mut self, id: RequestId, at: usize) {
        self.keep_writing(|app| app.chat.turn_to_question(id, at));
    }

    /// Whoever was writing goes on in the field that `change` puts in its place.
    pub fn keep_writing(&mut self, change: impl FnOnce(&mut Self)) {
        let focused = self.draft().focused;
        change(self);
        if focused != self.draft().focused {
            self.draft_mut().focused = focused;
        }
    }

    /// Chooses an option of the question that is shown. Returns whether there is one at this place.
    pub fn choose(&mut self, place: usize, tx: &mut Tx) -> bool {
        let Some((id, at, all)) = self.question() else { return false };
        let multiple = all[at].multiple;
        let Some(label) = all[at].options.get(place).map(|it| it.label.clone()) else { return false };
        if !self.draft().text.is_empty() {
            self.draft_mut().replace_text("");
        }
        self.chat.choose(id, &label, multiple);
        if !multiple {
            self.asks.goes_on = Some(Instant::now() + SEEN);
            tx.wake_after(SEEN);
        }
        true
    }

    /// Goes on once the choice was seen. Returns whether it did.
    pub fn go_on(&mut self, tx: &mut Tx) -> bool {
        let Some(due) = self.asks.goes_on else { return false };
        let left = due.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.next_question();
        } else {
            tx.wake_after(left);
        }
        left.is_zero()
    }

    /// A number chooses an option, with Alt where the user writes: `writing`.
    pub fn choose_by_key(&mut self, key: &KeyEvent, writing: bool, tx: &mut Tx) -> bool {
        let Key::Text(text) = &key.key else { return false };
        let mods = key.mods;
        if mods.alt != writing || mods.ctrl || mods.cmd || mods.shift {
            return false;
        }
        let digit = text.parse::<usize>().ok().filter(|it| (1..=9).contains(it));
        digit.is_some_and(|it| self.choose(it - 1, tx))
    }

    /// Forgets what belongs to requests that are closed.
    pub fn keep_asks(&mut self) {
        let open = &self.state.requests;
        self.chat.keep_choices(open.values());
        self.asks.own.retain(|it, _| open.contains_key(&it.0));
        // What is still on its way there comes under that name.
        let attached = &mut self.attached;
        self.asks.files.retain(|it, name| {
            let stays =
                open.contains_key(&it.0) || attached.get(&Some(*name)).is_some_and(|it| it.pending > 0);
            if !stays {
                attached.remove(&Some(*name));
            }
            stays
        });
        self.asks.menus.retain(|it, _| open.contains_key(it));
        self.asks.unfolded.retain(|it| open.contains_key(it));
        self.asks.met.retain(|it| open.contains_key(it));
        self.asks.picked.take_if(|it| !open.contains_key(it));
        self.wishes.keep(|it| open.contains_key(it));
    }

    /// The permission or plan that keys can decide: the one that is asked first, while nothing is written. A
    /// question needs an answer.
    pub fn decides(&self) -> Option<RequestId> {
        let shown = self.page.is_none() && self.palette.is_none();
        let asked = self.asked().filter(|it| !matches!(it.kind, RequestKind::Question { .. }))?;
        (shown && !self.written()).then_some(asked.id)
    }

    pub fn decide(&mut self, answer: Answer) {
        if let Some(request) = self.decides() {
            self.answer(request, answer);
        }
    }

    pub fn answer(&mut self, request: RequestId, answer: Answer) {
        // Also one of a thread that is shown beside the open one, or that began for it.
        if let Some(thread) = self.state.requests.get(&request).map(|it| it.thread) {
            self.run(Command::Answer { thread, request, answer });
        }
    }

    /// Whether what is written goes to the agent with the refusal, not as a message after it.
    pub fn refuses_with_words(&self) -> bool {
        self.account().is_some_and(|it| it.provider == "claude") && self.attached().is_empty()
    }

    /// Words instead of a button: a refusal with what to do instead.
    pub fn refuse_in_words(&mut self, request: RequestId) {
        let Some(thread) = self.open else { return };
        let words = self.take_draft(self.open);
        let attachments = self.attached.remove(&self.open).map(|it| it.files).unwrap_or_default();
        let steer = self.steers();
        // An agent that takes nothing while it works does not hear reasons either, so it is told afterwards.
        let told = steer && attachments.is_empty();
        let reason = if told { words.clone() } else { String::new() };
        self.answer(request, Answer::Deny { reason });
        if !told {
            let delivery = if steer { Delivery::Steer } else { Delivery::Queue };
            self.run(Command::Send { thread, text: words, attachments, delivery });
        }
        self.save();
    }
}
