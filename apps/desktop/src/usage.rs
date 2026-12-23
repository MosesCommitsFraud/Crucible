//! What the agents used and what is left of their limits, in a window of its own. Its measures are those of T3 Code and
//! DevBench, see THIRD_PARTY_NOTICES.md.

mod asking;
mod breakdown;
mod causes;
mod chart;
pub mod credits;
mod figures;
mod header;
pub mod limits;
mod model;
mod overview;
mod prices;
mod quotas;
pub mod reported;
mod sums;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crucible_kit::{Look, Texts, skeleton};
use crucible_proto::{Account, Call, Elsewhere, Failure, QuotaSource, Records, Spent, SpentTurn, Time};
use crucible_theme::font;
use rune::{El, col, row, text};
use rune_kit::MenuState;
use serde::{Deserialize, Serialize};

pub use asking::access;
pub use causes::model_name;
use figures::Slots;
pub use figures::{count, grouped, span, whole_percent as percent};
pub use header::header;
pub use limits::{from_now, left, named};
pub use overview::{known_name, provider_name};
pub use quotas::named as quota_name;
use sums::Used;

use crate::app::App;
use crate::others::Reach;
use crate::reason;

const MINUTE: Time = 60_000;
const HOUR: Time = 60 * MINUTE;
const DAY: Time = 24 * HOUR;
/// How far back the daemon is asked. Every period is a part of that, so choosing another one needs no question.
const KNOWN: Time = 91 * DAY;
/// How often the window asks without the page being open, so that the list can say what a day cost.
const RECALL: Time = 5 * MINUTE;
/// How wide the page gets.
pub const WIDE: f32 = 976.0;
/// Below this width of the page what stands side by side goes below each other.
const NARROW: f32 = 720.0;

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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    Cost,
    Tokens,
}

/// What the page is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    Cost,
    Tokens,
    #[default]
    Limits,
}

impl Topic {
    pub const ALL: [Self; 3] = [Self::Cost, Self::Tokens, Self::Limits];

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Cost => texts.cost,
            Self::Tokens => texts.tokens,
            Self::Limits => texts.limits,
        }
    }

    fn measure(self) -> Option<Measure> {
        match self {
            Self::Cost => Some(Measure::Cost),
            Self::Tokens => Some(Measure::Tokens),
            Self::Limits => None,
        }
    }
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
    pub topic: Topic,
    pub period: Period,
    /// The kinds of agents that are left out.
    pub hidden: BTreeSet<String>,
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
    /// The reset credits of accounts.
    pub credits: credits::Credits,
    menus: BTreeMap<&'static str, MenuState>,
    /// The person asked to add up again, and the answers are not there yet.
    refreshing: bool,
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

    pub fn ask_spent_of(&mut self, home: Option<&str>) {
        let since = (self.clock)().saturating_sub(KNOWN);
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

    /// Adds up again because the person asked for it, or asks for the limits.
    fn refresh_usage(&mut self) {
        if self.spending.shown.topic == Topic::Limits
            && let Some(link) = &self.link
        {
            link.accounts(Call::CheckLimits);
        }
        self.ask_spent();
        self.spending.refreshing = self.spending.busy();
    }

    /// Allows or forbids to read the records of an account.
    pub fn allow_records(&mut self, home: Option<&str>, account: &str, allowed: bool) {
        let since = (self.clock)().saturating_sub(KNOWN);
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

    pub fn show_usage(&mut self, topic: Topic) {
        self.spending.shown.topic = topic;
        self.spending.pointed = None;
    }

    pub fn show_period(&mut self, period: Period) {
        if self.spending.shown.topic != Topic::Limits {
            self.spending.shown.period = period;
            self.spending.pointed = None;
        }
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

/// `room` is how wide it is.
pub fn page(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let topic = app.spending.shown.topic;
    prices::dialog(app, look, layer);
    let note = |said: String| {
        text(said).key("note").font(font::UI).color(look.theme.t.muted_foreground).wrap().w_full()
    };
    let Some(measure) = topic.measure() else {
        return match app.shown_places().next() {
            Some(_) => vec![limits::section(app, look, room, layer)],
            None => vec![note(texts.usage_no_place_limits.into())],
        };
    };
    if let Some(asked) = asking::question(app, look) {
        return vec![asked];
    }
    let places: Vec<_> = app.shown_places().collect();
    if places.is_empty() {
        return vec![note(texts.usage_no_place.into())];
    }
    let known = |it: &Computer| it.counted.is_some_and(|it| it.known.is_some());
    if !places.iter().any(known) {
        let failed: Vec<_> = places
            .iter()
            .filter_map(|it| Some((it.name(texts), it.counted?.failed.as_ref()?)))
            .map(|(name, why)| {
                let why = reason::said(why, texts);
                note(if places.len() > 1 { format!("{name}: {why}") } else { why })
            })
            .collect();
        return if failed.len() == places.len() {
            vec![col().key("failed").w_full().py(48.0).gap(8.0).children(failed)]
        } else {
            vec![waiting(look, room)]
        };
    }
    let slots = Slots::of(app.spending.shown.period, app.counted_at());
    let used = app.used(&slots);
    model::dialog(app, &used, &slots, measure, look, layer);
    let messages = places.iter().filter_map(|it| it.counted?.unread.as_ref()).map(|it| {
        let words = text(reason::said(it, texts)).font(font::UI).color(look.theme.t.muted_foreground);
        words.wrap().w_full().pb(16.0)
    });
    let shown = [
        overview::top(app, &used, &slots, measure, look, room),
        overview::totals(&used, look, room),
        overview::types(&used, measure, look, room),
        breakdown::section(app, &used, &slots, measure, look),
    ];
    let page = col().key("overview").w_full().gap(24.0).children(messages).children(shown);
    vec![page]
}

/// What stands in the place of the numbers until they are known.
fn waiting(look: &Look, room: f32) -> El {
    let block = |wide: f32, high: f32| skeleton(look, high).w(wide);
    let providers = (0..2).map(|at| {
        let name = row().w_full().h(20.0).center_y().justify_between();
        let name = name.child(block(120.0, 14.0)).child(block(56.0, 14.0));
        col().key(format!("provider-{at}")).w_full().gap(4.0).child(name).child(block(144.0, 16.0))
    });
    let left = col()
        .key("left")
        .gap(20.0)
        .child(col().gap(4.0).child(block(144.0, 40.0)).child(block(128.0, 16.0)))
        .children(providers);
    let chart = col().w_full().pl(64.0).gap(4.0).child(skeleton(look, 224.0).w_full());
    let chart = chart.child(skeleton(look, 16.0).w_full());
    let right = col().key("right").gap(12.0).child(block(96.0, 20.0)).child(chart);
    let totals = overview::five(look, room, |_| block(64.0, 24.0));
    let types = col().key("types").w_full().gap(10.0);
    let types = types.child(block(112.0, 20.0)).child(block(room.min(464.0), 8.0)).child(block(288.0, 16.0));
    let table = col().key("breakdown").w_full().gap(12.0);
    let table = table.child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(overview::heading(look, look.texts.breakdown))
            .child(block(112.0, 28.0)),
    );
    col()
        .key("waiting")
        .w_full()
        .gap(24.0)
        .role("status")
        .label(look.texts.usage_asking)
        .child(overview::beside(left, right, room))
        .child(totals)
        .child(types)
        .child(table.child(skeleton(look, 176.0).w_full()))
}
