//! What the agents used and what is left of their limits, on one page. Its measures are those of T3 Code and
//! DevBench, see tools/licenses.toml.

mod asking;
mod breakdown;
mod causes;
mod chart;
mod course;
pub mod credits;
mod figures;
pub mod glance;
mod header;
pub mod limits;
mod model;
mod overview;
mod prices;
mod quotas;
mod range;
pub mod reported;
mod sums;
mod year;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crucible_kit::{Look, Texts, skeleton};
use crucible_proto::{Account, Call, Elsewhere, Failure, QuotaSource, Records, Spent, SpentTurn, Time};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, row, text};
use rune_kit::{DatePickerState, MenuState};
use serde::{Deserialize, Serialize};

pub use asking::access;
pub use causes::model_name;
use figures::Slots;
pub use figures::{count, grouped, span, whole_percent as percent};
pub use header::header;
pub use limits::{from_now, left, limit_for, named, remaining};
pub use overview::{known_name, provider_name};
pub use quotas::named as quota_name;
use sums::Used;

use crate::app::App;
use crate::others::Reach;
use crate::reason;

const MINUTE: Time = 60_000;
const HOUR: Time = 60 * MINUTE;
pub const DAY: Time = 24 * HOUR;
/// How far back the daemon is asked. Every period is a part of that, so choosing another one needs no question. Only
/// days of the user's own may be older.
const KNOWN: Time = 91 * DAY;
/// How often the window asks without the page being open, so that the list can say what a day cost.
const RECALL: Time = 5 * MINUTE;
/// How wide the page gets.
pub const WIDE: f32 = 760.0;
/// What a line is about, before its bar.
const NAME: f32 = 168.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Day,
    Week,
    #[default]
    Month,
    Quarter,
}

impl Period {
    pub const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Quarter];

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Day => texts.last_day,
            Self::Week => texts.last_week,
            Self::Month => texts.last_month,
            Self::Quarter => texts.last_quarter,
        }
    }
}

/// What is counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Measure {
    #[default]
    Cost,
    Tokens,
}

/// A part of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Topic {
    Cost,
    Tokens,
    Limits,
}

/// What the use is told apart by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cause {
    #[default]
    Model,
    Time,
    Effort,
    Project,
    Thread,
}

/// What the page shows, kept for the next time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shown {
    pub measure: Measure,
    pub period: Period,
    /// The first and the last day in place of the period, counted since 1970.
    pub days: Option<range::Days>,
    /// The kinds of agents that are left out.
    pub hidden: BTreeSet<String>,
    /// The windows that stay in sight below the one of their agent that runs out first.
    pub windows: BTreeSet<String>,
    /// The year on GitHub is left out.
    pub without_year: bool,
}

/// A computer, by its address if it is not this one.
type Home = Option<String>;

/// What one computer said about the use of its agents.
#[derive(Default)]
pub struct Counted {
    /// When it was asked, and every turn of the longest period until then.
    pub known: Option<(Time, Vec<SpentTurn>)>,
    /// What ran without Crucible, and whose records the person allowed to read.
    pub elsewhere: Option<Elsewhere>,
    /// The servers that say what is left of quotas.
    pub quotas: Vec<QuotaSource>,
    asking: bool,
    /// The first time, this takes a while.
    reading: bool,
    /// Prices changed while the answer to either was on its way, so it counts with the old ones.
    outdated: [bool; 2],
    failed: Option<Failure>,
    unread: Option<Failure>,
}

impl Counted {
    /// The agents whose records nobody has allowed or forbidden to read yet.
    pub fn undecided(&self) -> impl Iterator<Item = &Records> {
        self.elsewhere.iter().flat_map(|it| &it.records).filter(|it| it.allowed.is_none())
    }
}

#[derive(Default)]
pub struct Spending {
    pub shown: Shown,
    pub cause: Cause,
    pub here: Counted,
    pub others: BTreeMap<String, Counted>,
    /// The computers that are left out.
    away: BTreeSet<Home>,
    /// The hour or day of the chart the pointer is at, and where that is.
    pointed: Option<chart::Pointed>,
    /// The model whose own window is open.
    pub open: Option<causes::By>,
    /// What models cost, while the user changes it.
    prices: Option<prices::Editing>,
    /// The agents that are not to be allowed, while the page asks for it.
    denied: BTreeSet<(Home, String)>,
    /// The window of a subscription the pointer is on.
    limit: Option<String>,
    /// The agent whose other windows are shown, and the one that shows what its use is made of.
    pub windows: Option<String>,
    /// The agent whose windows are chosen, and where that was asked for.
    also: Option<(String, rune::PointerPress)>,
    pub agent: Option<String>,
    /// The reset credits of accounts.
    pub credits: credits::Credits,
    /// Whether days are being chosen, and the calendar for that. It still hears the pointer while it goes away.
    pub choosing: bool,
    calendar: Option<DatePickerState>,
    /// What the user did on GitHub.
    year: year::Year,
    menus: BTreeMap<&'static str, MenuState>,
    /// The person asked to add up again, and the answers are not there yet.
    refreshing: bool,
    /// What was added up for a new thread and the details of one.
    glance: glance::Kept,
    /// When the window last asked on its own, so that it does not ask all the time.
    pub recalled: Option<Time>,
}

impl Spending {
    pub fn of(&mut self, home: Option<&str>) -> &mut Counted {
        match home {
            Some(address) => self.others.entry(address.to_owned()).or_default(),
            None => &mut self.here,
        }
    }

    fn busy(&self) -> bool {
        std::iter::once(&self.here).chain(self.others.values()).any(|it| it.asking || it.reading)
    }
}

/// A computer the page can show, with what it said.
struct Computer<'a> {
    /// `None` for this one.
    name: Option<String>,
    address: Option<&'a str>,
    accounts: &'a [Account],
    reach: Option<&'a Reach>,
    counted: Option<&'a Counted>,
}

impl Computer<'_> {
    fn name<'a>(&'a self, texts: &Texts) -> &'a str {
        self.name.as_deref().unwrap_or(texts.this_machine)
    }

    fn home(&self) -> Home {
        self.address.map(str::to_owned)
    }

    fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|it| it.id == id)
    }
}

impl App {
    /// Asks every computer again, since the agents go on working.
    pub fn ask_spent(&mut self) {
        self.ask_spent_of(None);
        let others = self.others.all.iter().filter(|it| it.reach == Reach::Connected);
        for address in others.map(|it| it.address.clone()).collect::<Vec<_>>() {
            self.ask_spent_of(Some(&address));
        }
    }

    /// How far back everything has to be known.
    fn since(&self) -> Time {
        let usual = (self.clock)().saturating_sub(KNOWN);
        // A day more, as the day begins at another time elsewhere.
        let own = self.spending.shown.days.map(|it| (it[0] - 1).max(0) as Time * DAY);
        own.map_or(usual, |it| it.min(usual))
    }

    pub fn ask_spent_of(&mut self, home: Option<&str>) {
        let since = self.since();
        let Some(link) = &self.link else { return };
        let counted = self.spending.of(home);
        if !std::mem::replace(&mut counted.asking, true) {
            link.spent(home, since);
        }
        if !std::mem::replace(&mut counted.reading, true) {
            link.elsewhere(home, since, None);
        }
        link.quotas(home, Call::Quotas { read: true });
    }

    pub fn quotas_known(&mut self, home: Option<Arc<str>>, result: Result<Vec<QuotaSource>, Failure>) {
        if home.is_none() {
            self.quota_answered(&result);
        }
        // One from before has none.
        if let Ok(sources) = result {
            self.spending.of(home.as_deref()).quotas = sources;
        }
    }

    /// Adds up again and asks for the limits because the person asked for it.
    fn refresh_usage(&mut self) {
        if let Some(link) = &self.link {
            link.accounts(Call::CheckLimits);
        }
        self.ask_spent();
        self.ask_year(true);
        self.spending.refreshing = self.spending.busy();
    }

    /// Allows or forbids to read the records of an account.
    pub fn allow_records(&mut self, home: Option<&str>, account: &str, allowed: bool) {
        let since = self.since();
        if let Some(link) = &self.link {
            self.spending.of(home).reading = true;
            link.elsewhere(home, since, Some((account.to_owned(), allowed)));
        }
    }

    pub fn elsewhere_known(&mut self, home: Option<Arc<str>>, result: Result<Elsewhere, Failure>) {
        let counted = self.spending.of(home.as_deref());
        counted.reading = false;
        match result {
            Ok(found) => (counted.elsewhere, counted.unread) = (Some(found), None),
            Err(failure) => counted.unread = Some(failure),
        }
        let again = std::mem::take(&mut counted.outdated[1]);
        if home.is_none() {
            self.allow_undecided();
        }
        if again {
            self.ask_spent_of(home.as_deref());
        }
        self.spending.refreshing &= self.spending.busy();
    }

    pub fn spent_known(&mut self, home: Option<Arc<str>>, result: Result<Spent, Failure>) {
        let now = (self.clock)();
        let counted = self.spending.of(home.as_deref());
        counted.asking = false;
        match result {
            Ok(spent) => (counted.known, counted.failed) = (Some((now, spent.turns)), None),
            Err(failure) => counted.failed = Some(failure),
        }
        if std::mem::take(&mut counted.outdated[0]) {
            self.ask_spent_of(home.as_deref());
        }
        self.spending.refreshing &= self.spending.busy();
        // The limits are among that.
        self.start_again();
    }

    /// Asks once in a while, and soon after a turn ended.
    pub fn recall_spent(&mut self) {
        let now = (self.clock)();
        if self.spending.recalled.is_none_or(|it| now.saturating_sub(it) >= RECALL) {
            self.spending.recalled = Some(now);
            self.ask_spent();
        }
    }

    /// Brings a part of the page into sight, with the chart showing what it is about.
    pub fn show_usage(&mut self, topic: Topic, tx: &mut Tx) {
        match topic {
            Topic::Cost => self.measure(Measure::Cost),
            Topic::Tokens => self.measure(Measure::Tokens),
            Topic::Limits => {}
        }
        tx.scroll_into_view(if topic == Topic::Limits { "limits" } else { "stats" });
    }

    pub fn measure(&mut self, measure: Measure) {
        self.spending.shown.measure = measure;
        self.spending.pointed = None;
    }

    pub fn show_period(&mut self, period: Period) {
        (self.spending.shown.period, self.spending.shown.days) = (period, None);
        self.spending.pointed = None;
    }

    fn places(&self) -> impl Iterator<Item = Computer<'_>> {
        let here = Computer {
            name: None,
            address: None,
            accounts: &self.accounts,
            reach: None,
            counted: Some(&self.spending.here),
        };
        std::iter::once(here).chain(self.others.all.iter().map(|it| Computer {
            name: Some(self.name_of(&Some(it.address.clone()))),
            address: Some(&it.address),
            accounts: &it.accounts,
            reach: Some(&it.reach),
            counted: self.spending.others.get(&*it.address),
        }))
    }

    fn shown_places(&self) -> impl Iterator<Item = Computer<'_>> {
        self.places().filter(|it| !self.spending.away.contains(&it.home()))
    }

    /// When the numbers of the page are from.
    fn counted_at(&self) -> Time {
        let known = self.shown_places().filter_map(|it| Some(it.counted?.known.as_ref()?.0));
        known.max().unwrap_or_else(|| (self.clock)())
    }

    /// What was used during the hours or days that are shown, wherever it was.
    fn used(&self, slots: &Slots) -> Vec<Used<'_>> {
        let mut used = Vec::new();
        for place in self.shown_places() {
            let Some(counted) = place.counted else { continue };
            let Computer { address, accounts, .. } = place;
            let account = |id: &str| accounts.iter().find(|it| it.id == id);
            let turns = counted.known.iter().flat_map(|it| &it.1).map(|it| {
                let thread = self.state.threads.get(&it.thread);
                Used::turn(it, address, thread.and_then(|it| account(&it.account)))
            });
            let outside = counted.elsewhere.iter().flat_map(|it| &it.uses);
            let outside = outside.map(|it| Used::outside(it, address, account(&it.account)));
            used.extend(turns.chain(outside).filter(|it| {
                slots.place(it.at).is_some() && !self.spending.shown.hidden.contains(it.provider())
            }));
        }
        used
    }
}

/// The limits, and below them what was used. `room` is how wide it is.
pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    prices::dialog(app, look, layer);
    range::dialog(app, look, layer);
    if app.shown_places().next().is_none() {
        return vec![note(look.texts.usage_no_place.into(), look)];
    }
    let edge = look.theme.t.foreground.alpha(0.08);
    let spend = col().key("spend").w_full().mt(12.0).pt(16.0).border_sides([1.0, 0.0, 0.0, 0.0], edge);
    let year = year::section(app, look, room);
    let year = year.map(|it| it.mt(16.0).pt(16.0).border_sides([1.0, 0.0, 0.0, 0.0], edge));
    let mut page = vec![limits::section(app, look, layer), spend.child(spent(app, look, room, layer))];
    page.extend(year);
    page
}

fn note(said: String, look: &Look) -> El {
    text(said).key("note").font(font::LINE).color(look.theme.t.muted_foreground).wrap().w_full()
}

fn spent(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    if let Some(asked) = asking::question(app, look) {
        return asked;
    }
    let places: Vec<_> = app.shown_places().collect();
    let known = |it: &Computer| it.counted.is_some_and(|it| it.known.is_some());
    if !places.iter().any(known) {
        let failed: Vec<_> = places
            .iter()
            .filter_map(|it| Some((it.name(texts), it.counted?.failed.as_ref()?)))
            .map(|(name, why)| {
                let why = reason::said(why, texts);
                note(if places.len() > 1 { format!("{name}: {why}") } else { why }, look)
            })
            .collect();
        return if failed.len() == places.len() {
            col().key("failed").w_full().gap(8.0).children(failed)
        } else {
            waiting(look)
        };
    }
    let measure = app.spending.shown.measure;
    let slots = Slots::shown(&app.spending.shown, app.counted_at());
    let used = app.used(&slots);
    model::dialog(app, &used, &slots, measure, look, layer);
    if used.is_empty() {
        // Once, instead of a chart and a table that both have nothing in them.
        return crucible_kit::empty(look, &icons::USAGE, texts.no_activity, "", None);
    }
    let messages = places.iter().filter_map(|it| it.counted?.unread.as_ref()).map(|it| {
        let words = text(reason::said(it, texts)).font(font::LINE).color(look.theme.t.muted_foreground);
        words.wrap().w_full()
    });
    col()
        .key("overview")
        .w_full()
        .gap(16.0)
        .children(messages)
        .child(overview::stats(app, &used, look))
        .child(overview::curves(app, &used, &slots, look, layer))
        .child(overview::agents(app, &used, look, room))
        .child(breakdown::section(app, &used, &slots, measure, look))
}

/// What stands in the place of the numbers until they are known.
fn waiting(look: &Look) -> El {
    let block = |wide: f32, high: f32| skeleton(look, high).w(wide);
    let stats = [144.0, 112.0, 128.0].map(|it| block(it, 30.0));
    let agents = (0..2).map(|at| {
        let line = row().key(format!("agent-{at}")).w_full().h(30.0).center_y().justify_between();
        line.child(block(120.0, 14.0)).child(block(160.0, 14.0))
    });
    col()
        .key("waiting")
        .w_full()
        .gap(16.0)
        .role("status")
        .label(look.texts.usage_asking)
        .child(row().key("stats").w_full().gap(32.0).children(stats))
        .child(skeleton(look, 200.0).w_full())
        .child(col().key("agents").w_full().children(agents))
        .child(skeleton(look, 176.0).w_full())
}

/// A quiet part of a line that can be pressed.
fn pressable(it: El, look: &Look) -> El {
    it.radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .hover(look.theme.calm.rest)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
}
