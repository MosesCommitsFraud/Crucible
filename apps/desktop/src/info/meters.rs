//! How much is left or used of something: the limits of the account, the memory of the conversation and the computer.

use crucible_kit::{Look, Texts, clock};
use crucible_proto::strain::{Drive, Short};
use crucible_proto::{Context, Load, Time};
use crucible_theme::{font, size};
use rune::{Color, Cursor, El, Tx, el, row, text};

use super::items::Item;
use super::lines::{faint, ink, section};
use crate::app::App;
use crate::settings::Page;
use crate::storage::bytes;
use crate::usage::limits;

/// How often a computer is asked how busy it is while that is shown.
const AGAIN: Time = 5_000;
/// Between a name, its bar and its number.
const GAP: f32 = 12.0;
const HIGH: f32 = 3.0;
/// A bar gets no shorter for the words around it.
const SHORTEST: f32 = 48.0;

struct Meter {
    key: String,
    name: String,
    /// How much of the bar is filled, from 0 to 100, if that is known.
    full: Option<f32>,
    /// Where a mark stands on it.
    tick: Option<f32>,
    color: Color,
    value: String,
    /// What is said of it on hover, and to a screen reader.
    said: String,
    press: Option<fn(&mut App, &mut Tx)>,
}

impl App {
    /// Asks the computer of the open thread how busy it is, while the card says so. Wakes the window for the next time.
    pub fn recall_load(&mut self, now: Time, tx: &mut Tx) {
        if !self.settings.details.has(Item::MachineLoad) || !super::shown(self) || !super::is_there(self) {
            return;
        }
        if self.details.load_at.is_none_or(|it| now.saturating_sub(it) >= AGAIN) {
            self.details.load_at = Some(now);
            if let Some(link) = &self.link {
                match self.elsewhere() {
                    Some(other) => link.load_of(&other.address),
                    None => link.load(),
                }
            }
        }
        let last = self.details.load_at.unwrap_or(now);
        tx.wake_after(std::time::Duration::from_millis((last + AGAIN).saturating_sub(now).max(1)));
    }
}

fn percent(share: f32, texts: &Texts) -> String {
    format!("{}{}", share.round(), texts.percent)
}

fn tone(look: &Look, error: bool, warning: bool, usual: Color) -> Color {
    if error {
        look.theme.error
    } else if warning {
        look.theme.attention
    } else {
        usual
    }
}

/// The windows of the account the thread works with. Each says what is left of it, or what is
/// used where the user wants that, and its mark what would be if all of it was used evenly.
pub fn usage(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let now = (app.clock)();
    let account = app.account()?.id.clone();
    let used = app.settings.shows_used;
    let meters = app.limits_of(&account).into_iter().map(|limit| {
        let left = limits::left(&limit, now) as f32;
        let shown = limits::shown(f64::from(left), used) as f32;
        let words = if used { texts.percent_used } else { texts.percent_left };
        let name = limits::named(&limit, texts);
        let mut said = vec![format!("{name}: {}", words.replacen("{}", &shown.to_string(), 1))];
        said.extend(limits::pace(&limit, now, texts).zip(limits::elapsed(&limit, now)).map(
            |(pace, over)| {
                let time = (100.0 - over * 100.0).round().to_string();
                format!("{pace} · {}", texts.window_left.replacen("{}", &time, 1))
            },
        ));
        said.extend(limit.resets.filter(|it| *it > now).map(|it| {
            let after = crate::usage::span(it - now, texts);
            texts.limit_again_at.replacen("{in}", &after, 1).replacen("{at}", &clock(texts, it, now), 1)
        }));
        Meter {
            key: limit.window.clone(),
            said: said.join("\n"),
            name,
            full: Some(shown),
            tick: limits::elapsed(&limit, now).map(|it| limits::shown(100.0 - it * 100.0, used) as f32),
            color: tone(look, left <= 10.0, left <= 20.0, ink(look)),
            value: percent(shown, texts),
            press: Some(|app, _| {
                app.info = false;
                app.show_page(Page::Usage);
            }),
        }
    });
    let meters = lines(meters.collect(), look);
    section("usage", meters)
}

/// How full the model's memory of the conversation is.
pub fn context(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let Context { used, size, compacts } = app.chat.context()?;
    let size = size.filter(|it| *it > 0);
    let words = super::tokens(used, texts);
    let full = size.map(|size| (used as f32 / size as f32 * 100.0).clamp(0.0, 100.0));
    let about = match full {
        Some(full) => texts.percent_used.replacen("{}", &full.round().to_string(), 1),
        None => texts.tokens_used.replacen("{}", &words, 1),
    };
    let mut said = vec![format!("{}: {about}", texts.context)];
    said.extend(size.map(|it| {
        texts.tokens_of.replacen("{}", &texts.grouped(used), 1).replacen("{}", &texts.grouped(it), 1)
    }));
    said.extend(compacts.map(|it| texts.compacts_at.replacen("{}", &texts.grouped(it), 1)));
    let full = full.map(f32::round);
    let meter = Meter {
        key: "context".into(),
        name: texts.context.into(),
        full,
        tick: None,
        color: tone(
            look,
            full.is_some_and(|it| it >= 90.0),
            full.is_some_and(|it| it >= 80.0),
            look.theme.t.muted_foreground,
        ),
        value: size.map_or(words.clone(), |it| format!("{words} / {}", super::tokens(it, texts))),
        said: said.join("\n"),
        press: Some(|app, _| {
            app.info = false;
            app.toggle_context();
        }),
    };
    section("context", lines(vec![meter], look))
}

/// The processors, the memory and the drive of the computer the thread works on.
pub fn load(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let load: &Load = match app.elsewhere() {
        Some(other) => other.load.as_ref()?,
        None => app.machine.load.as_ref()?,
    };
    let share = |part: u64, all: u64| (all > 0).then(|| (part as f32 / all as f32 * 100.0).round());
    let strain = &load.strain;
    let meter = |key: &str, name: &str, full, value: String, short: Short, said: String| Meter {
        key: key.into(),
        said,
        name: name.into(),
        full,
        tick: None,
        color: tone(look, short == Short::Badly, short == Short::Somewhat, look.theme.t.muted_foreground),
        value,
        press: None,
    };
    let memory = format!("{} / {}", bytes(load.memory_used, texts), bytes(load.memory_total, texts));
    let taken = load.disk_total.saturating_sub(load.disk_free);
    let room = format!("{} / {}", bytes(taken, texts), bytes(load.disk_total, texts));
    let cpu = f32::from(load.cpu);
    let mut meters = vec![
        meter(
            "cpu",
            texts.load_processor,
            Some(cpu),
            percent(cpu, texts),
            strain.cpu,
            match strain.cpu {
                Short::No => (texts.vm_cpus)(load.cpus.max(1).into()),
                _ => texts.waits_for_cpu.to_owned(),
            },
        ),
        meter(
            "memory",
            texts.load_storage,
            share(load.memory_used, load.memory_total),
            memory,
            strain.memory,
            match strain.memory {
                Short::No => {
                    let left = load.memory_total.saturating_sub(load.memory_used);
                    texts.memory_left.replacen("{}", &bytes(left, texts), 1)
                }
                _ => texts.memory_waits.to_owned(),
            },
        ),
    ];
    if load.disk_total > 0 {
        let full = share(taken, load.disk_total);
        meters.push(meter("disk", texts.load_drive, full, room, strain.disk, room_said(load, texts)));
    }
    if strain.io != Short::No {
        let waits = if strain.io == Short::Badly { texts.waits_long } else { texts.waits_longer };
        let said = texts.waits_for_io.to_owned();
        meters.push(meter("io", texts.drive_waits, None, waits.to_owned(), strain.io, said));
    }
    section("machine-load", lines(meters, look))
}

/// How much room is left, and where, one below the other.
fn room_said(load: &Load, texts: &Texts) -> String {
    let fill = |words: &str, values: &[&str]| {
        values.iter().fold(words.to_owned(), |said, it| said.replacen("{}", it, 1))
    };
    let used =
        |free: u64, total: u64| (total.saturating_sub(free) as f64 / total.max(1) as f64 * 100.0).round();
    let (free, total) = (load.disk_free, load.disk_total);
    let mut said = match load.strain.disk {
        Short::No => Vec::new(),
        Short::Somewhat => vec![fill(texts.room_low, &[&bytes(free, texts)])],
        Short::Badly => {
            vec![fill(texts.room_almost_out, &[&bytes(free, texts)]), texts.room_out_means.to_owned()]
        }
    };
    let named = |it: &Drive| match &it.label {
        Some(label) if it.at.ends_with('\\') => {
            format!("{label} ({})", it.at.trim_end_matches('\\'))
        }
        Some(label) => label.clone(),
        None => it.at.trim_end_matches('\\').to_owned(),
    };
    if let [_, _, ..] = &load.drives[..] {
        let free = load.drives.iter().map(|it| it.free).sum();
        let total = load.drives.iter().map(|it| it.total).sum::<u64>();
        let taken = bytes(total.saturating_sub(free), texts);
        said.push(fill(texts.room_free_on, &[&bytes(free, texts), &load.drives.len().to_string()]));
        let share = used(free, total).to_string();
        said.push(fill(texts.room_used_all, &[&taken, &bytes(total, texts), &share]));
        said.extend(load.drives.iter().map(|it| {
            let taken = bytes(it.total.saturating_sub(it.free), texts);
            let share = used(it.free, it.total);
            format!("{}  {taken} / {}  {share}{}", named(it), bytes(it.total, texts), texts.percent)
        }));
    } else {
        said.push(fill(texts.room_free_of, &[&bytes(free, texts), &bytes(total, texts)]));
        let share = used(free, total).to_string();
        said.push(match load.drives.first() {
            Some(only) => fill(texts.room_used_one, &[&share, &named(only)]),
            None => fill(texts.room_used, &[&share]),
        });
    }
    said.join("\n")
}

/// Below each other, with bars that begin and end at the same places.
fn lines(meters: Vec<Meter>, look: &Look) -> Vec<El> {
    let wide = |said: &str, font| rune::text::measure(said, &[], font, None).0.ceil();
    let names = meters.iter().map(|it| wide(&it.name, font::SMALL)).fold(0.0, f32::max);
    let values = meters.iter().map(|it| wide(&it.value, font::SMALL_MEDIUM)).fold(0.0, f32::max);
    let room = super::lines::wide(look) - 20.0 - 2.0 * GAP;
    let names = names.min(room - values - SHORTEST);
    let bar = room - names - values;
    meters.into_iter().map(|it| line(it, (names, bar, values), look)).collect()
}

fn line(meter: Meter, (name, bar, value): (f32, f32, f32), look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    let at = |share: f32| bar * share / 100.0;
    let round = |wide: f32, color| el().size(wide, HIGH).radius(HIGH / 2.0).fill(color);
    let track = el()
        .key("bar")
        .size(bar, 9.0)
        .child(round(bar, muted.alpha(muted.a * 0.2)).absolute(0.0, 3.0))
        .children(meter.full.map(|it| round(at(it), meter.color).key("full").absolute(0.0, 3.0)))
        .children(meter.tick.map(|it| {
            let ink = look.theme.t.foreground;
            el().key("tick").absolute(at(it), 0.0).size(1.0, 9.0).fill(ink.alpha(ink.a * 0.75))
        }));
    let line = row()
        .key(meter.key)
        .w_full()
        .h(size::TARGET)
        .px(10.0)
        .gap(GAP)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .label(if meter.said.starts_with(&meter.name) {
            meter.said.replace('\n', ". ")
        } else {
            format!("{}: {}. {}", meter.name, meter.value, meter.said.replace('\n', ". "))
        })
        .help(meter.said)
        .child(text(meter.name).key("name").w(name).font(font::SMALL).color(muted).truncate().a11y_hidden())
        .child(track.a11y_hidden())
        .child(
            row()
                .w(value)
                .justify_end()
                .a11y_hidden()
                .child(text(meter.value).key("value").font(font::SMALL_MEDIUM).color(ink(look))),
        );
    match meter.press {
        None => line.role("group"),
        Some(act) => line
            .hover_fill(faint(look))
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .on_press(move |app: &mut App, tx: &mut Tx| act(app, tx)),
    }
}
