//! Writing a pull request in the user's own words, and the question before one is merged.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Merging, Pull};
use crucible_theme::{font, size};
use rune::{El, TextEdit, Tx, col, text};
use rune_kit::{SegmentedControl, Switch, TextArea};

use super::message::framed;
use super::{Doing, Leaving, Onward, Step, Writing};
use crate::app::App;
use crate::sheet::Sheet;

const TITLE: &str = "pull-title";
const BODY: &str = "pull-body";
const WIDTH: f32 = 512.0;
const WAYS: [Merging; 3] = [Merging::Squash, Merging::Merge, Merging::Rebase];

impl App {
    /// A single commit already says what it is about. Several are listed below the thread's title. If a model
    /// writes, all of that is its work.
    pub fn start_pull(&mut self, tx: &mut Tx) {
        if !self.can_open_pull() {
            return;
        }
        let writes = self.writing.as_ref().is_some_and(|it| it.forge_writer.is_some());
        let thread = self.thread().filter(|_| !writes);
        let title = thread.map(|it| it.title.clone()).unwrap_or_default();
        // On GitHub this links the pull request with the issue the branch was started for.
        let closes = thread.and_then(|it| it.branch.as_deref()).and_then(crate::branch::issue);
        let Some(leaving) = &mut self.leaving else { return };
        let (title, body) = match leaving.found.beyond.as_slice() {
            _ if writes => Default::default(),
            [only] => (only.title.clone(), String::new()),
            all => {
                let lines: Vec<_> = all.iter().rev().map(|it| format!("- {}", it.title)).collect();
                (title, lines.join("\n"))
            }
        };
        let closes = closes.map(|it| format!("Closes #{it}"));
        let parts: Vec<_> = closes.into_iter().chain((!body.is_empty()).then_some(body)).collect();
        leaving.onward = Onward::Stay;
        let (title, body) = (TextEdit::new(&title), TextEdit::new(parts.join("\n\n")));
        leaving.pull = Some(Writing { title, body, draft: false });
        tx.focus_when_shown(TITLE, false);
    }

    /// What is empty is written from what the branch has.
    pub(super) fn open_pull(&mut self, title: String, body: String, draft: bool) {
        let since = (self.clock)();
        if !self.can_open_pull() {
            return;
        }
        if let (Some(thread), Some(link), Some(leaving)) = (self.spot(), &self.link, &mut self.leaving)
            && !leaving.busy()
        {
            link.open_pull(thread, title, body, draft, true);
            (leaving.doing, leaving.did) = (Some(Doing { step: Step::Open, since }), None);
            leaving.onward = Onward::Stay;
        }
    }

    fn send_pull(&mut self) {
        let Some(pull) = self.leaving.as_ref().and_then(|it| it.pull.as_ref()) else { return };
        let (title, body) = (pull.title.text.trim().to_owned(), pull.body.text.trim().to_owned());
        self.open_pull(title, body, pull.draft);
    }

    pub fn start_merge(&mut self) {
        let how = self.usual_merge(self.thread().and_then(|it| it.project)).unwrap_or_default();
        if let Some(leaving) = &mut self.leaving {
            leaving.merging = Some(how);
        }
    }

    fn merge(&mut self) {
        let since = (self.clock)();
        let Some(pull) = self.unmerged_pull().filter(|it| !it.conflicts) else { return };
        let (number, head) = (pull.number, pull.head.clone());
        if let (Some(thread), Some(link), Some(leaving)) = (self.spot(), &self.link, &mut self.leaving)
            && let Some(how) = leaving.merging.filter(|_| !leaving.busy())
        {
            link.merge_pull(thread, number, head, how);
            leaving.doing = Some(Doing { step: Step::Pull, since });
            leaving.merging = None;
        }
    }

    pub fn ready_pull(&mut self) {
        let since = (self.clock)();
        let Some(number) = self.unmerged_pull().map(|it| it.number) else { return };
        if let (Some(thread), Some(link), Some(leaving)) = (self.spot(), &self.link, &mut self.leaving)
            && !leaving.busy()
        {
            link.ready_pull(thread, number);
            leaving.doing = Some(Doing { step: Step::Pull, since });
        }
    }

    fn pull_title(&mut self) -> &mut TextEdit {
        let leaving = self.leaving.get_or_insert_default();
        leaving.pull.as_mut().map_or(&mut leaving.nothing, |it| &mut it.title)
    }

    fn pull_body(&mut self) -> &mut TextEdit {
        let leaving = self.leaving.get_or_insert_default();
        leaving.pull.as_mut().map_or(&mut leaving.nothing, |it| &mut it.body)
    }

    fn drop_pull(&mut self) {
        if let Some(leaving) = &mut self.leaving {
            (leaving.pull, leaving.merging) = (None, None);
        }
    }
}

pub fn write(app: &App, leaving: &Leaving, writing: &Writing, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let field = |edit: &TextEdit, label: &str| {
        TextArea::new(edit).plain().label(label).placeholder(texts.written_if_empty).width(None)
    };
    let title = field(&writing.title, texts.pull_title)
        .auto_grow(1, 3)
        .on_edit(App::pull_title)
        .on_submit(|app: &mut App, _| app.send_pull())
        .build(&theme.kit)
        .key(TITLE);
    let body = field(&writing.body, texts.pull_body)
        .auto_grow(3, 12)
        .on_edit(App::pull_body)
        .build(&theme.kit)
        .key(BODY);
    let named = |key: &str, name: &str, field: El| {
        let label = text(name.to_owned()).font(font::UI_MEDIUM).color(theme.t.foreground);
        col().key(key.to_owned()).w_full().gap(4.0).child(label).child(field)
    };
    let draft = Switch::new(writing.draft)
        .key("draft")
        .label(texts.as_draft)
        .on_toggle(|app: &mut App| {
            if let Some(writing) = app.leaving.as_mut().and_then(|it| it.pull.as_mut()) {
                writing.draft = !writing.draft;
            }
        })
        .build(&theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let body = col()
        .gap(16.0)
        .child(named("title-field", texts.pull_title, framed(title, 28.0, look)))
        .child(named("body-field", texts.pull_body, framed(body, 66.0, look)))
        .child(draft);
    let found = &leaving.found;
    let way = [&found.branch, &found.onto].map(|it| it.as_deref().unwrap_or_default()).join(" → ");
    let back = App::drop_pull;
    let ready = !leaving.busy() && app.can_open_pull();
    let button = |words, kind| Button::new(words).kind(kind).size(Size::Sm);
    let buttons = vec![
        button(texts.cancel, Kind::Outline).build(look, back).key("cancel"),
        button(texts.create, Kind::Main).enabled(ready).build(look, App::send_pull).key("act"),
    ];
    Sheet { key: "pull", title: texts.create_pull, why: &way, width: WIDTH, body: Some(body), buttons, back }
        .bare(look, layer);
}

/// Asks how to merge, because nobody takes that back with a click.
pub fn merge(leaving: &Leaving, how: Merging, pull: &Pull, look: &Look, layer: &mut Vec<El>) {
    let (theme, texts) = (&look.theme, look.texts);
    let notes = [
        (pull.conflicts, texts.pull_conflicts.replacen("{}", &pull.base, 1), theme.error),
        (pull.checks.failed > 0, (texts.checks_failed)(pull.checks.failed as usize), theme.error),
        (pull.checks.pending > 0, (texts.checks_pending)(pull.checks.pending as usize), theme.attention),
    ];
    let notes = notes.into_iter().filter(|it| it.0).enumerate().map(|(at, (_, said, color))| {
        text(said).key(format!("note-{at}")).font(font::SMALL).color(color).wrap()
    });
    let at = WAYS.iter().position(|it| *it == how);
    let names = [texts.merge_squash, texts.merge_commit, texts.merge_rebase];
    let ways = SegmentedControl::new(&names, at)
        .key("how")
        .label(texts.merge)
        .fit()
        .look(theme.segmented())
        .on_pick(|app: &mut App, at, _| {
            if let Some(leaving) = &mut app.leaving {
                leaving.merging = Some(WAYS[at]);
                app.last_merge = leaving.merging;
            }
        })
        .build(&theme.kit);
    let by = [texts.by_squash, texts.by_merge, texts.by_rebase][at.unwrap_or_default()];
    let why = texts.merge_this_detail.replacen("{}", &pull.number.to_string(), 1).replacen("{}", by, 1);
    let ready = !leaving.busy() && !pull.conflicts;
    // What failed does not forbid it, but then it is not what most people want.
    let failed = pull.checks.failed > 0;
    let (words, kind) =
        if failed { (texts.merge_anyway, Kind::WarningOutline) } else { (texts.merge, Kind::Main) };
    let back = App::drop_pull;
    let button = |words, kind| Button::new(words).kind(kind).size(Size::Sm);
    let buttons = vec![
        button(texts.cancel, Kind::Outline).build(look, back).key("cancel"),
        button(words, kind).enabled(ready).build(look, App::merge).key("act"),
    ];
    let body = Some(col().gap(12.0).children(notes).child(ways));
    Sheet { key: "merge", title: texts.merge_this, why: &why, width: WIDTH, body, buttons, back }
        .ask(look, layer);
}
