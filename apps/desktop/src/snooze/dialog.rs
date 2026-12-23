//! Where a time of the user's own is chosen.

use crucible_kit::{Button, Kind, Look, Texts, dropdown, field};
use crucible_proto::{ThreadId, Time};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Key, KeyEvent, LocalTime, Shadow, Tx, col, icon, row, spacer, text};
use rune_kit::{
    DateLabels, DatePicker, DatePickerState, DateValue, NumberField, NumberFieldState, Placement, Popover,
    SegmentedControl, SelectOption, TimeField, TimeFieldState, TimeValue, Weekday, headless::Select,
};

use super::{DAY, HOUR, MINUTE, day_of, local, moment};
use crate::app::App;
use crate::settings::{Page, Place};
use crate::sheet::Sheet;

const WIDTH: f32 = 448.0;
/// The two fields beside each other.
const FIELD: f32 = 193.0;
const GAP: f32 = 12.0;
const UNITS: [Time; 3] = [MINUTE, HOUR, DAY];
/// Where the times are set that are offered at once.
const OPTIONS: &str = "snooze/rows/snooze-options";
const UNIT: &str = "snooze-unit";

/// What is chosen so far.
pub struct Custom {
    threads: Vec<ThreadId>,
    /// It is a span of time and not a day.
    lasts: bool,
    date: DateValue,
    calendar: Option<DatePickerState>,
    time: TimeFieldState,
    amount: NumberFieldState,
    unit: usize,
    /// It was wrong when the user wanted to go on.
    wrong: bool,
}

impl Custom {
    fn new(threads: Vec<ThreadId>, now: Time) -> Self {
        let soon = local(now + HOUR, LocalTime::at);
        let small = |it: u32| u8::try_from(it).unwrap_or_default();
        Self {
            threads,
            lasts: false,
            date: day_of(now + HOUR, LocalTime::at),
            calendar: None,
            time: TimeFieldState::new(TimeValue::hm(small(soon.hour), small(soon.minute))),
            amount: NumberFieldState::new(Some(2.0)),
            unit: 1,
            wrong: false,
        }
    }

    /// `None` if it is no time to come.
    fn until(&self, now: Time) -> Option<Time> {
        let until = if self.lasts {
            let amount = self.amount.value().filter(|it| *it > 0.0)?;
            now + (amount * UNITS[self.unit] as f64) as Time
        } else {
            let time = self.time.value()?;
            moment(self.date, time.hour(), time.minute(), LocalTime::at)?
        };
        (until > now).then_some(until)
    }
}

impl App {
    pub fn choose_snooze(&mut self, threads: Vec<ThreadId>, tx: &mut Tx) {
        self.snoozing = Some(Custom::new(threads, (self.clock)()));
        tx.focus_when_shown("snooze-day", false);
    }

    fn snooze_chosen(&mut self) {
        let now = (self.clock)();
        let Some(chosen) = &mut self.snoozing else { return };
        match chosen.until(now) {
            Some(until) => {
                let threads = std::mem::take(&mut chosen.threads);
                self.snoozing = None;
                self.list.marks.clear();
                self.snooze(threads, until);
            }
            None => chosen.wrong = true,
        }
    }

    fn change_snooze(&mut self, change: impl FnOnce(&mut Custom)) {
        if let Some(chosen) = &mut self.snoozing {
            chosen.wrong = false;
            change(chosen);
        }
    }
}

fn press(app: &mut App, key: &KeyEvent, _: &mut Tx) -> bool {
    let sends = key.key == Key::Enter && app.snoozing.as_ref().is_some_and(|it| it.calendar.is_none());
    if sends {
        app.snooze_chosen();
    }
    sends
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(chosen) = &app.snoozing else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let back = |app: &mut App| app.snoozing = None;
    let kind =
        SegmentedControl::new(&[texts.date_and_time, texts.snooze_duration], Some(usize::from(chosen.lasts)))
            .key("kind")
            .label(texts.snooze_kind)
            .width(Some(2.0 * FIELD + GAP))
            .look(look.theme.segmented())
            .on_pick(|app: &mut App, at, _| app.change_snooze(|it| it.lasts = at == 1))
            .build(&look.theme.kit)
            .w_full();
    let mut above = Vec::new();
    let fields = if chosen.lasts {
        [amount(chosen, look), unit(app, chosen, look, &mut above)]
    } else {
        [date(app, chosen, look, &mut above), time(chosen, look)]
    };
    let wrong = chosen.wrong.then(|| {
        let said = if chosen.lasts { texts.not_a_duration } else { texts.not_a_future };
        let said = text(said).key("wrong").font(font::UI).color(t.destructive_foreground).wrap();
        said.live_region(rune::LiveRegion::Assertive)
    });
    let body = col()
        .gap(16.0)
        .child(kind)
        .child(row().key("fields").w_full().gap(GAP).flex_wrap().children(fields))
        .children(wrong);
    let edit = Button::new(texts.edit_snooze_options).glyph(&icons::SETTINGS_2).kind(Kind::GhostMuted);
    let edit = edit.build(look, |app: &mut App, tx: &mut Tx| {
        app.snoozing = None;
        let name = texts.snooze_options.to_owned();
        app.go_to_setting(Place { page: Page::Threads, name, line: Some(OPTIONS.to_owned()) }, tx);
    });
    let buttons = vec![
        edit.key("options"),
        spacer(),
        Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel"),
        Button::new(texts.snooze).kind(Kind::Main).build(look, App::snooze_chosen).key("act"),
    ];
    let (title, why) = (texts.custom_snooze, texts.custom_snooze_detail);
    Sheet { key: "custom-snooze", title, why, width: WIDTH, body: Some(body), buttons, back }
        .fill(press, look, layer);
    layer.append(&mut above);
}

fn named(look: &Look, name: &str, field: El) -> El {
    let label = text(name.to_owned()).key("label").font(font::UI_MEDIUM).color(look.theme.t.foreground);
    col().key(name.to_owned()).w(FIELD).gap(8.0).child(label).child(field)
}

/// What a field is filled with.
fn ground(look: &Look) -> Color {
    let t = &look.theme.t;
    if look.theme.dark { t.input.alpha(t.input.a * 0.32) } else { t.popover }
}

fn date(app: &App, chosen: &Custom, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, t, texts) = (&look.theme, &look.theme.t, look.texts);
    let open = chosen.calendar.is_some();
    let said = text(written(chosen.date, texts)).key("value").font(font::UI_MEDIUM).color(t.foreground);
    let face = row()
        .key("snooze-day")
        .w(FIELD)
        .h(32.0)
        .px(11.0)
        .gap(8.0)
        .center_y()
        .justify_between()
        .radius(size::CONTROL_RADIUS)
        .fill(ground(look))
        .border(1.0, t.input)
        .box_shadow(Shadow { y: 1.0, blur: 2.0, color: Color::BLACK.alpha(0.05), ..Shadow::default() })
        .hover(t.accent)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", texts.choose_date, written(chosen.date, texts)))
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(said)
        .child(icon(&icons::CALENDAR, size::ICON).color(t.muted_foreground).a11y_hidden())
        .on_press(|app: &mut App| {
            app.change_snooze(|it| {
                let date = it.date;
                it.calendar =
                    it.calendar.take().map_or_else(|| Some(DatePickerState::new(Some(date))), |_| None);
            });
        });
    let mut popover = Popover::new("snooze-calendar")
        .trigger(face)
        .label(texts.choose_date)
        .open(open)
        .placement(Placement::BottomStart)
        .on_close(|app: &mut App| app.change_snooze(|it| it.calendar = None));
    if let Some(calendar) = &chosen.calendar {
        let today = day_of(app.now, LocalTime::at);
        let picker = DatePicker::new(calendar)
            .key("snooze-date")
            .labels(labels(texts))
            .today(today)
            .min(today)
            .first_day_of_week(if texts.half_days.is_empty() { Weekday::Monday } else { Weekday::Sunday })
            .year_navigation(false)
            .on_edit(|app: &mut App| {
                let chosen = app.snoozing.get_or_insert_with(|| Custom::new(Vec::new(), app.now));
                let date = chosen.date;
                chosen.calendar.get_or_insert_with(|| DatePickerState::new(Some(date)))
            })
            .on_select(|app: &mut App, date| {
                app.change_snooze(|it| {
                    it.date = date;
                    it.calendar = None;
                });
            });
        popover = popover.child(picker.build(&theme.kit));
    }
    named(look, texts.date, popover.build(&theme.kit, layer))
}

/// A day with the name of its month: "Oct 21, 2026".
fn written(date: DateValue, texts: &Texts) -> String {
    let month = texts.months_short.split(' ').nth(usize::from(date.month()) - 1).unwrap_or_default();
    let form = texts.date_with_month.replace("{d}", &date.day().to_string());
    form.replace("{m}", month).replace("{y}", &date.year().to_string())
}

/// The calendar in the language of the window.
pub fn labels(texts: &'static Texts) -> DateLabels {
    fn split<const N: usize>(all: &'static str) -> [&'static str; N] {
        let mut names = all.split(' ');
        std::array::from_fn(|_| names.next().unwrap_or_default())
    }
    DateLabels::new()
        .months(split(texts.months_long))
        .months_short(split(texts.months_short))
        .weekdays_short(split(texts.weekdays_short))
        .weekdays_full(split(texts.weekdays_long))
        .format_day_label(|date, _| written(date, texts))
        .prev_month(texts.month_before)
        .next_month(texts.month_after)
        .calendar(texts.choose_date)
        .hour(texts.unit_hours)
        .minute(texts.unit_minutes)
}

fn time(chosen: &Custom, look: &Look) -> El {
    let texts = look.texts;
    let field = TimeField::new(&chosen.time)
        .key("snooze-time")
        .label(texts.time)
        .labels(labels(texts))
        .hour_12(!texts.half_days.is_empty())
        .leading_icon(false)
        // Its parts are as high as a line and two points, and are to be hit.
        .text_style(font::UI.lh(size::TARGET - 2.0))
        .height(32.0)
        .width(Some(FIELD))
        .invalid(chosen.wrong)
        .on_edit(|app: &mut App| {
            let now = app.now;
            &mut app.snoozing.get_or_insert_with(|| Custom::new(Vec::new(), now)).time
        })
        .on_change(|app: &mut App, _| app.change_snooze(|_| {}))
        .build(&look.theme.kit);
    let t = &look.theme.t;
    let field = if chosen.wrong { field } else { field.fill(ground(look)).border(1.0, t.input) };
    named(look, texts.time, field)
}

fn amount(chosen: &Custom, look: &Look) -> El {
    let texts = look.texts;
    let field = NumberField::new(&chosen.amount)
        .label(texts.snooze_for)
        .min(0.0)
        .step(1.0)
        .stepper(true)
        .invalid(chosen.wrong)
        .on_edit(|app: &mut App| {
            let now = app.now;
            &mut app.snoozing.get_or_insert_with(|| Custom::new(Vec::new(), now)).amount
        })
        .on_change(|app: &mut App, _| app.change_snooze(|_| {}))
        // It would keep Enter for itself.
        .on_key(press)
        .build(&look.theme.kit)
        .key("snooze-amount");
    named(look, texts.snooze_for, row().w(FIELD).child(field.grow(1.0)))
}

fn unit(app: &App, chosen: &Custom, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let names = [texts.unit_minutes, texts.unit_hours, texts.unit_days];
    let options: Vec<_> =
        names.iter().enumerate().map(|(at, it)| SelectOption::new(at.to_string(), *it)).collect();
    let current = chosen.unit.to_string();
    let state = app.picks.get(UNIT).copied().unwrap_or_default();
    let face = field(look, names[chosen.unit], FIELD, state.is_open()).h(32.0);
    let select = Select::new(UNIT)
        .options(options)
        .label(texts.unit)
        .current(Some(&current))
        .open_state(&state, |app: &mut App| app.picks.entry(UNIT.into()).or_default())
        .on_choose(|app: &mut App, id, _| {
            if let Ok(at) = id.parse() {
                app.change_snooze(|it| it.unit = at);
            }
        });
    named(look, texts.unit, dropdown(look, select, face, FIELD, layer))
}
