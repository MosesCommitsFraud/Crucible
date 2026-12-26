//! How busy a machine or a virtual one is: names, bars and values below each other. What could not be read is left out.

use crucible_kit::{Look, Texts};
use crucible_proto::machine::{CardUsed, Used};
use crucible_theme::font;
use rune::{Color, El, col, el, row, text};

use crate::storage::{bytes, memory};
use crate::usage::percent;

const GAP: f32 = 12.0;
const HIGH: f32 = 3.0;

struct Line {
    name: &'static str,
    /// From 0 to 100.
    full: Option<f32>,
    /// Whether little room is a problem. Processors that work are none.
    warns: bool,
    value: String,
}

/// How much of `all` is taken.
fn taken(all: u64, free: Option<u64>) -> Option<f32> {
    let free = free.filter(|_| all > 0)?;
    Some((all.saturating_sub(free) as f32 / all as f32 * 100.0).clamp(0.0, 100.0))
}

fn card(it: &CardUsed, texts: &Texts) -> String {
    let used = it.memory_used.zip(it.memory);
    let parts = [
        it.busy.map(|it| percent(it.into(), texts)),
        used.map(|(used, all)| format!("{} / {}", memory(used, texts), memory(all, texts))),
        it.warm.map(|it| format!("{} °C", it.round())),
    ];
    let said: Vec<_> = parts.into_iter().flatten().collect();
    if said.is_empty() { it.name.clone() } else { said.join(" · ") }
}

fn lines(used: &Used, texts: &Texts) -> Vec<Line> {
    let mut lines = Vec::new();
    if used.cpu.is_some() || used.cpus.is_some() {
        let parts =
            [used.cpu.map(|it| percent(it.into(), texts)), used.cpus.map(|it| (texts.cores)(it as usize))];
        let value = parts.into_iter().flatten().collect::<Vec<_>>().join(" · ");
        lines.push(Line { name: texts.load_processor, full: used.cpu, warns: false, value });
    }
    if let Some(all) = used.memory {
        let value = match used.memory_free {
            Some(free) => format!("{} / {}", memory(all.saturating_sub(free), texts), memory(all, texts)),
            None => memory(all, texts),
        };
        lines.push(Line { name: texts.load_storage, full: taken(all, used.memory_free), warns: true, value });
    }
    lines.extend(used.cards.iter().map(|it| Line {
        name: texts.load_card,
        full: it.busy,
        warns: false,
        value: card(it, texts),
    }));
    if let Some((all, free)) = used.disk.zip(used.disk_free) {
        let value = texts.load_free.replacen("{}", &bytes(free, texts), 1);
        lines.push(Line { name: texts.load_drive, full: taken(all, Some(free)), warns: true, value });
    }
    lines
}

pub fn used(used: &Used, look: &Look) -> Option<El> {
    let t = &look.theme.t;
    let lines = lines(used, look.texts);
    if lines.is_empty() {
        return None;
    }
    let wide = |said: &str| rune::text::measure(said, &[], font::SMALL, None).0.ceil();
    let names = lines.iter().map(|it| wide(it.name)).fold(0.0, f32::max);
    let values = lines.iter().map(|it| wide(&it.value)).fold(0.0, f32::max);
    let line = |(at, it): (usize, Line)| {
        let color = match it.full {
            Some(95.0..) if it.warns => t.destructive,
            Some(85.0..) if it.warns => t.warning,
            _ => t.muted_foreground,
        };
        let part = |share: f32, color: Color| el().h(HIGH).grow(share).radius(HIGH / 2.0).fill(color);
        let bar = row().key("bar").grow(1.0).min_w(48.0).h(HIGH).radius(HIGH / 2.0).a11y_hidden();
        let bar = match it.full {
            Some(full) => bar
                .fill(t.muted_foreground.alpha(t.muted_foreground.a * 0.2))
                .child(part(full, color).key("full"))
                .child(part(100.0 - full, Color::TRANSPARENT).key("free")),
            None => bar,
        };
        let name = text(it.name).key("name").w(names).font(font::SMALL).color(t.muted_foreground);
        let value = text(it.value).key("value").font(font::SMALL).color(t.foreground);
        row()
            .key(format!("line-{at}"))
            .w_full()
            .h(16.0)
            .gap(GAP)
            .center_y()
            .child(name)
            .child(bar)
            .child(row().w(values).justify_end().child(value))
    };
    Some(col().key("used").w_full().gap(4.0).children(lines.into_iter().enumerate().map(line)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_known_gets_a_line() {
        let texts = Texts::of(None);
        assert!(lines(&Used::default(), texts).is_empty());
        let used = Used {
            cpus: Some(8),
            cpu: Some(12.4),
            memory: Some(32 << 30),
            memory_free: Some((32 << 30) / 10),
            cards: vec![CardUsed { name: "Card".into(), ..CardUsed::default() }],
            ..Used::default()
        };
        let lines = lines(&used, texts);
        let values: Vec<_> = lines.iter().map(|it| it.value.as_str()).collect();
        assert_eq!(values, ["12% · 8 cores", "28.8 GB / 32.0 GB", "Card"]);
        assert_eq!(lines[1].full.map(f32::round), Some(90.0));
    }
}
