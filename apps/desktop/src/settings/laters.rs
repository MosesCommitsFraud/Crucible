//! The times a thread can be put off to, as the user sets them: how long from then on, or a day and a time.

use crucible_kit::{Button, Kind, Look, Size, Texts, ground, well};
use crucible_proto::{Day, Defaults, Later, Time};
use crucible_theme::{font, icons};
use rune::{El, col, icon, row, text};
use rune_kit::{NumberField, NumberFieldState, TimeField, TimeFieldState, TimeValue};

use super::lines::{Pick, line_with, put_back};
use crate::app::App;
use crate::snooze::{self, Preset, day_name};

const DAYS: [Day; 9] = [
    Day::Today,
    Day::Tomorrow,
    Day::Monday,
    Day::Tuesday,
    Day::Wednesday,
    Day::Thursday,
    Day::Friday,
    Day::Saturday,
    Day::Sunday,
];
/// A minute, an hour and a day, in minutes.
const UNITS: [u32; 3] = [1, 60, 24 * 60];
/// The lists of the lines need names that are the only ones in the window.
const WHEN: [&str; Later::MOST] =
    ["later-0", "later-1", "later-2", "later-3", "later-4", "later-5", "later-6", "later-7"];
const UNIT: [&str; Later::MOST] = [
    "later-unit-0",
    "later-unit-1",
    "later-unit-2",
    "later-unit-3",
    "later-unit-4",
    "later-unit-5",
    "later-unit-6",
    "later-unit-7",
];
/// Of the two lists and the two fields in a line.
const LIST: f32 = 144.0;
const FIELD: f32 = 128.0;
const HEIGHT: f32 = 28.0;

/// One of them while it can be changed.
struct Line {
    /// It stays the same wherever the line goes.
    key: u64,
    later: Later,
    amount: NumberFieldState,
    /// The one that was chosen stays while the number changes, so that 60 minutes do not turn into an hour.
    unit: usize,
    time: TimeFieldState,
    /// What was set of the other kind, in case the user goes back to it.
    before: (u32, u16),
}

#[derive(Default)]
pub struct Laters {
    lines: Vec<Line>,
    next: u64,
    /// For a line that is gone by the time something is typed into it.
    gone: (NumberFieldState, TimeFieldState),
}

impl Laters {
    fn add(&mut self, later: Later) {
        let before = match later {
            Later::After(minutes) => (minutes, 9 * 60),
            Later::At(_, time) => (60, time),
        };
        let time = TimeFieldState::new(clock_of(before.1));
        let amount = NumberFieldState::empty();
        self.lines.push(Line { key: self.next, later, amount, unit: unit_of(before.0), time, before });
        self.next += 1;
    }

    fn all(&self) -> Vec<Later> {
        self.lines.iter().map(|it| it.later).collect()
    }

    fn line(&mut self, key: u64) -> Option<&mut Line> {
        self.lines.iter_mut().find(|it| it.key == key)
    }

    /// As a menu lists them: the soonest first, and what is over for today last.
    fn sort(&mut self, now: Time) {
        self.lines.sort_by_key(|it| snooze::wakes(it.later, now).unwrap_or(Time::MAX));
    }
}

/// The largest one that divides it.
fn unit_of(minutes: u32) -> usize {
    UNITS.iter().rposition(|it| minutes.is_multiple_of(*it)).unwrap_or(0)
}

fn clock_of(minutes: u16) -> Option<TimeValue> {
    TimeValue::hm((minutes / 60) as u8, (minutes % 60) as u8)
}

impl App {
    /// Takes what is saved into the lines, unless it came from there.
    pub fn read_laters(&mut self) {
        let saved = &self.state.defaults.later;
        if self.laters.all() != *saved {
            self.laters.lines.clear();
            saved.iter().for_each(|it| self.laters.add(*it));
            self.sort_laters();
        }
    }

    pub fn sort_laters(&mut self) {
        self.laters.sort(self.now);
        // The order means nothing, so that alone is not worth telling the daemon.
        self.state.defaults.later = self.laters.all();
    }

    fn keep_laters(&mut self) {
        let all = self.laters.all();
        self.set_defaults(|it| it.later = all);
    }

    fn change_later(&mut self, key: u64, change: impl FnOnce(&mut Line)) {
        if let Some(line) = self.laters.line(key) {
            change(line);
            match line.later {
                Later::After(minutes) => line.before.0 = minutes,
                Later::At(_, time) => line.before.1 = time,
            }
            self.keep_laters();
        }
    }

    /// The first usual one that is not there yet.
    fn add_later(&mut self) {
        let more = [Later::After(30), Later::At(Day::Saturday, 9 * 60), Later::After(24 * 60)];
        let (usual, there) = (Defaults::default().later, self.laters.all());
        let new = usual.into_iter().chain(more).find(|it| !there.contains(it));
        self.laters.add(new.unwrap_or(Later::After(60)));
        self.keep_laters();
    }

    /// A line is left, or the list of one of its fields is open.
    fn left_laters(&mut self, within: bool) {
        let choosing = WHEN.iter().chain(&UNIT).any(|it| self.picks.get(*it).is_some_and(|it| it.is_open()));
        if !within && !choosing {
            self.sort_laters();
        }
    }
}

/// Whether they are the ones offered at first. Their order depends on the time of day.
pub fn are_usual(all: Vec<Later>) -> bool {
    let sorted = |mut it: Vec<Later>| {
        it.sort_by_key(|it| format!("{it:?}"));
        it
    };
    sorted(all) == sorted(Defaults::default().later)
}

pub fn laters(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let changed = !are_usual(app.laters.all());
    let reset =
        changed.then(|| put_back(look, |app, _| app.set_defaults(|it| it.later = Defaults::default().later)));
    let shown: Vec<_> = app.laters.lines.iter().map(|it| snooze::preset(it.later, app.now, texts)).collect();
    let lines: Vec<_> =
        app.laters.lines.iter().enumerate().map(|(at, _)| line(app, at, &shown, look, layer)).collect();
    let full = lines.len() >= Later::MOST;
    let small = |said: String| text(said).font(font::SMALL).color(t.muted_foreground);
    let add = Button::new(texts.add_option)
        .kind(Kind::GhostMuted)
        .size(Size::Compact)
        .glyph(&icons::PLUS)
        .enabled(!full);
    let most = full.then(|| small(texts.options_most.replace("{}", &Later::MOST.to_string())).key("most"));
    let list = col()
        .key("list")
        .w_full()
        .px(16.0)
        .pb(12.0)
        .gap(6.0)
        .on_focus_within_change(|app: &mut App, within, _: &mut rune::Tx| app.left_laters(within))
        .children(lines)
        .child(small(texts.menu_now.replace("{}", &menu(app, texts))).key("now").wrap())
        .child(
            row()
                .key("more")
                .gap(8.0)
                .center_y()
                .child(add.build(look, App::add_later).key("add"))
                .children(most),
        );
    let head = line_with(look, texts.snooze_options, Some(texts.snooze_options_detail), reset);
    col().key("snooze-options").w_full().child(head.key("head")).child(list)
}

/// What a menu offers now, in a line. Where two are called the same, the time tells them apart.
fn menu(app: &App, texts: &Texts) -> String {
    let all = snooze::presets(app.now, &app.laters.all(), texts);
    let twice = |it: &Preset| all.iter().filter(|other| other.name == it.name).count() > 1;
    let names = all.iter().map(|it| match &it.when {
        Some(when) if twice(it) => format!("{} {when}", it.name),
        _ => it.name.clone(),
    });
    names.collect::<Vec<_>>().join(" · ")
}

fn line(app: &App, at: usize, shown: &[Option<Preset>], look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let Line { key, later, .. } = &app.laters.lines[at];
    let key = *key;
    let names: Vec<_> = std::iter::once(texts.later_in).chain(DAYS.map(|it| day_name(it, texts))).collect();
    let chosen = match later {
        Later::After(_) => 0,
        Later::At(day, _) => DAYS.iter().position(|it| it == day).unwrap_or(0) + 1,
    };
    let when = pick(WHEN[at], texts.later_when, &names, chosen).field(app, look, layer, move |app, at, _| {
        app.change_later(key, |it| {
            it.later = if at == 0 { Later::After(it.before.0) } else { Later::At(DAYS[at - 1], it.before.1) };
        });
    });
    let fields = match later {
        Later::After(minutes) => lasting(app, at, *minutes, look, layer),
        Later::At(..) => [
            text(texts.later_at).key("at").font(font::SMALL).color(t.muted_foreground),
            clock(&app.laters.lines[at], look),
        ],
    };
    let ink = t.muted_foreground;
    let small = |said: &str| text(said.to_owned()).font(font::SMALL).color(ink).truncate();
    let same = |it: &&Line| it.later == *later;
    let said = match &shown[at] {
        None => vec![small(texts.passed_today).key("said")],
        Some(_) if app.laters.lines[..at].iter().any(|it| same(&it)) => {
            vec![small(texts.later_twice).key("said")]
        }
        Some(it) if shown[..at].iter().flatten().any(|before| before.until == it.until) => {
            vec![small(texts.later_same).key("said")]
        }
        Some(it) => vec![
            small(&it.name).key("name").color(t.foreground),
            small(it.when.as_deref().unwrap_or_default()).key("when"),
        ],
    };
    let number = (at + 1).to_string();
    let remove = Button::sign(&icons::X, &texts.remove_later.replace("{}", &number))
        .kind(Kind::GhostMuted)
        .size(Size::Sm)
        .build(look, move |app: &mut App| {
            app.laters.lines.retain(|it| it.key != key);
            app.keep_laters();
        })
        .key("remove");
    let end = row()
        .key("end")
        .grow(1.0)
        .gap(8.0)
        .center_y()
        .justify_end()
        .child(row().key("shown").min_w(0.0).shrink().gap(8.0).children(said))
        .child(remove);
    row()
        .key(format!("later-{key}"))
        .w_full()
        .min_h(HEIGHT)
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .role("group")
        .label(texts.later_number.replace("{}", &number))
        .child(when)
        .children(fields)
        .child(end)
}

fn pick<'a>(key: &'static str, name: &'a str, choices: &'a [&'a str], chosen: usize) -> Pick<'a> {
    Pick { key, name, detail: None, choices, chosen: Some(chosen), usual: 0, wide: LIST, picture: None }
}

/// How long, in the unit beside it.
fn lasting(app: &App, at: usize, minutes: u32, look: &Look, layer: &mut Vec<El>) -> [El; 2] {
    let texts = look.texts;
    let line = &app.laters.lines[at];
    let key = line.key;
    let unit = if minutes.is_multiple_of(UNITS[line.unit]) { line.unit } else { unit_of(minutes) };
    let (each, amount) = (UNITS[unit], minutes / UNITS[unit]);
    // The number stands in the middle, so its field is only as wide as that.
    let typed = line.amount.is_focused().then(|| line.amount.text().to_owned());
    let written = typed.unwrap_or_else(|| amount.to_string());
    let digits = rune::text::measure(&written, &[], font::UI, None).0.ceil() + 24.0;
    let field = NumberField::new(&line.amount)
        .controlled_value(Some(amount.into()))
        .label(texts.later_amount)
        .range(1.0..=f64::from(Later::LONGEST / each))
        .step(1.0)
        .integer()
        .allow_empty(false)
        .plain()
        .on_edit(move |app: &mut App| match app.laters.lines.iter().position(|it| it.key == key) {
            Some(at) => &mut app.laters.lines[at].amount,
            None => &mut app.laters.gone.0,
        })
        .on_commit(move |app: &mut App, amount| {
            let Some(amount) = amount else { return };
            app.change_later(key, |it| it.later = Later::After(amount as u32 * each));
        })
        .build(&look.theme.kit)
        .key("amount")
        .size(digits, HEIGHT - 2.0)
        .no_focus_ring();
    let most = Later::LONGEST / each;
    let sign = look.theme.t.foreground.alpha(0.8);
    let step = |key_name: &'static str, glyph, said, next: u32| {
        let button = Button::sign(glyph, said).kind(Kind::Ghost).size(Size::Xs).ink(sign);
        let button = button.enabled(next != amount);
        let next = move |app: &mut App| app.change_later(key, |it| it.later = Later::After(next * each));
        button.build(look, next).key(key_name)
    };
    let field = well(look)
        .key("amounts")
        .size(FIELD, HEIGHT)
        .px(5.0)
        .justify_between()
        .focus_within_ring(2.0, 0.0, look.focus)
        .focus_within_ring_except("less")
        .focus_within_ring_except("more")
        .child(step("less", &icons::MINUS, texts.later_less, amount.saturating_sub(1).max(1)))
        .child(field)
        .child(step("more", &icons::PLUS, texts.later_more, (amount + 1).min(most)));
    let names = if amount == 1 { texts.unit_words_one } else { texts.unit_words };
    let names: Vec<_> = names.split(' ').collect();
    let units = pick(UNIT[at], texts.unit, &names, unit).field(app, look, layer, move |app, at, _| {
        app.change_later(key, |it| {
            it.unit = at;
            it.later = Later::After((amount * UNITS[at]).min(Later::LONGEST));
        });
    });
    [field, units]
}

/// The time of the day.
fn clock(line: &Line, look: &Look) -> El {
    let (t, texts, key) = (&look.theme.t, look.texts, line.key);
    let field = TimeField::new(&line.time)
        .key("time")
        .label(texts.time)
        .labels(snooze::labels(texts))
        .hour_12(!texts.half_days.is_empty())
        .leading_icon(false)
        .text_style(font::UI.lh(crucible_theme::size::TARGET - 2.0))
        .height(HEIGHT)
        .width(Some(FIELD))
        .on_edit(move |app: &mut App| match app.laters.lines.iter().position(|it| it.key == key) {
            Some(at) => &mut app.laters.lines[at].time,
            None => &mut app.laters.gone.1,
        })
        .on_change(move |app: &mut App, time| {
            let Some(time) = time else { return };
            app.change_later(key, |it| {
                if let Later::At(_, at) = &mut it.later {
                    *at = u16::from(time.hour()) * 60 + u16::from(time.minute());
                }
            });
        })
        .build(&look.theme.kit)
        .fill(ground(look))
        .border(1.0, t.input);
    let sign = icon(&icons::CLOCK, 14.0).color(t.foreground).a11y_hidden();
    let sign = row().key("sign").absolute(FIELD - 28.0, 0.0).h(HEIGHT).center_y().inert().child(sign);
    row().key("clock").child(field).child(sign)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_ones_stay_the_usual_ones_in_any_order() {
        let mut all = Defaults::default().later;
        all.rotate_left(2);
        assert!(are_usual(all.clone()));
        all.pop();
        assert!(!are_usual(all));
    }
}
