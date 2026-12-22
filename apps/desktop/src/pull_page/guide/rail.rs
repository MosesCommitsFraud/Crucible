//! The stops of a guide, one below the other.

use crucible_kit::{Look, Tone, badge};
use crucible_proto::Guide;
use crucible_theme::{font, icons};
use rune::{Cursor, El, TextStyle, col, icon, row, text};

use super::small;
use crate::app::App;
use crate::guides::Tour;

/// `counts` says how many are read.
pub fn rail(guide: &Guide, tour: &Tour, counts: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let of = |some: usize| {
        let count = texts.stops_read.replacen("{}", &some.to_string(), 1);
        count.replacen("{}", &guide.stops.len().to_string(), 1)
    };
    let count = counts.then(|| small(of(tour.seen.len()), t.muted_foreground).key("count"));
    let rows = guide.stops.iter().enumerate().map(|(at, stop)| {
        let active = at == tour.at;
        let closely = stop.attention.is_some().then(|| badge(look, Tone::Warning, texts.look_closely, true));
        let files = match stop.paths().len() {
            0 => texts.stop_without_code.to_owned(),
            count => (texts.files)(count),
        };
        let detail = row()
            .key("detail")
            .w_full()
            .flex_wrap()
            .gap(6.0)
            .center_y()
            .children(closely)
            .child(small(files, t.muted_foreground).key("files"));
        let title = text(stop.title.clone()).key("title").font(font::UI).color(t.foreground).wrap();
        let words = col().key("words").w(0.0).grow(1.0).gap(2.0).child(title).child(detail);
        let row = row()
            .key(format!("stop-{at}"))
            .w_full()
            .px(8.0)
            .py(6.0)
            .gap(8.0)
            .items_start()
            .radius(6.0)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(format!("{}. {}", at + 1, stop.title))
            .a11y_selected(active)
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .child(bullet(at, tour.seen.contains(&at), look))
            .child(words)
            .on_press(move |app: &mut App| app.go_to_stop(at));
        if active { row.fill(t.accent) } else { row.hover_fill(t.accent.alpha(t.accent.a * 0.5)) }
    });
    let list = col().key("list").w_full().gap(2.0).children(rows.collect::<Vec<_>>());
    col().key("rail").gap(16.0).role("navigation").label(texts.guide_tour).children(count).child(list)
}

/// The number of a stop, or that it is read.
fn bullet(at: usize, seen: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let small = font::even(TextStyle::new(10.0, 400.0).lh(14.0));
    let round = row().key("bullet").size(20.0, 20.0).center().radius(10.0);
    if seen {
        let said = look.texts.stop_is_read.replacen("{}", &(at + 1).to_string(), 1);
        let check = icon(&icons::CHECK, 12.0).color(t.success_foreground).label(said);
        return round.border(1.0, t.success.alpha(t.success.a * 0.4)).child(check);
    }
    let number = text((at + 1).to_string()).font(small).color(t.muted_foreground);
    round.border(1.0, t.border).child(number.a11y_hidden())
}
