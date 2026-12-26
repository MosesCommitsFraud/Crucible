//! How much is left or used of something: the limits of the account, the memory of the conversation and the computer.

use crucible_chat::Part as Filling;
use crucible_kit::{Look, Texts, cells, clock, track};
use crucible_proto::strain::{Drive, Short};
use crucible_proto::{Context, Load, ThreadId, Time};
use crucible_theme::{icons, size};
use rune::{Color, Cursor, El, Icon, Tx, el, icon, row, spacer, text};

use super::items::Item;
use super::lines::{LABEL, NOTE, Part, bare, faint, folds, ink, quiet, small, small_waiting, title};
use crate::app::App;
use crate::settings::Page;
use crate::storage::bytes;
use crate::usage::limits;

/// How often a computer is asked how busy it is while that is shown.
const AGAIN: Time = 5_000;
const BAR: f32 = 6.0;
/// More limits than this are folded away behind the one with the least left.
const UNFOLDED: usize = 2;
/// How strong the parts of what fills the memory are, the largest first. All others are as the last one.
const SHADES: [f32; 4] = [1.0, 0.65, 0.42, 0.26];

/// What fills the memory of a thread, as it was with so many items and tokens: how many each part has, and which
/// share of all that is.
pub type Filled = ((ThreadId, usize, u64), Vec<(Filling, u64, f32)>);
/// A bar gets no shorter for the words around it.
const SHORTEST: f32 = 24.0;

struct Meter {
    key: String,
    glyph: &'static Icon,
    name: String,
    /// Whether it has a bar, how much of that is filled, from 0 to 100, and where a mark stands on it.
    bar: bool,
    full: Option<f32>,
    /// What fills it, each as a part of all of that and the largest first.
    parts: Vec<f32>,
    tick: Option<f32>,
    color: Color,
    /// What there is to warn of.
    sign: Option<&'static Icon>,
    value: String,
    ink: Color,
    /// What the value is, where the name does not say it.
    about: Option<String>,
    /// What is said of it on hover, and to a screen reader.
    said: String,
    press: Option<fn(&mut App, &mut Tx)>,
    /// Whether others are folded away behind it, which a press shows.
    folds: bool,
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

/// The windows of the account the thread works with. Each says what is left of it, or what is used where the user
/// wants that. One that is used up faster than its time goes by warns of that.
pub fn usage(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let now = (app.clock)();
    let Some(account) = app.account().map(|it| it.id.clone()) else { return Vec::new() };
    let used = app.settings.shows_used;
    let meters = app.limits_of(&account).into_iter().map(|limit| {
        let left = limits::left(&limit, now) as f32;
        let shown = limits::shown(f64::from(left), used) as f32;
        let words = if used { texts.percent_used } else { texts.percent_left };
        let name = limits::named(&limit, texts);
        let words = words.replacen("{}", &shown.to_string(), 1);
        let (value, about) = words.rsplit_once(' ').unwrap_or((&words, ""));
        let (value, about) = (value.to_owned(), about.to_owned());
        let mut said = vec![format!("{name}: {words}")];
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
        let ahead = limits::is_ahead(&limit, now);
        let color = tone(look, left <= 10.0, left <= 20.0 || ahead, look.theme.t.foreground);
        Meter {
            key: limit.window.clone(),
            glyph: if limits::is_weekly(&limit) { &icons::CALENDAR } else { &icons::CLOCK },
            said: said.join("\n"),
            name,
            bar: true,
            full: Some(shown),
            parts: Vec::new(),
            tick: limits::elapsed(&limit, now).map(|it| {
                let over = it as f32 * 100.0;
                if used { over } else { 100.0 - over }
            }),
            color,
            sign: ahead.then_some(&icons::GAUGE_FAST),
            value,
            ink: color,
            about: Some(about).filter(|it| !it.is_empty()),
            press: Some(|app, _| {
                app.info = false;
                app.show_page(Page::Usage);
            }),
            folds: false,
        }
    });
    let meters: Vec<Meter> = meters.collect();
    if meters.len() <= UNFOLDED {
        return meters.into_iter().map(|it| line(it, look)).collect();
    }
    let count = meters.len();
    if app.part_folded(Part::Limits) {
        // The one that ends the work first stands for all.
        let left = |it: &Meter| it.full.map_or(100.0, |it| if used { 100.0 - it } else { it });
        let first = meters.into_iter().min_by(|a, b| left(a).total_cmp(&left(b)));
        let first =
            first.map(|it| Meter { press: Some(|app, _| app.fold_part(Part::Limits)), folds: true, ..it });
        return first.map(|it| line(it, look)).into_iter().collect();
    }
    let heading = folds(app, Part::Limits, texts.usage_limits, count, None, look);
    std::iter::once(heading).chain(meters.into_iter().map(|it| line(it, look))).collect()
}

/// To estimate it takes a look at all that was said, so that is only done anew when there is more of it.
fn filled(app: &App) -> Vec<(Filling, u64, f32)> {
    let Some((thread, context)) = app.open.zip(app.chat.context()) else { return Vec::new() };
    let now = (thread, app.chat.items().len(), context.used);
    let mut kept = app.details.filled.borrow_mut();
    if kept.as_ref().is_none_or(|it| it.0 != now) {
        let buckets = app.chat.filling().map_or(Vec::new(), |it| it.buckets);
        let all = buckets.iter().map(|it| it.tokens).sum::<u64>().max(1) as f32;
        let parts = buckets.iter().filter(|it| it.tokens > 0);
        *kept = Some((now, parts.map(|it| (it.part, it.tokens, it.tokens as f32 / all)).collect()));
    }
    kept.as_ref().map_or(Vec::new(), |it| it.1.clone())
}

/// How full the model's memory of the conversation is, and the way to have it summed up.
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
    let filled = filled(app);
    said.extend(filled.iter().take(SHADES.len()).map(|(part, count, _)| {
        format!("{}: {}", crate::context::name(*part, texts), super::tokens(*count, texts))
    }));
    let full = full.map(f32::round);
    let color =
        |usual| tone(look, full.is_some_and(|it| it >= 90.0), full.is_some_and(|it| it >= 80.0), usual);
    let meter = Meter {
        key: "context".into(),
        glyph: &icons::GAUGE,
        name: texts.context.into(),
        bar: true,
        full,
        parts: filled.iter().map(|it| it.2).collect(),
        tick: size.zip(compacts).map(|(size, it)| it as f32 / size as f32 * 100.0).filter(|it| *it < 100.0),
        color: color(ink(look)),
        sign: None,
        value: full.map_or(words, |it| percent(it, texts)),
        ink: color(look.theme.t.muted_foreground),
        about: None,
        said: said.join("\n"),
        press: Some(|app, _| {
            app.info = false;
            app.toggle_context();
        }),
        folds: false,
    };
    let line = line(meter, look).w(0.0).grow(1.0).min_w(0.0);
    Some(row().key("about-context").w_full().center_y().child(line).children(compact(app, look)))
}

fn compact(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    if !app.can_compact() {
        return None;
    }
    let sign = quiet(&icons::MINIMIZE_2, look);
    let button = if app.compacts_later() {
        small_waiting(sign, texts.slash_compact, texts.once_done)
    } else {
        small(sign, texts.slash_compact, look).on_press(App::compact_now)
    };
    Some(button.key("compact"))
}

/// The processors, the memory and the drive of the computer the thread works on.
pub fn load(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let load = match app.elsewhere() {
        Some(other) => other.load.as_ref(),
        None => app.machine.load.as_ref(),
    };
    let Some(load) = load else { return Vec::new() };
    let strain = &load.strain;
    let meter = |key: &str, glyph, name: &str, value: String, short: Short, said: String| {
        let color = tone(look, short == Short::Badly, short == Short::Somewhat, ink(look));
        Meter {
            key: key.into(),
            glyph,
            said,
            name: name.into(),
            bar: false,
            full: None,
            parts: Vec::new(),
            tick: None,
            color,
            sign: None,
            value,
            ink: color,
            about: None,
            press: None,
            folds: false,
        }
    };
    let memory = format!("{} / {}", bytes(load.memory_used, texts), bytes(load.memory_total, texts));
    let taken = load.disk_total.saturating_sub(load.disk_free);
    let room = format!("{} / {}", bytes(taken, texts), bytes(load.disk_total, texts));
    let cpu = f32::from(load.cpu);
    let mut meters = vec![
        meter(
            "cpu",
            &icons::ACTIVITY,
            texts.load_processor,
            percent(cpu, texts),
            strain.cpu,
            match strain.cpu {
                Short::No => (texts.vm_cpus)(load.cpus.max(1).into()),
                _ => texts.waits_for_cpu.to_owned(),
            },
        ),
        meter(
            "memory",
            &icons::MEMORY_STICK,
            texts.load_storage,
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
        let said = room_said(load, texts);
        meters.push(meter("disk", &icons::HARD_DRIVE, texts.load_drive, room, strain.disk, said));
    }
    if strain.io != Short::No {
        let waits = if strain.io == Short::Badly { texts.waits_long } else { texts.waits_longer };
        let said = texts.waits_for_io.to_owned();
        meters.push(meter("io", &icons::HARD_DRIVE, texts.drive_waits, waits.to_owned(), strain.io, said));
    }
    meters.into_iter().map(|it| line(it, look)).collect()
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

fn line(meter: Meter, look: &Look) -> El {
    let t = &look.theme.t;
    let muted = t.muted_foreground;
    let track = meter.full.filter(|_| meter.bar).map(|full_of| {
        let bar = row().key("bar").h(9.0).min_w(SHORTEST).grow(1.0).center_y().a11y_hidden();
        // As much of the row as it is full.
        let inside = match &meter.parts[..] {
            [] | [_] => el().h(BAR).w_full(),
            parts => {
                let shade = |at: usize| SHADES[at.min(SHADES.len() - 1)];
                let part = |(at, share): (usize, &f32)| {
                    el().h(BAR).w(0.0).grow(*share).fill(meter.color.alpha(meter.color.a * shade(at)))
                };
                let line = row().w_full().h(BAR).gap(1.0).clip_rounded(BAR / 2.0);
                line.children(parts.iter().enumerate().map(part))
            }
        };
        let full = [row().key("full").w(0.0).grow(full_of).child(inside), el().w(0.0).grow(100.0 - full_of)];
        let place = |it: El| it.absolute(0.0, (9.0 - BAR) / 2.0).w_full().h(BAR).clip_rounded(BAR / 2.0);
        let share = full_of / 100.0;
        let ink = t.foreground;
        let track = place(track(share, ink.alpha(ink.a * 0.16))).fill(ink.alpha(ink.a * 0.05)).key("track");
        // One thing alone dissolves where it ends. Parts end where they end.
        let cells = (meter.parts.len() < 2).then(|| place(cells(share, meter.color)).key("cells"));
        let tick = meter.tick.map(|it| {
            let mark = el().key("compacts-at").size(1.0, 9.0).fill(t.foreground.alpha(t.foreground.a * 0.75));
            let place = row().absolute(0.0, 0.0).w_full().h_full();
            place.child(el().w(0.0).grow(it)).child(mark).child(el().w(0.0).grow(100.0 - it))
        });
        bar.child(track).children(cells).children(full).children(tick)
    });
    let space = track.is_none().then(spacer);
    let word = |it: String, font, color| text(it).font(font).color(color);
    let value = row()
        .key("value")
        .gap(4.0)
        .center_y()
        .a11y_hidden()
        .children(meter.sign.map(|it| icon(it, 14.0).color(meter.ink)))
        .child(word(meter.value.clone(), LABEL, meter.ink))
        .children(meter.about.map(|it| word(it, NOTE, muted)));
    let more = meter.folds.then(|| icon(&icons::CHEVRON_RIGHT, 12.0).key("folds").color(muted).a11y_hidden());
    let line = bare(icon(meter.glyph, size::ICON).key("sign").color(ink(look)).a11y_hidden())
        .key(meter.key)
        .label(if meter.said.starts_with(&meter.name) {
            meter.said.replace('\n', ". ")
        } else {
            format!("{}: {}. {}", meter.name, meter.value, meter.said.replace('\n', ". "))
        })
        .help(meter.said)
        .child(title(&meter.name, look).key("name").truncate().shrink().a11y_hidden())
        .children(track)
        .children(space)
        .child(value)
        .children(more);
    match meter.press {
        None => line.role("group"),
        Some(act) => {
            let line = if meter.folds { line.expanded(false) } else { line };
            line.hover_fill(faint(look))
                .cursor(Cursor::Pointer)
                .role("button")
                .focusable(true)
                .on_press(move |app: &mut App, tx: &mut Tx| act(app, tx))
        }
    }
}
