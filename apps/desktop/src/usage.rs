//! What the agents used: how much, when, of what kind, and what caused it.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::path::Path;

use crucible_kit::{Look, Texts, button, icon_button, meter, working};
use crucible_proto::{
    Account, Elsewhere, Failure, Limit, ProjectId, Records, Spent, SpentTurn, ThreadId, Time, Use,
};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Tx, col, el, icon, row, spacer, text};
use rune_kit::{SegmentedControl, Switch};

use crate::app::App;
use crate::emblem::{self, emblem};
use crate::picker;
use crate::reason;
use crate::settings::{group, led, line};

const HOUR: Time = 3_600_000;
/// From this part on a window is close to used up, also where the agent does not warn.
pub const WARN: f64 = 0.8;
const DAY: Time = 24 * HOUR;
/// How far back the daemon is asked. Every period is a part of that, so choosing another one needs no question.
const KNOWN: Time = 90 * DAY;
/// How often the window asks without the page being open, so that the list can say what a day cost.
const RECALL: Time = 5 * 60 * 1000;
/// How many causes are named before the rest is summed up.
const NAMED: usize = 12;
/// How high the tallest bar of the chart is.
const CHART: f32 = 96.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Period {
    Day,
    #[default]
    Week,
    Month,
    Quarter,
}

impl Period {
    const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Quarter];

    /// How long one bar of the chart stands for, and how many there are.
    fn bars(self) -> (Time, usize) {
        match self {
            Self::Day => (HOUR, 24),
            Self::Week => (DAY, 7),
            Self::Month => (DAY, 30),
            Self::Quarter => (DAY, 90),
        }
    }

    fn span(self) -> Time {
        let (each, count) = self.bars();
        each * count as Time
    }

    /// The name where four of them share a narrow line.
    fn short(self, texts: &Texts) -> &'static str {
        if self == Self::Day { texts.last_day_short } else { self.name(texts) }
    }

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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Measure {
    #[default]
    Cost,
    Tokens,
}

/// What the use is told apart by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cause {
    #[default]
    Agent,
    Model,
    Effort,
    Project,
    Thread,
}

impl Cause {
    const ALL: [Self; 5] = [Self::Agent, Self::Model, Self::Effort, Self::Project, Self::Thread];
}

/// What the page shows, and what the daemon said last.
#[derive(Default)]
pub struct Spending {
    pub period: Period,
    /// What the person chose. Until then see [`App::measure`].
    pub measure: Option<Measure>,
    pub cause: Cause,
    /// When it was asked, and every turn of the longest period until then.
    pub known: Option<(Time, Vec<SpentTurn>)>,
    asking: bool,
    /// What ran without Crucible, and whose records the person allowed to read.
    pub elsewhere: Option<Elsewhere>,
    /// The first time, this takes a while.
    reading: bool,
    unread: Option<Failure>,
    /// When the window last asked on its own, so that it does not ask all the time.
    pub recalled: Option<Time>,
    failed: Option<Failure>,
    /// The limits are shown over the sidebar.
    pub limits_open: bool,
}

impl App {
    /// Asks again every time, since the agents go on working.
    pub fn ask_spent(&mut self) {
        if let Some(link) = &self.link
            && !self.spending.asking
        {
            self.spending.asking = true;
            link.spent((self.clock)().saturating_sub(KNOWN));
        }
        if !self.spending.reading {
            self.ask_elsewhere(None);
        }
    }

    /// Before that allows or forbids to read the records of an account, if it is named.
    fn ask_elsewhere(&mut self, allow: Option<(String, bool)>) {
        if let Some(link) = &self.link {
            self.spending.reading = true;
            link.elsewhere((self.clock)().saturating_sub(KNOWN), allow);
        }
    }

    pub fn elsewhere_known(&mut self, result: Result<Elsewhere, Failure>) {
        self.spending.reading = false;
        match result {
            Ok(found) => {
                self.spending.elsewhere = Some(found);
                self.spending.unread = None;
            }
            Err(failure) => self.spending.unread = Some(failure),
        }
    }

    /// What was used during a period that ends now, wherever it was.
    fn used(&self, period: Period) -> Vec<Used<'_>> {
        let Some((now, turns)) = &self.spending.known else { return Vec::new() };
        let elsewhere = self.spending.elsewhere.iter().flat_map(|it| &it.uses);
        within(turns.iter().map(Used::from).chain(elsewhere.map(Used::from)), *now, period)
    }

    /// Asks once in a while, and soon after a turn ended.
    pub fn recall_spent(&mut self) {
        let now = (self.clock)();
        if self.spending.recalled.is_none_or(|it| now.saturating_sub(it) >= RECALL) {
            self.spending.recalled = Some(now);
            self.ask_spent();
        }
    }

    /// What the page counts: what the person chose, else the cost. Where no turn of the period names a price,
    /// the cost would be a page of "unknown", and tokens say more.
    pub fn measure(&self) -> Measure {
        let unpriced = || {
            let shown = self.used(self.spending.period);
            !shown.is_empty() && shown.iter().all(|it| it.cost.is_none())
        };
        self.spending.measure.unwrap_or_else(|| if unpriced() { Measure::Tokens } else { Measure::Cost })
    }

    /// What the last 24 hours used, if anything, in the words of the list, and whether that is a price.
    pub fn spent_lately(&self, texts: &Texts) -> Option<(String, bool)> {
        let day = Sum::of(&self.used(Period::Day));
        (!day.is_empty()).then(|| {
            // Tokens say more than a price nobody named.
            let measure = if day.priced { Measure::Cost } else { Measure::Tokens };
            match measure {
                Measure::Cost => (day.said(measure, texts), true),
                Measure::Tokens => (format!("{} {}", day.said(measure, texts), texts.tokens_unit), false),
            }
        })
    }

    pub fn spent_known(&mut self, result: Result<Spent, Failure>) {
        self.spending.asking = false;
        match result {
            Ok(spent) => {
                self.spending.known = Some(((self.clock)(), spent.turns));
                self.spending.failed = None;
            }
            Err(failure) => self.spending.failed = Some(failure),
        }
    }
}

/// Where something was used.
#[derive(Clone, Copy)]
enum Place<'a> {
    Here(&'a SpentTurn),
    Elsewhere(&'a Use),
}

/// What was used at a time, by one turn or in one hour without Crucible.
#[derive(Clone, Copy)]
struct Used<'a> {
    at: Time,
    turns: usize,
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
    cost: Option<f64>,
    place: Place<'a>,
}

impl<'a> From<&'a SpentTurn> for Used<'a> {
    fn from(it: &'a SpentTurn) -> Self {
        let SpentTurn { at, input, output, cache_read, cache_write, cost, .. } = *it;
        Self { at, turns: 1, input, output, cache_read, cache_write, cost, place: Place::Here(it) }
    }
}

impl<'a> From<&'a Use> for Used<'a> {
    fn from(it: &'a Use) -> Self {
        let Use { at, input, output, cache_read, cache_write, cost, .. } = *it;
        let (turns, place) = (it.turns as usize, Place::Elsewhere(it));
        Self { at, turns, input, output, cache_read, cache_write, cost, place }
    }
}

/// What a number of turns used together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sum {
    pub turns: usize,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub cost: f64,
    /// Turns that do not say what they cost.
    pub unpriced: usize,
    /// Whether anything says it.
    pub priced: bool,
}

impl Sum {
    fn add(&mut self, turn: &Used) {
        self.turns += turn.turns;
        self.input += turn.input;
        self.output += turn.output;
        self.cache_read += turn.cache_read;
        self.cache_write += turn.cache_write;
        match turn.cost {
            Some(cost) => {
                self.cost += cost;
                self.priced = true;
            }
            None => self.unpriced += turn.turns,
        }
    }

    fn is_empty(&self) -> bool {
        self.turns == 0 && self.tokens() == 0
    }

    fn of<'a>(turns: impl IntoIterator<Item = &'a Used<'a>>) -> Self {
        let mut sum = Self::default();
        turns.into_iter().for_each(|it| sum.add(it));
        sum
    }

    pub fn tokens(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }

    /// The same, unless nobody knows it.
    fn known(&self, measure: Measure) -> Option<f64> {
        let unknown = measure == Measure::Cost && !self.is_empty() && !self.priced;
        (!unknown).then(|| self.amount(measure))
    }

    fn amount(&self, measure: Measure) -> f64 {
        match measure {
            Measure::Cost => self.cost,
            Measure::Tokens => self.tokens() as f64,
        }
    }

    /// What they cost, if any of them says so.
    fn price(&self, texts: &Texts) -> String {
        if !self.is_empty() && !self.priced {
            return texts.price_unknown.to_owned();
        }
        money(self.cost, texts)
    }

    fn said(&self, measure: Measure, texts: &Texts) -> String {
        match measure {
            Measure::Cost => self.price(texts),
            Measure::Tokens => count(self.tokens(), texts),
        }
    }

    /// The other measure, for the line below.
    fn also(&self, measure: Measure, texts: &Texts) -> String {
        match measure {
            Measure::Cost => format!("{} {}", count(self.tokens(), texts), texts.tokens_unit),
            Measure::Tokens => self.price(texts),
        }
    }
}

/// The turns of a period that ends at `now`.
fn within<'a>(turns: impl Iterator<Item = Used<'a>>, now: Time, period: Period) -> Vec<Used<'a>> {
    let since = now.saturating_sub(period.span());
    turns.filter(|it| it.at >= since && it.at <= now).collect()
}

/// One sum for each bar of the chart, the oldest first.
fn bars(turns: &[Used], now: Time, period: Period) -> Vec<Sum> {
    let (each, count) = period.bars();
    let mut bars = vec![Sum::default(); count];
    for turn in turns {
        let back = (now.saturating_sub(turn.at) / each) as usize;
        if let Some(bar) = count.checked_sub(back + 1).and_then(|it| bars.get_mut(it)) {
            bar.add(turn);
        }
    }
    bars
}

/// Each cause with what it used, the largest first. Equal ones stay in the order in which they first worked.
fn caused<K: Eq + Hash + Clone>(turns: &[Used], measure: Measure, key: impl Fn(&Used) -> K) -> Vec<(K, Sum)> {
    let mut places: HashMap<K, usize> = HashMap::new();
    let mut sums: Vec<(K, Sum)> = Vec::new();
    for turn in turns {
        let key = key(turn);
        let at = *places.entry(key.clone()).or_insert_with(|| {
            sums.push((key, Sum::default()));
            sums.len() - 1
        });
        sums[at].1.add(turn);
    }
    sums.sort_by(|one, other| other.1.amount(measure).total_cmp(&one.1.amount(measure)));
    sums
}

/// Dollars, as the language writes them. Less than a cent is not nothing.
pub fn money(value: f64, texts: &Texts) -> String {
    let cents = (value * 100.0).round() as u64;
    if cents == 0 && value > 0.0 {
        return format!("< {}", money(0.01, texts));
    }
    let said = format!("{}{}{:02}", grouped(cents / 100, texts), texts.decimal_point, cents % 100);
    texts.money.replacen("{}", &said, 1)
}

/// With a sign between the thousands.
fn grouped(number: u64, texts: &Texts) -> String {
    let digits = number.to_string();
    let mut said = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            said.push_str(texts.thousands_sign);
        }
        said.push(digit);
    }
    said
}

/// A number of tokens in its largest unit, with one digit behind the point while it is short.
pub fn count(number: u64, texts: &Texts) -> String {
    let units = [(1_000_000_000, texts.billions), (1_000_000, texts.millions), (1_000, texts.thousands)];
    let Some((unit, name)) = units.into_iter().find(|it| number >= it.0) else { return number.to_string() };
    let tenths = (number * 10 + unit / 2) / unit;
    match tenths {
        0..100 => format!("{}{}{}{name}", tenths / 10, texts.decimal_point, tenths % 10),
        _ => format!("{}{name}", (tenths + 5) / 10),
    }
}

/// How long ago a bar of the chart began.
fn ago(bars: usize, period: Period, texts: &Texts) -> String {
    match period {
        Period::Day => (texts.hours_ago)(bars),
        _ => (texts.days_ago)(bars),
    }
}

/// `room` is how wide a group of the page is.
pub fn page(app: &App, look: &Look, room: f32) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let spending = &app.spending;
    // In a narrow window the two choices do not fit beside each other.
    let narrow = room < BESIDE;
    let periods = Period::ALL.map(|it| if narrow { it.short(texts) } else { it.name(texts) });
    let period = SegmentedControl::new(&periods, Some(spending.period as usize))
        .key("period")
        .label(spending.period.name(texts))
        .fit()
        .look(theme.segmented())
        .on_pick(|app: &mut App, at, _| app.spending.period = Period::ALL[at])
        .build(&theme.kit);
    let measure = SegmentedControl::new(&[texts.cost, texts.tokens], Some(app.measure() as usize))
        .key("measure")
        .label(texts.cost)
        .fit()
        .look(theme.segmented())
        .on_pick(|app: &mut App, at, _| app.spending.measure = Some([Measure::Cost, Measure::Tokens][at]))
        .build(&theme.kit);
    let again = icon_button(look, &icons::REFRESH, texts.refresh).key("again").on_press(App::ask_spent);
    let controls = if narrow {
        let below =
            row().key("below").w_full().gap(8.0).center_y().child(measure).child(spacer()).child(again);
        col().key("controls").w_full().pb(16.0).gap(8.0).child(period).child(below)
    } else {
        let all = row().key("controls").w_full().pb(16.0).gap(8.0).center_y();
        all.child(period).child(spacer()).child(measure).child(again)
    };
    let note = |key: &str, said: String| {
        let said = text(said).font(font::UI).color(theme.muted).wrap();
        row().key(key.to_owned()).w_full().px(14.0).py(24.0).child(said)
    };
    if let Some(failure) = &spending.failed {
        return vec![controls, group(look, "failed", None, vec![note("why", reason::said(failure, texts))])];
    }
    let Some((now, _)) = &spending.known else {
        return vec![controls, group(look, "waiting", None, vec![note("why", texts.usage_asking.into())])];
    };
    // The limits are about now, whatever time the page looks at.
    let limits = group(look, "limits", Some(texts.limits), limits(app, *now, look));
    // A question comes first. Once it is answered, the choice stands at the end.
    let undecided = |it: &Elsewhere| it.records.iter().any(|it| it.allowed.is_none());
    let (question, choice) = match elsewhere(app, look) {
        Some(it) if spending.elsewhere.as_ref().is_some_and(undecided) => (Some(it), None),
        it => (None, it),
    };
    let turns = app.used(spending.period);
    if turns.is_empty() {
        let nothing = group(look, "nothing", None, vec![note("why", texts.usage_none.into())]);
        return [controls].into_iter().chain(question).chain([nothing, limits]).chain(choice).collect();
    }
    let total = Sum::of(&turns);
    let sections = [
        group(
            look,
            "overview",
            None,
            vec![summary(app, &turns, &total, look, narrow), chart(app, &turns, *now, look)],
        ),
        group(look, "parts", Some(texts.usage_parts), parts(&total, look)),
        group(look, "causes", Some(texts.usage_causes), causes(app, &turns, &total, look, room)),
        limits,
    ];
    [controls].into_iter().chain(question).chain(sections).chain(choice).collect()
}

/// Whose records are read to count what ran without Crucible.
fn elsewhere(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let spending = &app.spending;
    let records = spending.elsewhere.iter().flat_map(|it| &it.records);
    let records = records.filter_map(|it| Some((it, app.accounts.iter().find(|one| one.id == it.account)?)));
    let mut rows: Vec<El> =
        records.map(|(it, account)| record(it, account, spending.reading, look)).collect();
    if let Some(failure) = &spending.unread {
        rows.push(line(look, &reason::said(failure, texts), None).key("unread"));
    }
    if rows.is_empty() {
        return None;
    }
    let undecided = spending.elsewhere.iter().flat_map(|it| &it.records).any(|it| it.allowed.is_none());
    let title = if undecided { texts.elsewhere_ask } else { texts.elsewhere };
    let detail = text(texts.elsewhere_detail).key("detail").font(font::SMALL).color(theme.muted).wrap();
    let about = row().key("about").w_full().px(14.0).py(10.0).gap(12.0).center_y();
    let about = about.child(detail.w(0.0).grow(1.0));
    rows.insert(0, about.children(spending.reading.then(|| working(look, theme.muted))));
    Some(group(look, "elsewhere", Some(title), rows))
}

/// One account, with a question until it is answered and a switch from then on.
fn record(records: &Records, account: &Account, reading: bool, look: &Look) -> El {
    let texts = look.texts;
    let id = account.id.clone();
    let choose = move |allowed: bool| {
        let id = id.clone();
        move |app: &mut App| app.ask_elsewhere(Some((id.clone(), allowed)))
    };
    let answer = match records.allowed {
        Some(allowed) => Switch::new(allowed)
            .key("choice")
            .label(account.name.clone())
            .hide_label()
            .on_toggle(choose(!allowed))
            .build(&look.theme.kit)
            .min_h(size::TARGET)
            .center_y(),
        None => row()
            .key("answer")
            .gap(8.0)
            .child(button(look, texts.deny, false, !reading, choose(false)).key("deny"))
            .child(button(look, texts.allow, true, !reading, choose(true)).key("allow")),
    };
    let about = line(look, &account.name, records.folders.first().map(String::as_str)).child(answer);
    led(emblem::agent_tile(&account.provider, look, 24.0), about).key(format!("of-{}", account.id))
}

/// What each subscription reported last about its limits. Where none did, the page says so and guesses nothing.
fn limits(app: &App, now: Time, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let reported = app.reported();
    if reported.is_empty() {
        return vec![line(look, texts.limits_unknown, Some(texts.limits_detail))];
    }
    let left = app.settings.limits_left;
    let mut rows = Vec::new();
    for it in reported {
        rows.push(line(look, it.name, None).key(format!("account-{}", it.account)));
        let windows = it.limits.iter().map(|limit| window(limit, now, left, look));
        rows.extend(
            windows.zip(it.limits).map(|(row, limit)| row.key(format!("{}-{}", it.account, limit.window))),
        );
    }
    rows
}

/// How long a window lasts, as the agent said or its name says.
fn length(limit: &Limit) -> Option<Time> {
    limit.lasts.or(if limit.window.starts_with("five_hour") {
        Some(5 * HOUR)
    } else if limit.window.starts_with("seven_day") {
        Some(7 * 24 * HOUR)
    } else {
        None
    })
}

/// A window as the page names it: by how long it lasts, then what it is for alone, such as "Week, Opus".
pub fn named(limit: &Limit, texts: &Texts) -> String {
    let window = limit.window.as_str();
    let (base, rest) = if let Some(rest) = window.strip_prefix("five_hour") {
        (texts.limit_five_hours.to_owned(), rest)
    } else if let Some(rest) = window.strip_prefix("seven_day") {
        (texts.limit_week.to_owned(), rest)
    } else {
        let rest = window.split_once("_minutes").map_or("", |it| it.1);
        let base = match limit.lasts.map(|it| it / HOUR) {
            Some(hours) if hours > 0 && hours % 24 == 0 => (texts.limit_days)(hours as usize / 24),
            Some(hours) if hours > 0 => (texts.limit_hours)(hours as usize),
            _ => return window.to_owned(),
        };
        (base, rest)
    };
    let mut letters = rest.trim_start_matches('_').chars();
    match letters.next() {
        Some(first) => format!("{base}, {}", first.to_uppercase().chain(letters).collect::<String>()),
        None => base,
    }
}

/// Whether what was used so far, kept up, uses the window up before it starts over.
pub fn too_fast(limit: &Limit, now: Time) -> bool {
    let (Some(used), Some(resets), Some(length)) = (limit.used, limit.resets, length(limit)) else {
        return false;
    };
    let gone = length.saturating_sub(resets.saturating_sub(now));
    // Right after it began, a few requests say nothing about the pace.
    gone > length / 10 && used * length as f64 / gone as f64 > 1.0
}

pub fn from_now(time: Time, texts: &Texts) -> String {
    let minutes = time.div_ceil(60_000).max(1) as usize;
    if minutes < 60 {
        (texts.in_minutes)(minutes)
    } else if minutes < 2880 {
        (texts.in_hours)((minutes + 30) / 60)
    } else {
        (texts.in_days)((minutes + 720) / 1440)
    }
}

/// The colour of a window: used up, close to it or on the way there, or neither.
pub fn color(limit: &Limit, now: Time, look: &Look) -> Color {
    let theme = &look.theme;
    let over = limit.resets.is_some_and(|it| it <= now);
    if over {
        theme.muted
    } else if limit.reached {
        theme.error
    } else if limit.warned || limit.used.is_some_and(|it| it >= WARN) || too_fast(limit, now) {
        theme.attention
    } else {
        theme.accent
    }
}

/// What a window says of itself: what is used of it, or with `left` what is left.
pub fn percent(used: f64, left: bool) -> String {
    let used = (used * 100.0).round().clamp(0.0, 100.0);
    format!("{} %", if left { 100.0 - used } else { used })
}

/// How full the meter of a window is.
pub fn fill(used: f64, left: bool) -> f32 {
    let used = (used as f32).clamp(0.0, 1.0);
    if left { 1.0 - used } else { used }
}

/// One window of a subscription: how much of it is used, and when it starts over. With `left`, what is left.
fn window(limit: &Limit, now: Time, left: bool, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let name = named(limit, texts);
    // What was reported before it started over says nothing about now.
    let over = limit.resets.is_some_and(|it| it <= now);
    let fast = !over && !limit.reached && too_fast(limit, now);
    let again = limit
        .resets
        .filter(|_| !over)
        .map(|it| texts.limit_starts_over.replace("{}", &from_now(it - now, texts)));
    let detail = if over {
        Some(texts.limit_old.to_owned())
    } else {
        let first = (limit.reached).then_some(texts.limit_used_up.to_owned());
        let said: Vec<String> =
            first.into_iter().chain(again).chain(fast.then(|| texts.limit_pace.to_owned())).collect();
        (!said.is_empty()).then(|| said.join(". "))
    };
    let color = color(limit, now, look);
    let used = limit.used.filter(|_| !over);
    let value = used.map(|used| {
        let percent = percent(used, left);
        col()
            .key("value")
            .gap(4.0)
            .items_end()
            .child(text(percent).key("percent").font(font::UI_MEDIUM).color(theme.text))
            .child(el().key("share").w(96.0).child(meter(look, fill(used, left), color)))
    });
    line(look, &name, detail.as_deref()).children(value)
}

/// The one number, and what it counts.
/// `narrow` puts what stands beside the sum below it.
fn summary(app: &App, turns: &[Used], total: &Sum, look: &Look, narrow: bool) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let measure = app.measure();
    let threads: HashSet<_> = turns
        .iter()
        .filter_map(|it| if let Place::Here(it) = it.place { Some(it.thread) } else { None })
        .collect();
    let outside = Sum::of(turns.iter().filter(|it| matches!(it.place, Place::Elsewhere(_))));
    // What ran without Crucible is in no thread.
    let about = match outside.is_empty() {
        true => format!("{} {}", (texts.turns)(total.turns), (texts.across_threads)(threads.len())),
        false => (texts.turns)(total.turns),
    };
    let outside =
        (!outside.is_empty()).then(|| texts.elsewhere_part.replacen("{}", &outside.said(measure, texts), 1));
    let other = total.also(measure, texts);
    // A price that leaves turns out says so right below it: below the sum where the price is the sum, beside it
    // where tokens are. Where no turn names a price, "price unknown" has said it all.
    let unpriced = || {
        let some = total.unpriced > 0 && (measure == Measure::Cost || total.unpriced < total.turns);
        some.then(|| {
            let said = (texts.unpriced)(total.unpriced);
            text(said).key("unpriced").font(font::SMALL).color(theme.attention)
        })
    };
    let (below, beside_price) = match measure {
        Measure::Cost => (unpriced(), None),
        Measure::Tokens => (None, unpriced()),
    };
    let small = |key: &str, said: String| text(said).key(key.to_owned()).font(font::SMALL).color(theme.muted);
    let number = match measure {
        Measure::Cost => total.said(measure, texts),
        Measure::Tokens => format!("{} {}", total.said(measure, texts), texts.tokens_unit),
    };
    let number = text(number).key("total").font(font::QUESTION).color(theme.text);
    let beside = col()
        .key("beside")
        .gap(2.0)
        .child(text(other).key("other").font(font::UI_MEDIUM).color(theme.text))
        .children(beside_price)
        .child(small("about", about))
        .children(outside.map(|it| small("outside", it)));
    let estimate = (measure == Measure::Cost).then(|| small("estimate", texts.cost_estimate.into()));
    let sum = col().key("sum").gap(2.0).child(number).children(estimate).children(below);
    if narrow {
        return col().key("summary").w_full().px(14.0).py(14.0).gap(10.0).child(sum).child(beside);
    }
    let all = row().key("summary").w_full().px(14.0).py(14.0).gap(12.0).items_end();
    all.child(sum).child(spacer()).child(beside.items_end())
}

/// One bar for each hour or day, the latest at the right.
fn chart(app: &App, turns: &[Used], now: Time, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (period, measure) = (app.spending.period, app.measure());
    let bars = bars(turns, now, period);
    let most = bars.iter().map(|it| it.amount(measure)).fold(0.0, f64::max);
    let count = bars.len();
    let columns = bars.iter().enumerate().map(|(at, sum)| {
        let share = if most > 0.0 { (sum.amount(measure) / most) as f32 } else { 0.0 };
        let since = ago(count - at, period, texts);
        let label = format!("{since}: {} · {}", sum.said(measure, texts), (texts.turns)(sum.turns));
        // An empty one keeps its place as a line, so that the time stays readable.
        let (height, fill) =
            if sum.turns == 0 { (1.0, theme.line) } else { ((share * CHART).max(2.0), theme.accent) };
        col()
            .key(at.to_string())
            .grow(1.0)
            .min_w(0.0)
            .h(CHART)
            .justify_end()
            .role("img")
            .label(label.clone())
            .help(label)
            .child(el().key("bar").w_full().h(height).radius(2.0_f32.min(height / 2.0)).fill(fill))
    });
    let gap = if count > 40 { 1.0 } else { 3.0 };
    let small = |key: &str, said: String| text(said).key(key.to_owned()).font(font::SMALL).color(theme.muted);
    let largest = bars.iter().max_by(|one, other| one.amount(measure).total_cmp(&other.amount(measure)));
    let top = largest.map(|it| format!("{} {}", texts.at_most, it.said(measure, texts))).unwrap_or_default();
    col()
        .key("chart")
        .w_full()
        .px(14.0)
        .pt(12.0)
        .pb(10.0)
        .gap(6.0)
        .child(row().key("scale").w_full().child(spacer()).child(small("most", top)))
        .child(row().key("bars").w_full().gap(gap).items_end().children(columns))
        .child(
            row()
                .key("times")
                .w_full()
                .child(small("from", ago(count, period, texts)))
                .child(spacer())
                .child(small("until", texts.now.into())),
        )
}

/// A row with what it used and which share of the whole that is.
///
/// Without a part it is not known, and then no share is claimed.
fn share(look: &Look, row_: El, said: String, part: Option<f64>, whole: f64) -> El {
    let theme = &look.theme;
    let known = part.is_some();
    let part = part.filter(|_| whole > 0.0).map_or(0.0, |it| (it / whole) as f32);
    let percent = if known { format!("{} %", (part * 100.0).round()) } else { String::new() };
    let bar = el().key("share").w(96.0).child(meter(look, part.clamp(0.0, 1.0), theme.accent));
    let value = col()
        .key("value")
        .gap(4.0)
        .items_end()
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(text(percent).key("percent").font(font::SMALL).color(theme.muted))
                .child(text(said).key("amount").font(font::UI_MEDIUM).color(theme.text)),
        )
        .child(bar);
    row_.child(value)
}

/// The four kinds of tokens. They are always counted in tokens, because no agent says what each kind cost.
fn parts(total: &Sum, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let whole = total.tokens() as f64;
    let kinds = [
        ("input", texts.tokens_input, texts.tokens_input_detail, total.input),
        ("cache-read", texts.tokens_cache_read, texts.tokens_cache_read_detail, total.cache_read),
        ("cache-write", texts.tokens_cache_write, texts.tokens_cache_write_detail, total.cache_write),
        ("output", texts.tokens_output, texts.tokens_output_detail, total.output),
    ];
    let rows = kinds.into_iter().map(|(key, name, detail, tokens)| {
        let row_ = line(look, name, Some(detail)).key(key);
        share(look, row_, count(tokens, texts), Some(tokens as f64), whole)
    });
    rows.collect()
}

/// A cause of use as the page names it.
#[derive(Clone, PartialEq, Eq, Hash)]
enum By {
    Account(String),
    /// By its name, because the same model is called differently in and outside Crucible.
    Model(String, String),
    /// How hard the model was asked to think, whichever it was.
    Effort(Option<String>),
    Project(Option<ProjectId>),
    /// Where somebody worked without a project.
    Folder(String),
    Thread(ThreadId),
    /// Its thread is deleted, so nobody knows more about it.
    Gone,
    /// It ran without Crucible, and nobody knows more about it.
    Elsewhere,
}

/// How wide a group has to be for the choice of the cause to stand beside its name.
const BESIDE: f32 = 520.0;

/// The efforts the agents know, from the least. Another one has a name but no place among them.
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

fn causes(app: &App, turns: &[Used], total: &Sum, look: &Look, room: f32) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let (measure, cause) = (app.measure(), app.spending.cause);
    let names = [texts.agent, texts.model, texts.effort, texts.project, texts.thread];
    let choice = SegmentedControl::new(&names, Some(cause as usize))
        .key("cause")
        .label(texts.usage_by)
        .fit()
        .look(theme.segmented())
        .on_pick(|app: &mut App, at, _| app.spending.cause = Cause::ALL[at])
        .build(&theme.kit);
    // A turn from before its model and effort were kept counts towards what its thread has now.
    let old = turns.iter().any(|it| matches!(it.place, Place::Here(it) if it.using.is_none()));
    let detail = match cause {
        Cause::Model if old => Some(texts.usage_by_model_detail),
        Cause::Effort if old => Some(texts.usage_by_effort_detail),
        _ => None,
    };
    // Five choices and what they are do not fit beside each other in a narrow window.
    let by = if room < BESIDE {
        let name = line(look, texts.usage_by, detail).key("about").min_h(0.0).px(0.0).py(0.0);
        col().key("by").w_full().px(14.0).py(10.0).gap(8.0).child(name).child(choice)
    } else {
        line(look, texts.usage_by, detail).key("by").child(choice)
    };
    let account = |id: &str| app.accounts.iter().find(|it| it.id == id);
    let key = |used: &Used| {
        let turn = match used.place {
            Place::Here(turn) => turn,
            Place::Elsewhere(it) => {
                return match cause {
                    Cause::Agent => By::Account(it.account.clone()),
                    Cause::Model => {
                        let name = model_name(account(&it.account), Some(&it.model), texts);
                        By::Model(it.account.clone(), name)
                    }
                    Cause::Effort if it.effort.is_some() => By::Effort(it.effort.clone()),
                    Cause::Project => match &it.folder {
                        Some(folder) => project_at(app, folder)
                            .map_or_else(|| By::Folder(folder.clone()), |it| By::Project(Some(it))),
                        None => By::Elsewhere,
                    },
                    Cause::Effort | Cause::Thread => By::Elsewhere,
                };
            }
        };
        let Some(thread) = app.state.threads.get(&turn.thread) else { return By::Gone };
        match cause {
            Cause::Agent => By::Account(thread.account.clone()),
            Cause::Model => {
                let model = turn.using.as_ref().map_or(&thread.model, |it| &it.model);
                let name = model_name(account(&thread.account), model.as_deref(), texts);
                By::Model(thread.account.clone(), name)
            }
            Cause::Effort => By::Effort(turn.using.as_ref().map_or(&thread.effort, |it| &it.effort).clone()),
            Cause::Project => By::Project(thread.project),
            Cause::Thread => By::Thread(thread.id),
        }
    };
    let all = caused(turns, measure, key);
    let whole = total.amount(measure);
    let (named, rest) = all.split_at(all.len().min(NAMED));
    let about = |sum: &Sum| format!("{} · {}", (texts.turns)(sum.turns), sum.also(measure, texts));
    let rows = named.iter().enumerate().map(|(at, (by, sum))| {
        let (picture, name) = named_cause(app, by, look);
        let row_ = led(picture, line(look, &name, Some(&about(sum)))).key(format!("cause-{at}")).pr(14.0);
        // Read out with what it caused, as the row shows it.
        let said = format!("{name}, {}, {}", about(sum), sum.said(measure, texts));
        let row_ = match by {
            By::Thread(thread) => {
                let thread = *thread;
                pressed(row_, &said, look).on_press(move |app: &mut App| {
                    app.page = None;
                    app.go_to(thread);
                })
            }
            By::Project(Some(project)) => {
                let project = *project;
                pressed(row_, &said, look)
                    .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_project(project, tx))
            }
            _ => row_,
        };
        share(look, row_, sum.said(measure, texts), sum.known(measure), whole)
    });
    let rest = (!rest.is_empty()).then(|| {
        let sum = rest.iter().fold(Sum::default(), |all, (_, it)| Sum {
            turns: all.turns + it.turns,
            input: all.input + it.input,
            output: all.output + it.output,
            cache_read: all.cache_read + it.cache_read,
            cache_write: all.cache_write + it.cache_write,
            cost: all.cost + it.cost,
            unpriced: all.unpriced + it.unpriced,
            priced: all.priced || it.priced,
        });
        let name = (texts.others)(rest.len());
        let picture = el().key("none").size(18.0, 18.0);
        let row_ = led(picture, line(look, &name, Some(&about(&sum)))).key("rest").pr(14.0);
        share(look, row_, sum.said(measure, texts), sum.known(measure), whole)
    });
    std::iter::once(by).chain(rows).chain(rest).collect()
}

/// Leads to what it names.
fn pressed(row_: El, said: &str, look: &Look) -> El {
    row_.cursor(Cursor::Pointer).role("button").label(said).focusable(true).hover(look.theme.raised)
}

/// The project somebody worked in, the innermost if there are several.
fn project_at(app: &App, folder: &str) -> Option<ProjectId> {
    let around = app.state.projects.values().filter(|it| Path::new(folder).starts_with(&it.root));
    around.max_by_key(|it| it.root.len()).map(|it| it.id)
}

/// What a model is called. Claude Code's own records name it like `claude-opus-5-5-20261001`.
fn model_name(account: Option<&Account>, model: Option<&str>, texts: &Texts) -> String {
    let Some(model) = model else { return texts.usual_model.to_owned() };
    if let Some(known) = account.and_then(|it| it.models.iter().find(|it| it.id == model)) {
        return known.name.clone();
    }
    let Some(name) = model.split('[').next().and_then(|it| it.strip_prefix("claude-")) else {
        return model.to_owned();
    };
    let (mut words, mut version) = (Vec::new(), Vec::new());
    for part in name.split('-') {
        match part.parse::<u32>() {
            // A date.
            Ok(number) if number > 9_999 => {}
            Ok(_) => version.push(part),
            Err(_) => {
                let (first, rest) = part.split_at(part.len().min(1));
                words.push(format!("{}{rest}", first.to_uppercase()));
            }
        }
    }
    words.extend((!version.is_empty()).then(|| version.join(".")));
    words.join(" ")
}

/// The sign and the name of a cause.
fn named_cause(app: &App, by: &By, look: &Look) -> (El, String) {
    let texts = look.texts;
    let none = || el().key("none").size(18.0, 18.0);
    let account = |id: &str| app.accounts.iter().find(|it| it.id == id);
    let provider = |id: &str| account(id).map_or(id, |it| it.provider.as_str()).to_owned();
    let project = |id: Option<ProjectId>| id.and_then(|it| app.state.projects.get(&it));
    match by {
        By::Account(id) => {
            let name = account(id).map_or(id.as_str(), |it| it.name.as_str());
            (emblem::agent_tile(&provider(id), look, 24.0), name.to_owned())
        }
        By::Model(id, name) => (emblem::agent_tile(&provider(id), look, 24.0), name.clone()),
        By::Effort(effort) => {
            let level = EFFORTS.iter().position(|it| Some(*it) == effort.as_deref()).map_or(0, |it| it + 1);
            let sign = picker::strength(level, EFFORTS.len(), look).key("effort");
            (sign, picker::effort_name(effort.as_deref(), texts))
        }
        By::Project(id) => match project(*id) {
            Some(project) => (emblem(app, project, look, 18.0), project.name.clone()),
            None => (none(), texts.without_project.to_owned()),
        },
        By::Thread(id) => {
            let thread = app.state.threads.get(id);
            let title = thread.map(|it| it.title.as_str()).filter(|it| !it.is_empty());
            let picture = match project(thread.and_then(|it| it.project)) {
                Some(project) => emblem(app, project, look, 18.0),
                None => none(),
            };
            (picture, title.unwrap_or(texts.new_thread).to_owned())
        }
        By::Folder(folder) => {
            let name = folder.rsplit(['/', '\\']).find(|it| !it.is_empty()).unwrap_or(folder);
            let sign = icon(&icons::FOLDER, size::ICON).color(look.theme.muted).a11y_hidden();
            (row().key("folder").size(18.0, 18.0).center().child(sign), name.to_owned())
        }
        By::Gone => (none(), texts.deleted_threads.to_owned()),
        By::Elsewhere => (none(), texts.elsewhere.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use crucible_kit::{ENGLISH, GERMAN};

    use super::*;

    fn turn(thread: ThreadId, at: Time, tokens: u64, cost: Option<f64>) -> SpentTurn {
        let limits = Vec::new();
        SpentTurn {
            using: None,
            thread,
            at,
            input: tokens,
            output: 0,
            cache_read: 0,
            cache_write: 0,
            cost,
            limits,
        }
    }

    #[test]
    fn a_window_used_faster_than_it_lasts_is_said_to_run_out_and_nothing_is_guessed() {
        let limit = |window: &str, used: Option<f64>, resets: Option<Time>| Limit {
            window: window.into(),
            lasts: None,
            used,
            resets,
            warned: false,
            reached: false,
        };
        let now = 100 * HOUR;
        // Half of five hours is gone and 60 % is used: that is too fast. 40 % is not.
        assert!(too_fast(&limit("five_hour", Some(0.6), Some(now + 5 * HOUR / 2)), now));
        assert!(!too_fast(&limit("five_hour", Some(0.4), Some(now + 5 * HOUR / 2)), now));
        // Right after it began, a few requests say nothing about the pace.
        assert!(!too_fast(&limit("five_hour", Some(0.05), Some(now + 5 * HOUR - 60_000)), now));
        // Without the part used, the time it starts over or a known length, no pace is made up.
        assert!(!too_fast(&limit("five_hour", None, Some(now + HOUR)), now));
        assert!(!too_fast(&limit("five_hour", Some(0.9), None), now));
        assert!(!too_fast(&limit("monthly", Some(0.9), Some(now + HOUR)), now));
        assert!(too_fast(&limit("seven_day_opus", Some(0.9), Some(now + 3 * 24 * HOUR)), now));

        // Codex says how long a window lasts, whatever it is called.
        let day = Limit { lasts: Some(24 * HOUR), ..limit("1440_minutes", Some(0.9), Some(now + 12 * HOUR)) };
        assert!(too_fast(&day, now));

        assert_eq!(named(&limit("seven_day_opus", None, None), &GERMAN), "Woche, Opus");
        assert_eq!(named(&limit("five_hour", None, None), &ENGLISH), "5 hours");
        assert_eq!(named(&day, &GERMAN), "1 Tag");
        let model = Limit { lasts: Some(3 * HOUR), ..limit("180_minutes_gpt-6", None, None) };
        assert_eq!(named(&model, &ENGLISH), "3 hours, Gpt-6");
        assert_eq!(named(&limit("monthly", None, None), &ENGLISH), "monthly");

        assert_eq!(from_now(30_000, &GERMAN), "in 1 Minute");
        assert_eq!(from_now(45 * 60_000, &ENGLISH), "in 45 minutes");
        assert_eq!(from_now(150 * 60_000, &ENGLISH), "in 3 hours");
        assert_eq!(from_now(3 * 24 * HOUR, &GERMAN), "in 3 Tagen");
    }

    #[test]
    fn money_and_tokens_are_written_as_the_language_does() {
        assert_eq!(money(39.214, &ENGLISH), "$39.21");
        assert_eq!(money(39.216, &GERMAN), "39,22 $");
        assert_eq!(money(1234.5, &ENGLISH), "$1,234.50");
        assert_eq!(money(1234.5, &GERMAN), "1.234,50 $");
        assert_eq!(money(0.0, &ENGLISH), "$0.00");
        assert_eq!(money(0.004, &ENGLISH), "< $0.01");
        assert_eq!(count(950, &ENGLISH), "950");
        assert_eq!(count(12_440, &ENGLISH), "12k");
        assert_eq!(count(1_240, &GERMAN), "1,2 Tsd.");
        assert_eq!(count(1_250_000, &ENGLISH), "1.3M");
        assert_eq!(count(2_300_000_000, &GERMAN), "2,3 Mrd.");
    }

    #[test]
    fn models_have_the_same_name_wherever_they_ran() {
        let name = |it: &str| model_name(None, Some(it), &ENGLISH);
        assert_eq!(name("claude-opus-4-5-20251101"), "Opus 4.5");
        assert_eq!(name("claude-fable-5-2[1m]"), "Fable 5.2");
        assert_eq!(name("gpt-6.2-sol"), "gpt-6.2-sol");
        assert_eq!(model_name(None, None, &ENGLISH), ENGLISH.usual_model);
    }

    #[test]
    fn turns_are_summed_by_time_and_by_cause() {
        let (one, other) = (ThreadId::new(), ThreadId::new());
        let now = 100 * DAY;
        let turns = [
            turn(one, now - 8 * DAY, 1_000, Some(9.0)),
            turn(one, now - 2 * DAY - HOUR, 100, Some(1.0)),
            turn(other, now - 2 * DAY - 2 * HOUR, 50, None),
            turn(other, now - HOUR / 2, 400, Some(0.5)),
        ];
        let within = |period| within(turns.iter().map(Used::from), now, period);
        let week = within(Period::Week);
        assert_eq!(week.len(), 3, "the oldest is before the week");
        let total = Sum::of(&week);
        assert_eq!((total.turns, total.tokens(), total.cost, total.unpriced), (3, 550, 1.5, 1));

        // The latest bar is the last one.
        let days = bars(&week, now, Period::Week);
        let tokens: Vec<_> = days.iter().map(Sum::tokens).collect();
        assert_eq!(tokens, [0, 0, 0, 0, 150, 0, 400]);
        let hours = bars(&within(Period::Day), now, Period::Day);
        assert_eq!(hours.len(), 24);
        assert_eq!(hours.iter().map(|it| it.turns).sum::<usize>(), 1);
        assert_eq!(hours[23].tokens(), 400);

        // The largest first, by what is counted.
        let thread = |it: &Used| if let Place::Here(it) = it.place { it.thread } else { panic!() };
        let by_cost = caused(&week, Measure::Cost, thread);
        assert_eq!(by_cost.iter().map(|it| it.0).collect::<Vec<_>>(), [one, other]);
        let by_tokens = caused(&week, Measure::Tokens, thread);
        assert_eq!(by_tokens.iter().map(|it| it.0).collect::<Vec<_>>(), [other, one]);
        assert_eq!(by_tokens[0].1.unpriced, 1);
    }
}
