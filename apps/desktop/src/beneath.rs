//! Subagents and side chats of the open thread that wait for the user. Nobody would look for them in their own threads.

use std::collections::BTreeSet;

use crucible_kit::{KeepsFocus, Look};
use crucible_proto::ThreadId;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, text};

use crate::app::App;
use crate::approval;

/// Higher than this, the permissions scroll.
const HIGH: f32 = 320.0;

/// What a thread waits for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Need {
    Approval,
    Answer,
}

impl App {
    /// All threads that began for the open one, also those of its subagents, and its side chats.
    fn beneath(&self) -> BTreeSet<ThreadId> {
        let Some(open) = self.open else { return BTreeSet::new() };
        let (mut all, mut parents) = (BTreeSet::new(), vec![open]);
        while let Some(parent) = parents.pop() {
            let tasks = self.tasks.iter().filter(|it| *it.1 == parent).map(|it| *it.0);
            let sides = self.state.threads.values().filter(|it| it.side == Some(parent)).map(|it| it.id);
            parents.extend(tasks.chain(sides).filter(|it| *it != open && all.insert(*it)));
        }
        all
    }

    fn need(&self, thread: ThreadId) -> Option<Need> {
        let first = self.state.requests_of(thread).next()?;
        let question = first.kind.wants_input();
        Some(if question { Need::Answer } else { Need::Approval })
    }

    fn waiting_beneath(&self) -> Vec<(ThreadId, Need)> {
        self.beneath().into_iter().filter_map(|it| Some((it, self.need(it)?))).collect()
    }

    fn asking_beneath(&self) -> impl Iterator<Item = ThreadId> {
        self.beneath().into_iter().filter(|it| self.to_decide(*it).next().is_some())
    }

    fn name_beneath(&self, thread: ThreadId) -> &str {
        self.state.threads.get(&thread).map_or("", |it| it.title.as_str())
    }
}

/// Their permissions, to be decided above the field for the open thread.
pub fn approvals(app: &App, look: &Look) -> Option<El> {
    let t = &look.theme.t;
    let shown = app.asking_beneath().map(|thread| {
        let from = look.texts.approval_from.replacen("{}", app.name_beneath(thread), 1);
        let from = text(from).key("from").font(font::SMALL_MEDIUM).color(t.foreground).wrap();
        col()
            .key(format!("from-{thread}"))
            .w_full()
            .gap(6.0)
            .child(from)
            .children(approval::cards(app, look, thread))
    });
    let shown: Vec<_> = shown.collect();
    let all = col().w_full().gap(8.0).children(shown.iter().cloned());
    let all = col().key("beneath").w_full().max_h(HIGH).pb(8.0).scroll(ScrollSpec::default()).child(all);
    (!shown.is_empty()).then_some(all)
}

pub fn menus(app: &App, look: &Look, layer: &mut Vec<El>) {
    for thread in app.asking_beneath() {
        approval::menus(app, look, thread, layer);
    }
}

/// Which of them wait, at the end of the conversation. Not while the open thread itself waits.
pub fn line(app: &App, look: &Look) -> Option<El> {
    if app.open.is_some_and(|it| app.state.requests_of(it).next().is_some()) {
        return None;
    }
    let waiting = app.waiting_beneath();
    let (first, need) = *waiting.first()?;
    let (t, texts) = (&look.theme.t, look.texts);
    let glyph = if need == Need::Approval { &icons::SHIELD_QUESTION_MARK } else { &icons::MESSAGE_CIRCLE };
    let sign = icon(glyph, 14.0).key("sign").color(t.info_foreground).a11y_hidden();
    let title = text(says(app, look, &waiting)).key("title").font(font::SMALL).color(t.muted_foreground);
    let names = waiting.iter().map(|(it, _)| {
        let name = app.name_beneath(*it);
        let said = text(name.to_owned()).font(font::SMALL).color(t.muted_foreground).truncate();
        press(said, name, *it).key(format!("name-{it}"))
    });
    let act = if need == Need::Approval { texts.open_approval } else { texts.open_question };
    let said = text(act).font(font::SMALL_MEDIUM).color(t.foreground);
    let act = press(said, act, first).key("open");
    let line = row().key("waiting-beneath").w_full().px(4.0).pb(8.0).gap(6.0).center_y();
    Some(line.child(sign).child(title).children(names).child(act))
}

/// Words that lead to a thread.
fn press(said: El, says: &str, thread: ThreadId) -> El {
    row()
        .shrink()
        .min_h(size::TARGET)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(says)
        .focusable(true)
        .keeps_focus()
        .on_press(move |app: &mut App, tx: &mut Tx| app.open_named(Some(thread), tx))
        .child(said.shrink())
}

fn says(app: &App, look: &Look, waiting: &[(ThreadId, Need)]) -> String {
    let texts = look.texts;
    let approvals = waiting.iter().filter(|it| it.1 == Need::Approval).count();
    let sides = waiting.iter().filter(|it| app.state.threads.get(&it.0).is_some_and(|it| it.side.is_some()));
    let who = match sides.count() {
        0 => texts.subagents_wait,
        it if it == waiting.len() => texts.side_chats_wait,
        _ => texts.threads_wait,
    };
    let what = match (approvals, waiting.len()) {
        (0, 1) => texts.one_needs_input,
        (_, 1) => texts.one_needs_approval,
        (0, _) => texts.need_input,
        (some, all) if some == all => texts.need_approval,
        _ => texts.need_you,
    };
    what.replacen("{}", &who(waiting.len()), 1)
}
