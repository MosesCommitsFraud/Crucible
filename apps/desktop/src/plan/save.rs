//! Saving a plan as a file beside the code it is about.

use crucible_kit::{Button, Kind, Look, Size, ground};
use crucible_proto::{Failure, RequestId, RequestKind, ThreadId};
use crucible_theme::font;
use rune::{El, TextEdit, col, text};
use rune_kit::TextInput;

use crate::app::App;
use crate::reason;
use crate::sheet::Sheet;
use crate::toasts::Tone;

const WIDE: f32 = 512.0;

/// A plan whose place is being written.
pub struct Saving {
    thread: ThreadId,
    plan: String,
    pub busy: bool,
}

impl App {
    pub fn ask_where_to_save(&mut self, id: RequestId) {
        let Some(request) = self.state.requests.get(&id) else { return };
        let RequestKind::Plan { plan } = &request.kind else { return };
        self.asks.saving = Some(Saving {
            thread: request.thread,
            plan: plan.trim_end().to_owned() + "\n",
            busy: false,
        });
        self.asks.save_as = TextEdit::new(super::file_name(plan));
    }

    fn save_plan(&mut self) {
        let Some(saving) = self.asks.saving.as_mut().filter(|it| !it.busy) else { return };
        let path = self.asks.save_as.text.trim().to_owned();
        if path.is_empty() {
            let title = self.texts(self.language.as_deref()).plan_path_empty.into();
            return self.say(title, None, Tone::Warning);
        }
        if let Some(link) = &self.link {
            saving.busy = true;
            link.write_file(saving.thread, path, saving.plan.clone());
        }
    }

    pub fn file_written(&mut self, thread: ThreadId, path: String, done: Result<(), Failure>) {
        let texts = self.texts(self.language.as_deref());
        // The dialog may have been left meanwhile, and another one be open.
        let saving = self.asks.saving.as_mut().filter(|it| it.thread == thread && it.busy);
        match done {
            Ok(()) => {
                if saving.is_some() {
                    self.asks.saving = None;
                }
                self.say(texts.plan_saved.into(), Some(path), Tone::Good);
            }
            Err(failure) => {
                if let Some(saving) = saving {
                    saving.busy = false;
                }
                self.say(texts.plan_not_saved.into(), Some(reason::said(&failure, texts)), Tone::Warning);
            }
        }
    }

    fn leave_saving(&mut self) {
        self.asks.saving = None;
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(saving) = &app.asks.saving else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let folder = app.state.threads.get(&saving.thread).map_or("", |it| it.workdir.as_str());
    let input = TextInput::new(&app.asks.save_as)
        .label(texts.plan_path)
        .width(None)
        .on_edit(|app: &mut App| &mut app.asks.save_as)
        .on_submit(|app: &mut App, _| app.save_plan())
        .build(&look.theme.kit)
        .key("path")
        .w_full()
        .fill(ground(look))
        .border(1.0, t.input);
    let input = if saving.busy { input.opacity(0.6).inert() } else { input };
    let name = text(texts.plan_path).key("name").font(font::SMALL_MEDIUM).color(t.foreground);
    let button = |name, kind| Button::new(name).kind(kind).size(Size::Sm).enabled(!saving.busy);
    let cancel = button(texts.cancel, Kind::Outline).build(look, App::leave_saving);
    let save = if saving.busy { texts.saving } else { texts.save };
    let save = button(save, Kind::Main).build(look, App::save_plan);
    Sheet {
        key: "save-plan",
        title: texts.save_plan,
        why: &texts.save_plan_why.replacen("{}", folder, 1),
        width: WIDE,
        body: Some(col().w_full().gap(6.0).child(name).child(input)),
        buttons: vec![cancel.key("cancel"), save.key("save")],
        back: App::leave_saving,
    }
    .fill(|_, _, _| false, look, layer);
}
