//! How much is left or used of something: the limits of the account, the memory of the conversation and the computer.

use crucible_kit::{Look, Texts, clock};
use crucible_proto::strain::{Drive, Short};
use crucible_proto::{Context, Load, Time};
use crucible_theme::{icons, size};
use rune::{Color, Cursor, El, Icon, Tx, el, icon, row, spacer, text};

use super::items::Item;
use super::lines::{LABEL, NOTE, bare, faint, ink, small, small_waiting, title};
use crate::app::App;
use crate::settings::Page;
use crate::storage::bytes;
use crate::usage::limits;

/// How often a computer is asked how busy it is while that is shown.
const AGAIN: Time = 5_000;
const BAR: f32 = 4.0;
/// A bar gets no shorter for the words around it.
const SHORTEST: f32 = 24.0;

struct Meter {
    key: String,
    glyph: &'static Icon,
    name: String,
    /// Whether it has a bar, how much of that is filled, from 0 to 100, and where a mark stands on it.
    bar: bool,
    full: Option<f32>,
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
            bar: false,
            full: Some(shown),
            tick: None,
            color,
            sign: ahead.then_some(&icons::GAUGE_FAST),
            value,
            ink: color,
            about: Some(about).filter(|it| !it.is_empty()),
            press: Some(|app, _| {
                app.info = false;
                app.show_page(Page::Usage);
            }),
        }
    });
    meters.map(|it| line(it, look)).collect()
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
    let full = full.map(f32::round);
    let color =
        |usual| tone(look, full.is_some_and(|it| it >= 90.0), full.is_some_and(|it| it >= 80.0), usual);
    let meter = Meter {
        key: "context".into(),
        glyph: &icons::GAUGE,
        name: texts.context.into(),
        bar: true,
        full,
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
    };
    let line = line(meter, look).w(0.0).grow(1.0).min_w(0.0);
    Some(row().key("about-context").w_full().center_y().child(line).children(compact(app, look)))
}

fn compact(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    if !app.can_compact() {
        return None;
    }
    let sign = icon(&icons::MINIMIZE_2, 14.0).color(t.muted_foreground).group_color(t.foreground);
    let button = if app.compacts_later() {
        small_waiting(sign, texts.slash_compact, texts.once_done)
    } else {
        small(sign, texts.slash_compact, look).on_press(App::compact_now)
    };
    Some(button.key("compact").fill(t.foreground.alpha(t.foreground.a * 0.06)))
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
            tick: None,
            color,
            sign: None,
            value,
            ink: color,
            about: None,
            press: None,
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
    let track = meter.full.filter(|_| meter.bar).map(|full| {
        let round = |color| el().h(BAR).radius(BAR / 2.0).fill(color);
        let bar = row().key("bar").h(9.0).min_w(SHORTEST).grow(1.0).center_y().a11y_hidden();
        // As much of the row as it is full.
        let full = [round(meter.color).key("full").w(0.0).grow(full), el().w(0.0).grow(100.0 - full)];
        let track =
            round(t.foreground.alpha(t.foreground.a * 0.08)).w_full().absolute(0.0, (9.0 - BAR) / 2.0);
        let tick = meter.tick.map(|it| {
            let mark = el().key("compacts-at").size(1.0, 9.0).fill(t.foreground.alpha(t.foreground.a * 0.75));
            let place = row().absolute(0.0, 0.0).w_full().h_full();
            place.child(el().w(0.0).grow(it)).child(mark).child(el().w(0.0).grow(100.0 - it))
        });
        bar.child(track).children(full).children(tick)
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
        .child(value);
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
