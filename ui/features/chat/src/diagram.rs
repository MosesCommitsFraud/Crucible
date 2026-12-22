//! Diagrams that an answer describes with Mermaid, in the colours of the window.

use crucible_theme::Theme;
use rune_kit::mermaid::{Drawing, Hover, diagram_style, render_drawing};

/// It is drawn smaller where it has less room than it needs, but never larger.
pub fn diagram(theme: &Theme, source: &str, [wide, high]: [f32; 2]) -> Option<Drawing> {
    let t = &theme.t;
    let mut style = diagram_style(&theme.markdown()).min_scale(0.0);
    style.text = t.foreground;
    style.muted = t.muted_foreground;
    style.line = t.muted_foreground;
    style.surface = t.background;
    style.node_fill = t.secondary;
    style.node_border = t.foreground.alpha(0.28);
    style.cluster_fill = t.accent;
    style.note_fill = t.accent;
    style.note_border = t.foreground.alpha(0.28);
    style.max_width = wide;
    let drawn = render_drawing(source, &style, Hover::Edges, t.foreground)?;
    if drawn.size[1] <= high {
        return Some(drawn);
    }
    style.max_width = drawn.size[0] * high / drawn.size[1];
    render_drawing(source, &style, Hover::Edges, t.foreground)
}
