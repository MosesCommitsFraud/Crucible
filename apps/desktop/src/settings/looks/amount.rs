//! Something with a number between two others: a rail with a knob, and the number beside it.

use crucible_kit::Look;
use crucible_theme::font;
use rune::{Color, Cursor, El, Shadow, TextStyle, el, row, text};
use rune_kit::headless::Slider;

use super::super::lines::{line_with, put_back};
use crate::app::App;

const RAIL: f32 = 148.0;
const HIGH: f32 = 24.0;
const KNOB: f32 = 16.0;

pub struct Amount<'a> {
    pub key: &'static str,
    pub name: &'a str,
    pub detail: &'a str,
    /// What stands behind the number.
    pub unit: &'a str,
    pub now: u16,
    pub usual: u16,
    pub range: (u16, u16),
    pub step: u16,
    /// Where the number is kept.
    pub place: fn(&mut App) -> &mut u16,
}

impl Amount<'_> {
    /// `before` stands in front of the number.
    pub fn row(&self, look: &Look, before: Option<El>) -> El {
        let (key, usual, place) = (self.key, self.usual, self.place);
        let reset = (self.now != usual).then(|| put_back(look, move |app, _| *place(app) = usual));
        let number = format!("{}{}", self.now, self.unit);
        let least = if self.unit.trim().len() > 1 { 64.0 } else { 48.0 };
        let t = &look.theme.t;
        let words = text(number.clone())
            .key("number")
            .font(TextStyle { size: 12.0, weight: 500.0, line_height: 16.0, ..font::CODE })
            .color(t.foreground)
            .a11y_hidden();
        let number_box = row().min_w(least).h(HIGH).px(8.0).center().radius(6.0).fill(t.muted).child(words);
        let control = row()
            .key("control")
            .gap(12.0)
            .center_y()
            .children(before)
            .child(number_box)
            .child(self.slider(look, number));
        line_with(look, self.name, Some(self.detail), reset).key(key).child(control)
    }

    fn slider(&self, look: &Look, said: String) -> El {
        let t = &look.theme.t;
        let (least, most) = (f32::from(self.range.0), f32::from(self.range.1));
        let way = ((f32::from(self.now) - least) / (most - least)).clamp(0.0, 1.0);
        let knob = way * (RAIL - KNOB);
        let soft = |it: Color, share: f32| it.alpha(it.a * share);
        let bar = |wide: f32| el().absolute(0.0, 9.0).size(wide, 6.0).radius(3.0);
        let face = el()
            .size(RAIL, HIGH)
            .cursor(Cursor::Pointer)
            .focus_ring(2.0, 2.0, look.focus)
            .radius(6.0)
            .child(bar(RAIL).fill(soft(t.muted_foreground, 0.22)).border(1.0, soft(t.border, 0.55)))
            .child(bar(knob + KNOB / 2.0).key("way").fill(t.primary))
            .child(
                el().key("knob")
                    .absolute(knob, (HIGH - KNOB) / 2.0)
                    .size(KNOB, KNOB)
                    .radius(KNOB / 2.0)
                    .fill(t.background)
                    .border(2.0, t.primary)
                    .box_shadow(Shadow {
                        y: 1.0,
                        blur: 2.0,
                        color: soft(t.foreground, 0.12),
                        ..Shadow::default()
                    })
                    .hover_scale(1.08),
            );
        let place = self.place;
        Slider::new("slider", f32::from(self.now))
            .range(least..=most)
            .step(f32::from(self.step))
            .knob_size(KNOB)
            .label(self.name)
            .value_text(said)
            .content(face)
            .on_change(move |app: &mut App, value, _| *place(app) = value.round() as u16)
            .build()
    }
}
