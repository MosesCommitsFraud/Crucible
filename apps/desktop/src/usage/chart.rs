//! A curve for each agent over the hours or days, and what one of them says under the pointer.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{Color, El, LineCap, Path, Shadow, Shape, TextStyle, canvas_with, col, el, row, text};

use super::Measure;
use super::figures::{Slots, count, money};
use super::overview::{provider_color, provider_name};
use super::sums::{Used, by_slot};
use crate::app::App;
use crate::emblem;

const HIGH: f32 = 224.0;
/// The numbers beside the lines, and the room between both.
const NUMBERS: f32 = 56.0;
const BESIDE: f32 = 8.0;
/// Above the highest line, of the height.
const ABOVE: f32 = 8.0 / 260.0;
/// About as many lines as there are.
const LINES: f64 = 4.0;
const AXIS: TextStyle = TextStyle::new(10.0, 400.0).lh(14.0);

/// Where in a chart the pointer is.
#[derive(Clone, PartialEq)]
pub struct Pointed {
    chart: &'static str,
    slot: usize,
    x: f32,
    y: f32,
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

/// How steep a curve is at each point, so that it never goes beyond what it connects.
fn slopes(points: &[[f32; 2]]) -> Vec<f32> {
    let between: Vec<f32> =
        points.windows(2).map(|it| (it[1][1] - it[0][1]) / (it[1][0] - it[0][0])).collect();
    let mut at: Vec<f32> = (0..points.len())
        .map(|it| match (it.checked_sub(1).and_then(|it| between.get(it)), between.get(it)) {
            (Some(before), Some(after)) if before * after <= 0.0 => 0.0,
            (Some(before), Some(after)) => (before + after) / 2.0,
            (Some(one), None) | (None, Some(one)) => *one,
            (None, None) => 0.0,
        })
        .collect();
    for (it, slope) in between.iter().enumerate() {
        if *slope == 0.0 {
            (at[it], at[it + 1]) = (0.0, 0.0);
            continue;
        }
        let (a, b) = (at[it] / slope, at[it + 1] / slope);
        let size = a * a + b * b;
        if size > 9.0 {
            let scale = 3.0 / size.sqrt();
            (at[it], at[it + 1]) = (scale * a * slope, scale * b * slope);
        }
    }
    at
}

/// A smooth way through all points.
fn curve(points: &[[f32; 2]]) -> Path {
    let slopes = slopes(points);
    let Some(first) = points.first() else { return Path::new() };
    points.windows(2).enumerate().fold(Path::new().move_to(*first), |path, (at, it)| {
        if it[0][1] == it[1][1] {
            // Where nothing changes one line is enough, and it has no joints.
            let goes_on = points.get(at + 2).is_some_and(|next| next[1] == it[1][1]);
            return if goes_on { path } else { path.line_to(it[1]) };
        }
        let third = (it[1][0] - it[0][0]) / 3.0;
        let one = [it[0][0] + third, it[0][1] + slopes[at] * third];
        let other = [it[1][0] - third, it[1][1] - slopes[at + 1] * third];
        path.cubic_to(one, other, it[1])
    })
}

/// `key` tells it from another chart that is open at the same time.
pub fn chart(
    app: &App,
    key: &'static str,
    used: &[Used],
    providers: &[&str],
    slots: &Slots,
    measure: Measure,
    look: &Look,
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
                (*color, curve(&points))
            })
            .collect();
        let areas = paths.iter().fold(lines, |shape, (color, path)| {
            let area = path.clone().line_to([wide, high]).line_to([0.0, high]).close();
            shape.fill_path(&area, color.alpha(color.a * 0.12))
        });
        paths.iter().fold(areas, |shape, (color, path)| shape.stroke_path(path, 2.0, LineCap::Butt, *color))
    });
    let last = slots.count - 1;
    let pointed = app.spending.pointed.as_ref().filter(|it| it.chart == key && it.slot <= last);
    let mark = pointed.map(|it| {
        let x = it.wide * it.slot as f32 / last as f32 - 0.5;
        el().key("mark").absolute(x, ABOVE * HIGH).w(1.0).h(HIGH * (1.0 - ABOVE)).fill(t.muted_foreground)
    });
    let told = pointed.map(|it| {
        let rows = providers.iter().zip(&sums).map(|(provider, sums)| {
            let name = row()
                .gap(6.0)
                .center_y()
                .child(emblem::agent(provider, look, 12.0))
                .child(text(provider_name(provider, look)).font(font::SMALL).color(t.muted_foreground));
            let value = text(said(sums[it.slot])).font(font::even(font::SMALL)).color(t.foreground);
            row().key(format!("of-{provider}")).w_full().gap(12.0).justify_between().child(name).child(value)
        });
        let all: f64 = sums.iter().map(|sums| sums[it.slot]).sum();
        let total = row()
            .key("total")
            .w_full()
            .mt(4.0)
            .pt(5.0)
            .gap(12.0)
            .justify_between()
            .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
            .child(text(texts.total).font(font::SMALL).color(t.muted_foreground))
            .child(text(said(all)).font(font::even(font::SMALL)).color(t.foreground));
        let high = 55.0 + 16.0 * providers.len() as f32;
        let below = if it.y + 12.0 + high <= HIGH { it.y + 12.0 } else { it.y - 12.0 - high };
        let right = it.x + 12.0 + TOLD <= it.wide;
        let place = col()
            .key("told")
            .absolute(if right { it.x + 12.0 } else { it.x - 12.0 - TOLD }, below.clamp(0.0, HIGH - high))
            .w(TOLD);
        let place = if right { place.items_start() } else { place.items_end() };
        place.child(
            col()
                .min_w(144.0)
                .px(11.0)
                .py(9.0)
                .radius(size::CARD_RADIUS)
                .fill(t.popover)
                .backdrop_blur(12.0)
                .border(1.0, t.border.alpha(t.border.a * 0.5))
                .box_shadow(Shadow {
                    y: 10.0,
                    blur: 15.0,
                    spread: -3.0,
                    color: Color::BLACK.alpha(0.1),
                    ..Shadow::default()
                })
                .child(
                    text(slots.whole_name(it.slot, texts))
                        .font(font::SMALL)
                        .color(t.muted_foreground)
                        .mb(4.0),
                )
                .children(rows)
                .child(total),
        )
    });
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
            row()
                .key("curves")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .clip_y()
                .child(drawn.w_full().h_full())
                .a11y_hidden(),
        )
        .children(mark)
        .children(told)
        .on_pointer_move_local(move |app: &mut App, it, _| {
            let slot = (it.x / it.w.max(1.0) * last as f32).round().clamp(0.0, last as f32) as usize;
            app.spending.pointed = Some(Pointed { chart: key, slot, x: it.x, y: it.y, wide: it.w });
        })
        .on_hover_change(move |app: &mut App, inside, _| {
            if !inside && app.spending.pointed.as_ref().is_some_and(|it| it.chart == key) {
                app.spending.pointed = None;
            }
        });
    let axis = |at: usize| small(slots.name(at, texts).to_uppercase(), AXIS);
    col()
        .key(key)
        .w_full()
        .gap(4.0)
        .child(
            row()
                .w_full()
                .gap(BESIDE)
                .child(el().key("numbers").w(NUMBERS).h(HIGH).children(numbers).a11y_hidden())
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

/// How much room what is told may take.
const TOLD: f32 = 220.0;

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
    fn a_curve_never_goes_beyond_what_it_connects() {
        let points = [[0.0, 0.0], [10.0, 8.0], [20.0, 8.0], [30.0, 1.0]];
        let slopes = slopes(&points);
        assert_eq!(&slopes[1..3], [0.0, 0.0], "it is flat at a peak");
        assert!(curve(&points).subpaths[0].points.iter().all(|it| (0.0..=8.0).contains(&it[1])));
    }
}
