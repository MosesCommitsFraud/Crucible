//! A time of the user's own, in whole days.

use crucible_kit::{Button, Kind, Look};
use crucible_theme::font;
use rune::{El, KeyEvent, LocalTime, Tx, col, text};
use rune_kit::{DatePicker, DatePickerState, DateRange, DateValue, Weekday};

use super::figures::{Slots, day, named_days};
use crate::app::App;
use crate::sheet::Sheet;
use crate::snooze;

const WIDTH: f32 = 320.0;
/// So many days can be shown at once, and as far back one can go.
const LONGEST: i64 = 366;
const EPOCH: DateValue = DateValue::new(1970, 1, 1).expect("this day is in the calendar");

/// The first and the last day, both of them within, counted since 1970.
pub type Days = [i64; 2];

fn date(day: i64) -> DateValue {
    i32::try_from(day).ok().and_then(|it| EPOCH.add_days(it)).unwrap_or(EPOCH)
}

fn days(it: DateRange) -> Days {
    [it.start, it.end].map(|it| EPOCH.days_until(it))
}

/// What is marked so far. After the first press it is one day.
fn chosen(it: &DatePickerState) -> Option<Days> {
    it.range_anchor().map(DateRange::single).or_else(|| it.selected_range()).map(days)
}

impl App {
    fn today(&self) -> i64 {
        day((self.clock)(), LocalTime::at)
    }

    /// Begins with the days that the page shows.
    pub fn choose_days(&mut self) {
        let today = self.today();
        let shown = Slots::shown(&self.spending.shown, self.counted_at()).days();
        let [from, to] = shown.map(|it| it.clamp(today + 1 - LONGEST, today));
        let shown = DateRange::new(date(from), date(to));
        // The end is what somebody most likely wants to change.
        self.spending.calendar = Some(DatePickerState::with_range_focus(Some(shown), date(to)));
        self.spending.choosing = true;
    }

    fn show_chosen(&mut self) {
        let Some(days) = self.spending.calendar.as_ref().and_then(chosen) else { return };
        self.spending.choosing = false;
        self.show_days(days);
    }

    pub fn show_days(&mut self, days: Days) {
        let known = self.since();
        self.spending.shown.days = Some(days);
        self.spending.pointed = None;
        if self.since() < known {
            // What is on its way does not reach back so far.
            let all = std::iter::once(&mut self.spending.here).chain(self.spending.others.values_mut());
            all.for_each(|it| it.outdated = [it.asking, it.reading]);
            self.ask_spent();
            self.spending.refreshing = self.spending.busy();
        }
    }
}

fn press(_: &mut App, _: &KeyEvent, _: &mut Tx) -> bool {
    false
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(picked) = app.spending.calendar.as_ref().filter(|_| app.spending.choosing) else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let today = app.today();
    let calendar = DatePicker::new(picked)
        .key("usage-days")
        .labels(snooze::labels(texts).calendar(texts.usage_period))
        .today(date(today))
        .range(date(today + 1 - LONGEST)..=date(today))
        .first_day_of_week(if texts.half_days.is_empty() { Weekday::Monday } else { Weekday::Sunday })
        .year_navigation(false)
        .on_edit(|app: &mut App| {
            app.spending.calendar.get_or_insert_with(|| DatePickerState::new_range(None))
        })
        .build(&look.theme.kit);
    let said = chosen(picked).map(|it| {
        let long = (texts.limit_days)((it[1] + 1 - it[0]) as usize);
        format!("{} · {long}", named_days(it, texts))
    });
    let said = said.unwrap_or_else(|| texts.pick_days.to_owned());
    let said =
        text(said).key("chosen").font(font::even(font::SMALL)).color(t.muted_foreground).role("status");
    let body = col().w_full().gap(12.0).items_center().child(calendar).child(said);
    let back = |app: &mut App| app.spending.choosing = false;
    let there = chosen(picked).is_some();
    let buttons = vec![
        Button::new(texts.cancel).kind(Kind::Outline).build(look, back).key("cancel"),
        Button::new(texts.show_days).kind(Kind::Main).enabled(there).build(look, App::show_chosen).key("act"),
    ];
    Sheet {
        key: "usage-days",
        title: texts.own_days,
        why: "",
        width: WIDTH,
        body: Some(body),
        buttons,
        back,
    }
    .fill(press, look, layer);
}
