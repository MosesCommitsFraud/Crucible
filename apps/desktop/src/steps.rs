//! The steps a dialog leads through, in a line below its title.

use crucible_kit::Look;
use crucible_theme::{font, icons};
use rune::{Cursor, El, icon, row, text};

use crate::app::App;

/// Each is named. What was chosen in one that is past is told, and stands behind its name with `shown`. `back` goes to
/// one of those that are past, if that is possible now.
pub fn steps(
    all: &[(&str, Option<String>)],
    now: usize,
    shown: bool,
    back: Option<fn(&mut App, usize)>,
    look: &Look,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let step = |(at, (named, chosen)): (usize, &(&str, Option<String>))| {
        let (here, past) = (at == now, at < now);
        let chosen = chosen.as_ref().filter(|_| past);
        let said =
            chosen.filter(|_| shown).map_or_else(|| (*named).to_owned(), |it| format!("{named}: {it}"));
        let (style, ink) =
            if here { (font::LINE_MEDIUM, t.foreground) } else { (font::LINE, t.muted_foreground) };
        let label = texts.step_of.replacen("{}", named, 1).replacen("{}", &(at + 1).to_string(), 1);
        let label = chosen.iter().fold(label, |label, it| format!("{label}, {it}"));
        let said = text(said).font(style).color(ink).truncate().min_w(0.0).shrink().a11y_hidden();
        // As high as what can be hit well, and what rings it keeps a little from its words.
        let face = row().key(format!("step-{at}")).h(24.0).min_w(0.0).shrink().mx(-4.0).px(4.0).center_y();
        let face = face.radius(4.0).label(label);
        let face = match back.filter(|_| past) {
            Some(back) => face
                .role("button")
                .cursor(Cursor::Pointer)
                .focusable(true)
                .focus_ring(2.0, -2.0, look.focus)
                .hover_group()
                .child(said.group_color(t.foreground))
                .on_press(move |app: &mut App| back(app, at)),
            None => face.role("listitem").child(said),
        };
        let faint = t.muted_foreground.alpha(t.muted_foreground.a * 0.64);
        let before = (at > 0).then(|| {
            icon(&icons::CHEVRON_RIGHT, 14.0).key(format!("before-{at}")).color(faint).a11y_hidden()
        });
        before.into_iter().chain([face])
    };
    row()
        .key("steps")
        .w_full()
        .gap(6.0)
        .center_y()
        .role("list")
        .label(texts.publish_steps)
        .children(all.iter().enumerate().flat_map(step))
}
