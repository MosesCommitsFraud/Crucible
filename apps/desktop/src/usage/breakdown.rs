//! The use line by line: for each model, or for each hour or day.

use crucible_kit::{Look, Segments};
use crucible_theme::{font, size};
use rune::{Color, Cursor, El, TextStyle, Tx, col, el, row, text};

use super::causes::{By, SIDE, named, of};
use super::figures::{Slots, count, money, share};
use super::overview::{active, heading, provider_color, provider_name};
use super::sums::{Sum, Used, by_slot, caused};
use super::{Cause, Measure};
use crate::app::App;

/// The numbers of a column stand below each other.
const UI: TextStyle = font::even(font::UI);
const SMALL: TextStyle = font::even(font::SMALL);
/// Above and below the words of the first line, which has a border below it.
const HEAD: f32 = 32.5;
/// How many causes are named before the rest is summed up.
const NAMED: usize = 50;
/// Above and below what is in a line.
const AROUND: f32 = 10.0;
/// The longest bar below a name.
const BAR: f32 = 192.0;

pub fn section(app: &App, used: &[Used], slots: &Slots, measure: Measure, look: &Look) -> El {
    let texts = look.texts;
    let cause = app.spending.cause;
    let time = if slots.hours { texts.hour } else { texts.day };
    let mut causes = vec![(Cause::Model, texts.model), (Cause::Time, time)];
    // The other ways to tell it apart come from the commands and stand here while one is chosen.
    causes.extend(match cause {
        Cause::Effort => Some((cause, texts.effort)),
        Cause::Project => Some((cause, texts.project)),
        Cause::Thread => Some((cause, texts.thread)),
        Cause::Model | Cause::Time => None,
    });
    let names: Vec<_> = causes.iter().map(|it| it.1).collect();
    let chosen = causes.iter().position(|it| it.0 == cause);
    let picks: Vec<_> = causes.iter().map(|it| it.0).collect();
    let choice = Segments::new("split", texts.usage_by, &names, chosen)
        .build(look, move |app: &mut App, at, _| app.spending.cause = picks[at]);
    let head = row().key("head").w_full().gap(12.0).center_y().justify_between();
    let table = match cause {
        Cause::Time => by_time(used, slots, look),
        _ => by_cause(app, used, cause, measure, look),
    };
    col()
        .key("breakdown")
        .w_full()
        .gap(12.0)
        .child(head.child(heading(look, texts.breakdown)).child(choice))
        .child(table)
}

/// How wide the longest of some words is.
fn widest<'a>(words: impl IntoIterator<Item = &'a str>, font: TextStyle) -> f32 {
    words.into_iter().map(|it| rune::text::measure(it, &[], font, None).0).fold(0.0, f32::max)
}

/// A line of a table, without what it is made of.
fn line(look: &Look, head: bool) -> El {
    let border = look.theme.t.border;
    let edge = if head { border } else { border.alpha(border.a * 0.5) };
    let it = row().w_full().center_y().border_sides([0.0, 0.0, 1.0, 0.0], edge);
    if head { it } else { it.hover(look.theme.t.muted.alpha(look.theme.t.muted.a * 0.5)) }
}

fn cell(key: usize, words: &str, font: TextStyle, color: Color, wide: f32, before: f32) -> El {
    let words = text(words.to_owned()).font(font).color(color);
    row().key(format!("cell-{key}")).w(wide + before).justify_end().child(words)
}

fn nothing(look: &Look) -> El {
    let words = text(look.texts.no_activity).font(UI).color(look.theme.t.muted_foreground);
    row().key("nothing").w_full().py(24.0).justify_center().child(words)
}

fn by_cause(app: &App, used: &[Used], cause: Cause, measure: Measure, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let all = caused(used, measure, |it| of(app, it, cause, texts));
    let whole = Sum::of(used).amount(measure);
    let peak = all.first().map_or(0.0, |it| it.1.amount(measure));
    let title = match cause {
        Cause::Effort => texts.effort,
        Cause::Project => texts.project,
        Cause::Thread => texts.thread,
        Cause::Model | Cause::Time => texts.model,
    };
    let (known, rest) = all.split_at(all.len().min(NAMED));
    let figures = |sum: &Sum| {
        let unknown = sum.unknown_cost();
        let cost = if unknown { texts.price_unknown.to_owned() } else { money(sum.cost, texts) };
        let part = if whole > 0.0 { sum.amount(measure) / whole } else { 0.0 };
        let part = if unknown && measure == Measure::Cost { String::new() } else { share(part, texts) };
        [cost, part, count(sum.tokens(), texts)]
    };
    let left = (!rest.is_empty()).then(|| Sum::all(rest.iter().map(|it| &it.1)));
    let mut said: Vec<[String; 3]> = known.iter().map(|it| figures(&it.1)).collect();
    said.extend(left.as_ref().map(figures));
    let heads = [texts.cost, texts.share, texts.tokens];
    let wide: Vec<f32> = (0..3)
        .map(|at| {
            let cells = said.iter().map(|it| it[at].as_str());
            widest(cells, UI).max(widest([heads[at]], SMALL))
        })
        .collect();
    let number = widest(["#"], SMALL).max(widest([said.len().to_string().as_str()], SMALL));
    let first = |key: &str| row().key(key.to_owned()).w(number + 20.0).pl(8.0);
    let cells = |said: &[&str], font: TextStyle, colors: [Color; 3]| {
        (0..3).map(|at| cell(at, said[at], font, colors[at], wide[at], 24.0)).collect::<Vec<_>>()
    };
    let small = |words: &str| text(words.to_owned()).font(SMALL).color(t.muted_foreground);
    let head = line(look, true)
        .key("head")
        .h(HEAD)
        .pr(8.0)
        .child(first("number").child(small("#")))
        .child(row().key("what").w(0.0).grow(1.0).child(small(title)))
        .children(cells(&heads, SMALL, [t.muted_foreground; 3]));
    let rows = known.iter().zip(&said).enumerate().map(|(at, ((by, sum), said))| {
        let (picture, name) = named(app, by, look, SIDE);
        let amount = sum.amount(measure);
        let color = match by {
            By::Model(provider, _) => provider_color(provider, look),
            _ => t.foreground,
        };
        let words = row()
            .key("name")
            .gap(8.0)
            .center_y()
            .child(picture)
            .child(text(name.clone()).font(UI).color(t.foreground).truncate().shrink());
        let what = col().key("what").w(0.0).grow(1.0);
        let what = if amount > 0.0 && peak > 0.0 {
            let part = (amount / peak) as f32 * BAR;
            let bar = el().key("bar").w(part.max(8.0)).h(2.0).radius(1.0).fill(color).a11y_hidden();
            what.gap(6.0).child(words).child(bar)
        } else {
            what.py(4.0).child(words)
        };
        let priced = if sum.unknown_cost() { t.muted_foreground } else { t.foreground };
        let strings: Vec<&str> = said.iter().map(String::as_str).collect();
        let row_ = line(look, false)
            .key(format!("cause-{at}"))
            .pt(AROUND)
            .pb(AROUND + 1.0)
            .pr(8.0)
            .child(first("number").child(small(&(at + 1).to_string())))
            .child(what)
            .children(cells(&strings, UI, [priced, t.muted_foreground, t.muted_foreground]));
        // Read out with what it used, as the line shows it.
        let label = std::iter::once(name.as_str()).chain(strings).filter(|it| !it.is_empty());
        let label = label.collect::<Vec<_>>().join(", ");
        let pressed = |it: El| {
            it.cursor(Cursor::Pointer)
                .role("button")
                .label(label.clone())
                .focusable(true)
                .focus_ring(2.0, -2.0, look.focus)
                .radius(size::SMALL_RADIUS)
        };
        match by.clone() {
            By::Model(..) => {
                let by = by.clone();
                pressed(row_).on_press(move |app: &mut App| app.spending.open = Some(by.clone()))
            }
            By::Thread(thread) => pressed(row_).on_press(move |app: &mut App| {
                app.page = None;
                app.go_to(thread);
            }),
            By::Project(Some(project)) => {
                pressed(row_).on_press(move |app: &mut App, tx: &mut Tx| app.go_to_project(project, tx))
            }
            _ => row_,
        }
    });
    let last = left.map(|_| {
        let strings: Vec<&str> = said[known.len()].iter().map(String::as_str).collect();
        line(look, false)
            .key("rest")
            .py(AROUND + 4.0)
            .pr(8.0)
            .child(first("number"))
            .child(
                row()
                    .key("what")
                    .w(0.0)
                    .grow(1.0)
                    .child(text((texts.others)(rest.len())).font(UI).color(t.foreground)),
            )
            .children(cells(&strings, UI, [t.foreground, t.muted_foreground, t.muted_foreground]))
    });
    let empty = all.is_empty().then(|| nothing(look));
    col().key("table").w_full().child(head).children(rows.collect::<Vec<_>>()).children(last).children(empty)
}

/// The latest first, with what each agent cost.
fn by_time(used: &[Used], slots: &Slots, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let agents = active(used);
    let costs: Vec<Vec<Sum>> = agents
        .iter()
        .map(|(provider, _)| by_slot(used.iter().filter(|it| it.provider() == provider), slots))
        .collect();
    let all = by_slot(used, slots);
    let mut heads: Vec<String> = agents.iter().map(|it| provider_name(&it.0, look)).collect();
    heads.extend([texts.total.to_owned(), texts.tokens.to_owned()]);
    let lines: Vec<(usize, Vec<String>)> = (0..slots.count)
        .rev()
        .filter(|at| all[*at].turns > 0)
        .map(|at| {
            let costs = costs.iter().map(|it| money(it[at].cost, texts));
            let sums = [money(all[at].cost, texts), count(all[at].tokens(), texts)];
            (at, costs.chain(sums).collect())
        })
        .collect();
    let wide: Vec<f32> = heads
        .iter()
        .enumerate()
        .map(|(at, head)| {
            let cells = lines.iter().map(|it| it.1[at].as_str());
            widest(cells, UI).max(widest([head.as_str()], SMALL))
        })
        .collect();
    let first = |words: &str, font: TextStyle, color: Color| {
        let words = text(words.to_owned()).font(font).color(color).truncate();
        row().key("when").w(0.0).grow(2.0).min_w(0.0).pl(8.0).child(words)
    };
    let columns = heads.len() as f32;
    let cells = |said: &[String], font: TextStyle| {
        let cells = said.iter().enumerate().map(|(at, words)| {
            let strong = font == UI && at + 2 == said.len();
            let color = if strong { t.foreground } else { t.muted_foreground };
            // What is left of the line goes to all columns alike.
            cell(at, words, font, color, wide[at], 16.0).w(0.0).grow(3.0 / columns).min_w(wide[at] + 16.0)
        });
        cells.collect::<Vec<_>>()
    };
    let title = if slots.hours { texts.hour } else { texts.day };
    let head = line(look, true)
        .key("head")
        .h(HEAD)
        .pr(8.0)
        .child(first(title, SMALL, t.muted_foreground))
        .children(cells(&heads, SMALL));
    let rows = lines.iter().map(|(at, said)| {
        line(look, false)
            .key(format!("time-{at}"))
            .pt(8.0)
            .pb(9.0)
            .pr(8.0)
            .child(first(&slots.name(*at, texts), UI, t.foreground))
            .children(cells(said, UI))
    });
    let empty = lines.is_empty().then(|| nothing(look));
    col().key("table").w_full().child(head).children(rows.collect::<Vec<_>>()).children(empty)
}
