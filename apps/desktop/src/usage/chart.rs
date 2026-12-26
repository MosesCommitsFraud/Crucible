//! A curve for each agent over the hours or days, and where the pointer is in it.

use crucible_kit::Look;
use crucible_theme::font;
use rune::{
    Color, Curve, Easing, El, LineCap, Path, Shape, Side, TextStyle, Transition, canvas_with, col, el, row,
    text,
};

use super::Measure;
use super::figures::{Slots, count, money};
use super::overview::{provider_color, provider_name};
use super::sums::{Used, by_slot};
use crate::app::App;

mod day;

const HIGH: f32 = 200.0;
/// The numbers beside the lines, and the room between both.
const NUMBERS: f32 = 56.0;
const BESIDE: f32 = 8.0;
/// Above the highest line, of the height.
const ABOVE: f32 = 8.0 / 260.0;
/// About as many lines as there are.
const LINES: f64 = 4.0;
/// How long one measure takes to make way for the other.
const FADES: Curve = Curve::tween(0.16, Easing::EASE_OUT);
const AXIS: TextStyle = TextStyle::new(10.0, 400.0).lh(14.0);

/// Where in a chart the pointer is.
#[derive(Clone, PartialEq)]
pub struct Pointed {
    chart: &'static str,
    slot: usize,
    wide: f32,
}

/// The highest line and the step between two.
fn scale(peak: f64, measure: Measure) -> (f64, f64) {
    if peak <= 0.0 {
        return (0.0, 1.0);
    }
    let raw = peak / LINES;
    let unit = 10_f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0].into_iter().find(|it| raw / unit <= *it).unwrap_or(10.0) * unit;
    // The numbers are whole tokens or cents, so finer steps would repeat one.
    let step = step.max(if measure == Measure::Tokens { 1.0 } else { 0.01 });
    ((peak / step).ceil() * step, step)
}

/// The straight way from each point to the next: between two of them nothing was counted.
fn way(points: &[[f32; 2]]) -> Path {
    let Some((first, others)) = points.split_first() else { return Path::new() };
    others.iter().fold(Path::new().move_to(*first), |path, it| path.line_to(*it))
}

fn fades(it: El) -> El {
    it.transition(Transition::opacity()).transition_motion(FADES, FADES)
}

/// `key` tells it from another chart that is open at the same time.
#[expect(clippy::too_many_arguments, reason = "each is one thing that the chart shows")]
pub fn chart(
    app: &App,
    key: &'static str,
    used: &[Used],
    providers: &[&str],
    slots: &Slots,
    measure: Measure,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let sums: Vec<Vec<f64>> = providers
        .iter()
        .map(|provider| by_slot(used.iter().filter(|it| it.provider() == *provider), slots))
        .map(|it| it.iter().map(|it| it.amount(measure)).collect())
        .collect();
    let (top, step) = scale(sums.iter().flatten().copied().fold(0.0, f64::max), measure);
    let height = move |value: f64| {
        if top == 0.0 { 1.0 } else { 1.0 - (value / top) as f32 * (1.0 - ABOVE) }
    };
    let said = |value: f64| match measure {
        Measure::Cost => money(value, texts),
        Measure::Tokens => count(value as u64, texts),
    };
    let lines = if top == 0.0 { 0 } else { (top / step).round() as usize };
    let small = |words: String, font: TextStyle| text(words).font(font).color(t.muted_foreground);
    let numbers = (0..=lines).map(|it| {
        let value = it as f64 * step;
        let words = small(if it == 0 { "0".into() } else { said(value) }, font::even(AXIS));
        let line = row().key(format!("at-{it}")).absolute(0.0, height(value) * HIGH - 7.0).w(NUMBERS);
        line.justify_end().child(words)
    });
    let numbers = fades(el().key(format!("in-{measure:?}")).absolute(0.0, 0.0).w_full().h_full())
        .children(numbers.collect::<Vec<_>>());
    let heights: Vec<f32> = (0..=lines).map(|it| height(it as f64 * step)).collect();
    // The largest is drawn first, so that the others are in front of it.
    let mut curves: Vec<(f64, Color, Vec<f32>)> = providers
        .iter()
        .zip(&sums)
        .map(|(it, sums)| {
            let color = provider_color(it, look);
            (sums.iter().sum(), color, sums.iter().map(|it| height(*it)).collect())
        })
        .collect();
    curves.sort_by(|one, other| other.0.total_cmp(&one.0));
    let border = t.border;
    let drawn = canvas_with(move |[wide, high], _| {
        let lines = heights.iter().fold(Shape::new(), |shape, it| {
            shape.line([0.0, it * high], [wide, it * high], 1.0, LineCap::Butt, border)
        });
        let paths: Vec<_> = curves
            .iter()
            .map(|(_, color, heights)| {
                let apart = wide / (heights.len().max(2) - 1) as f32;
                let points: Vec<_> =
                    heights.iter().enumerate().map(|(at, it)| [at as f32 * apart, it * high]).collect();
                (*color, way(&points), points)
            })
            .collect();
        let areas = paths.iter().fold(lines, |shape, (color, path, _)| {
            let area = path.clone().line_to([wide, high]).line_to([0.0, high]).close();
            shape.fill_path(&area, color.alpha(color.a * 0.12))
        });
        paths.iter().fold(areas, |shape, (color, path, points)| match points[..] {
            // One alone has no line that would show it.
            [at] => shape.fill_path(&Path::arc(at, 3.0, 0.0, std::f32::consts::TAU).close(), *color),
            _ => shape.stroke_path(path, 2.0, LineCap::Butt, *color),
        })
    });
    let last = slots.count - 1;
    let pointed = app.spending.pointed.as_ref().filter(|it| it.chart == key && it.slot <= last);
    let mark = pointed.map(|it| {
        let x = it.wide * it.slot as f32 / last.max(1) as f32 - 0.5;
        el().key(format!("{key}-mark"))
            .absolute(x, ABOVE * HIGH)
            .w(1.0)
            .h(HIGH * (1.0 - ABOVE))
            .fill(t.muted_foreground)
            // It stays with the pointer, and the card with it.
            .instant_changes()
    });
    layer.extend(pointed.map(|it| {
        let own: Vec<_> = used.iter().filter(|used| slots.place(used.at) == Some(it.slot)).copied().collect();
        let side = if it.slot <= last / 2 { Side::Right } else { Side::Left };
        day::card(app, &own, slots.whole_name(it.slot, texts), (format!("{key}-mark"), side), look)
    }));
    // Whoever does not see the curves gets what they say in one sentence for each agent.
    let label = providers
        .iter()
        .zip(&sums)
        .map(|(it, sums)| format!("{}: {}", provider_name(it, look), said(sums.iter().sum())))
        .collect::<Vec<_>>()
        .join(", ");
    let label = if label.is_empty() { texts.no_activity.to_owned() } else { label };
    let plot = el()
        .key("plot")
        .w(0.0)
        .grow(1.0)
        .h(HIGH)
        .role("img")
        .label(label)
        .child(
            // Those of the other measure fade away meanwhile.
            fades(row().key(format!("curves-{measure:?}")))
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .clip_y()
                .child(drawn.w_full().h_full())
                .a11y_hidden(),
        )
        .children(mark)
        .on_pointer_move_local(move |app: &mut App, it, _| {
            let slot = (it.x / it.w.max(1.0) * last as f32).round().clamp(0.0, last as f32) as usize;
            app.spending.pointed = Some(Pointed { chart: key, slot, wide: it.w });
        })
        .on_hover_change(move |app: &mut App, inside, _| {
            if !inside && app.spending.pointed.as_ref().is_some_and(|it| it.chart == key) {
                app.spending.pointed = None;
            }
        });
    let axis = |at: usize| small(slots.name(at, texts), AXIS);
    col()
        .key(key)
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(BESIDE)
                .child(el().key("numbers").w(NUMBERS).h(HIGH).child(numbers).a11y_hidden())
                .child(plot),
        )
        .child(
            row()
                .key("axis")
                .w_full()
                .pl(NUMBERS + BESIDE)
                .justify_between()
                .child(axis(0))
                .child(axis(slots.count / 2))
                .child(axis(last))
                .a11y_hidden(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_are_at_round_numbers_above_the_peak() {
        assert_eq!(scale(15.3, Measure::Cost), (20.0, 5.0));
        assert_eq!(scale(2_470_000.0, Measure::Tokens), (3_000_000.0, 1_000_000.0));
        assert_eq!(scale(0.0, Measure::Cost).0, 0.0);
        assert_eq!(scale(2.0, Measure::Tokens), (2.0, 1.0), "there is no half token");
    }

    #[test]
    fn the_way_goes_through_all_points_and_nowhere_else() {
        let points = [[0.0, 0.0], [10.0, 8.0], [20.0, 8.0], [30.0, 1.0]];
        assert_eq!(way(&points).subpaths[0].points, points);
        assert!(way(&[]).subpaths.is_empty());
    }
}
