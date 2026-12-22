//! The steps a dialog leads through, side by side below its title.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, TextStyle, icon, row, text};

use crate::app::App;

const NUMBER: TextStyle = TextStyle::new(14.0, 500.0).lh(20.0);

/// Each is named. What was chosen in one that is past is told, and stands behind its name with `shown`. `back` goes to
/// one of those that are past, if that is possible now.
pub fn steps(
    all: &[(&str, Option<String>)],
    now: usize,
    shown: bool,
    back: Option<fn(&mut App, usize)>,
    look: &Look,
) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let t = &theme.t;
    let ring = if theme.dark { Color::WHITE.alpha(0.05) } else { Color::BLACK.alpha(0.05) };
    let step = |(at, (named, chosen)): (usize, &(&str, Option<String>))| {
        let (here, past) = (at == now, at < now);
        let number = row().size(20.0, 20.0).center().radius(10.0);
        let number = if past {
            let check = icon(&icons::CHECK, 16.0).color(t.primary_foreground);
            number.fill(t.primary).border(1.0, t.primary).child(check)
        } else {
            let (fill, edge, ink) = if here {
                (t.primary.alpha(0.1), t.primary.alpha(0.3), t.primary)
            } else if theme.dark {
                (Color::WHITE.alpha(0.05), Color::WHITE.alpha(0.1), t.muted_foreground)
            } else {
                (t.card, Color::BLACK.alpha(0.1), t.muted_foreground)
            };
            number.fill(fill).border(1.0, edge).child(text((at + 1).to_string()).font(NUMBER).color(ink))
        };
        let chosen = chosen.as_ref().filter(|_| past);
        let said =
            chosen.filter(|_| shown).map_or_else(|| (*named).to_owned(), |it| format!("{named}: {it}"));
        let ink = if here { t.foreground } else { t.muted_foreground };
        let label = texts.step_of.replacen("{}", named, 1).replacen("{}", &(at + 1).to_string(), 1);
        let label = chosen.iter().fold(label, |label, it| format!("{label}, {it}"));
        let face = row()
            .key(format!("step-{at}"))
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .px(10.0)
            .py(8.0)
            .gap(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .label(label)
            .child(number.a11y_hidden())
            .child(text(said).font(font::UI_MEDIUM).color(ink).truncate().min_w(0.0).shrink().a11y_hidden());
        let face = if here { face.fill(t.card).border(1.0, ring) } else { face };
        match back.filter(|_| past) {
            Some(back) => face
                .role("button")
                .cursor(Cursor::Pointer)
                .focusable(true)
                .hover_fill(t.card)
                .on_press(move |app: &mut App| back(app, at)),
            None => face.role("listitem"),
        }
    };
    row()
        .key("steps")
        .w_full()
        .padding(4.0)
        .gap(4.0)
        .radius(size::CARD_RADIUS)
        .fill(if theme.dark { Color::WHITE.alpha(0.04) } else { t.background })
        .border(1.0, ring)
        .role("list")
        .label(texts.publish_steps)
        .children(all.iter().enumerate().map(step))
}
