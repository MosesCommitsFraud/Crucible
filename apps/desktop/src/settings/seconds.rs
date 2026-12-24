//! A field for how often something is done, with a button for less and one for more. The measures are those of
//! T3 Code, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Look, well};
use crucible_theme::{font, icons};
use rune::{Cursor, El, icon, row, text};
use rune_kit::{NumberField, NumberFieldState};

use crate::app::App;

const WIDE: f32 = 128.0;
const HIGH: f32 = 28.0;
const BUTTON: f32 = 34.0;
/// As long as anybody could want, a day.
const LONGEST: u32 = 86_400;

pub struct Seconds<'a> {
    pub name: &'a str,
    pub now: u32,
    pub step: u32,
    pub typed: &'a NumberFieldState,
    /// Where that is kept.
    pub place: fn(&mut App) -> &mut NumberFieldState,
    pub set: fn(&mut App, u32),
}

impl Seconds<'_> {
    pub fn build(&self, look: &Look) -> El {
        let (t, texts) = (&look.theme.t, look.texts);
        let (now, set, place) = (self.now, self.set, self.place);
        // The number stands in the middle, so its field is only as wide as that.
        let written = if self.typed.is_focused() { self.typed.text().to_owned() } else { now.to_string() };
        let digits = rune::text::measure(&written, &[], font::UI, None).0.ceil() + 24.0;
        let field = NumberField::new(self.typed)
            .controlled_value(Some(now.into()))
            .label(self.name)
            .range(0.0..=f64::from(LONGEST))
            .step(self.step.into())
            .integer()
            .allow_empty(false)
            .plain()
            .on_edit(move |app: &mut App| place(app))
            .on_commit(move |app: &mut App, it| {
                if let Some(it) = it.map(|it| it as u32).filter(|it| *it != now) {
                    set(app, it);
                }
            })
            .build(&look.theme.kit)
            .key("number")
            .size(digits.min(WIDE - 2.0 * BUTTON), HIGH - 2.0)
            .no_focus_ring();
        let step = |key: &'static str, glyph, said: &str, next: u32| {
            let button = row()
                .key(key)
                .size(BUTTON, HIGH - 2.0)
                .center()
                .radius(7.0)
                .role("button")
                .label(format!("{said}: {}", self.name))
                .child(icon(glyph, 16.0).color(t.foreground).a11y_hidden());
            if next == now {
                return button.opacity(0.5);
            }
            button
                .hover_fill(look.theme.calm.rest)
                .cursor(Cursor::Pointer)
                .on_press(move |app: &mut App| set(app, next))
        };
        // The next one that the step leads to, whatever was typed before.
        let less = now.saturating_sub(1) / self.step * self.step;
        let more = ((now / self.step + 1) * self.step).min(LONGEST);
        let field = well(look)
            .key("field")
            .size(WIDE, HIGH)
            .justify_between()
            .focus_within_ring_except("less")
            .focus_within_ring_except("more")
            .child(step("less", &icons::MINUS, texts.later_less, less))
            .child(field)
            .child(step("more", &icons::PLUS, texts.later_more, more));
        let unit = text(texts.seconds).key("unit").font(font::SMALL).color(t.muted_foreground);
        row().key("seconds").gap(8.0).center_y().child(field).child(unit)
    }
}
