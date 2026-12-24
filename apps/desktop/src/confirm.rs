//! A question before something happens, with a list of what it is about.

use crucible_kit::{Button, Kind, Look};
use crucible_theme::size;
use rune::{El, ScrollSpec, col};

use crate::app::App;
use crate::sheet::Sheet;

const WIDTH: f32 = 400.0;

/// What a button says and does.
type Choice<'a> = (&'a str, fn(&mut App));

pub struct Confirm<'a> {
    pub key: &'static str,
    pub title: &'a str,
    pub why: &'a str,
    pub lines: Vec<El>,
    pub cancel: Choice<'a>,
    /// `None` if there is nothing to do after all.
    pub act: Option<Choice<'a>>,
    /// Whether most people want to go on rather than back.
    pub harmless: bool,
}

impl Confirm<'_> {
    pub fn show(self, look: &Look, layer: &mut Vec<El>) {
        let list = (!self.lines.is_empty()).then(|| {
            let list = col()
                .key("list")
                .w_full()
                .max_h(240.0)
                .px(12.0)
                .py(8.0)
                .gap(4.0)
                .radius(size::CONTROL_RADIUS)
                .border(1.0, look.theme.t.border)
                .scroll(ScrollSpec::default())
                .children(self.lines);
            col().child(list)
        });
        let (label, back) = self.cancel;
        let cancel = Button::new(label).kind(Kind::Outline).build(look, back).key("cancel");
        let kind = if self.harmless { Kind::Main } else { Kind::Destructive };
        let act = self.act.map(|(label, act)| Button::new(label).kind(kind).build(look, act).key("act"));
        let buttons = std::iter::once(cancel).chain(act).collect();
        Sheet { key: self.key, title: self.title, why: self.why, width: WIDTH, body: list, buttons, back }
            .ask(look, layer);
    }
}
