//! The limits of every subscription at the bottom of the sidebar: one mark for each with its tightest window, and
//! every window in a popover. Only what the agents' own programs said is shown; nothing is guessed or fetched.

use crucible_kit::{Look, meter};
use crucible_proto::{Limit, Time};
use crucible_theme::{font, size};
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text};
use rune_kit::{Placement, Popover, SegmentedControl};

use crate::app::App;

/// How often accounts that tell their limits only when asked are asked again.
pub const AGAIN: Time = 10 * 60_000;
use crate::emblem;
use crate::settings::Page;
use crate::usage::{self, from_now};

/// How many subscriptions get a mark of their own before the rest is counted.
const MARKS: usize = 2;
const WIDTH: f32 = 300.0;

/// What an account said last about its limits.
pub struct Reported<'a> {
    pub account: &'a str,
    pub name: &'a str,
    pub provider: &'a str,
    pub at: Time,
    pub limits: &'a [Limit],
}

impl App {
    /// Asks again now and then, while an account tells its limits only when asked.
    pub fn recall_limits(&mut self, now: Time) {
        let asks = self.accounts.iter().any(|it| it.limits_at.is_some() && !it.missing);
        if !asks || self.limits_asked.is_some_and(|it| now.saturating_sub(it) < AGAIN) {
            return;
        }
        // The first time is at the start, when the accounts are looked at anyway.
        if self.limits_asked.replace(now).is_none() {
            return;
        }
        if let Some(link) = &self.link {
            link.accounts(crucible_proto::Call::CheckLimits);
        }
    }

    /// What each account said last about its limits, in a turn or when its program was looked at. The one closest
    /// to a limit comes first.
    pub fn reported(&self) -> Vec<Reported<'_>> {
        let mut last: Vec<(&str, Time, &[Limit])> = Vec::new();
        let turns = self.spending.known.iter().flat_map(|it| &it.1).filter(|it| !it.limits.is_empty());
        let from_turns = turns.filter_map(|turn| {
            let account = self.state.threads.get(&turn.thread)?.account.as_str();
            Some((account, turn.at, turn.limits.as_slice()))
        });
        let from_accounts = self
            .accounts
            .iter()
            .filter(|it| !it.limits.is_empty())
            .filter_map(|it| Some((it.id.as_str(), it.limits_at?, it.limits.as_slice())));
        for (account, at, limits) in from_turns.chain(from_accounts) {
            match last.iter_mut().find(|it| it.0 == account) {
                Some(known) if known.1 <= at => *known = (account, at, limits),
                Some(_) => {}
                None => last.push((account, at, limits)),
            }
        }
        let now = (self.clock)();
        let mut reported: Vec<Reported> = last
            .into_iter()
            .map(|(account, at, limits)| {
                let found = self.accounts.iter().find(|it| it.id == account);
                Reported {
                    account,
                    name: found.map_or(account, |it| it.name.as_str()),
                    provider: found.map_or("", |it| it.provider.as_str()),
                    at,
                    limits,
                }
            })
            .collect();
        let closeness = |it: &Reported| tightest(it.limits, now).map_or(-1.0, used);
        reported.sort_by(|a, b| closeness(b).total_cmp(&closeness(a)));
        reported
    }
}

impl App {
    /// The window of an account that is closest to its limit, as last said, if any has not started over since.
    pub fn tightest(&self, account: &str) -> Option<Limit> {
        let reported = self.reported();
        let found = reported.iter().find(|it| it.account == account)?;
        tightest(found.limits, (self.clock)()).cloned()
    }

    /// Whether an account cannot work until a window of it starts over.
    pub fn used_up(&self, account: &str) -> bool {
        self.tightest(account).is_some_and(|it| it.reached || it.used.is_some_and(|it| it >= 1.0))
    }
}

/// How much of a window is used, with one used up counting as all of it.
pub fn used(limit: &Limit) -> f64 {
    if limit.reached { 1.0 } else { limit.used.unwrap_or(0.0) }
}

/// The window that is closest to its limit, of those that have not started over since they were reported.
pub fn tightest(limits: &[Limit], now: Time) -> Option<&Limit> {
    let current = limits.iter().filter(|it| it.resets.is_none_or(|it| it > now));
    current.filter(|it| it.used.is_some() || it.reached).max_by(|a, b| used(a).total_cmp(&used(b)))
}

/// When something was said, in words.
fn ago(at: Time, now: Time, look: &Look) -> String {
    let texts = look.texts;
    let minutes = now.saturating_sub(at) / 60_000;
    match minutes {
        0 => texts.just_now.to_owned(),
        1..60 => (texts.minutes_ago)(minutes as usize),
        60..2880 => (texts.hours_ago)((minutes as usize + 30) / 60),
        _ => (texts.days_ago)((minutes as usize + 720) / 1440),
    }
}

/// The line at the bottom of the sidebar, if any subscription said its limits. The popover lies above it.
pub fn footer(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let reported = app.reported();
    if reported.is_empty() {
        return None;
    }
    let (theme, texts) = (&look.theme, look.texts);
    let now = (app.clock)();
    let left = app.settings.limits_left;
    let mut said = Vec::new();
    let marks = reported.iter().take(MARKS).map(|it| {
        let tightest = tightest(it.limits, now);
        let value = match tightest {
            Some(limit) => {
                let percent = usage::percent(used(limit), left);
                said.push(format!("{} {percent}", it.name));
                let color = usage::color(limit, now, look);
                row()
                    .key("value")
                    .gap(5.0)
                    .center_y()
                    .child(el().key("share").w(24.0).child(meter(
                        look,
                        usage::fill(used(limit), left),
                        color,
                    )))
                    .child(text(percent).key("percent").font(font::SMALL).color(theme.frame_text))
            }
            None => {
                said.push(format!("{} –", it.name));
                row().key("value").child(text("–").key("percent").font(font::SMALL).color(theme.frame_muted))
            }
        };
        row()
            .key(format!("mark-{}", it.account))
            .gap(5.0)
            .center_y()
            .child(emblem::agent_tile(it.provider, look, 14.0).a11y_hidden())
            .child(value)
    });
    let marks: Vec<El> = marks.collect();
    let more = reported.len().saturating_sub(MARKS);
    let more =
        (more > 0).then(|| text(format!("+{more}")).key("more").font(font::SMALL).color(theme.frame_muted));
    let label = format!("{}: {}", texts.limits_of_subscriptions, said.join(", "));
    let trigger = row()
        .key("limits-line")
        .w_full()
        .h(size::ROW)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .hover(theme.frame_hover)
        .focusable(true)
        .role("button")
        .label(&label)
        .help(texts.limits_of_subscriptions)
        .children(marks)
        .children(more)
        .child(spacer())
        .on_press(|app: &mut App| app.spending.limits_open = !app.spending.limits_open);
    Some(popover(app, &reported, trigger, Placement::TopStart, look, layer))
}

/// The same in the narrow rail, while the list beside it is folded away: a short bar for each subscription.
pub fn rail(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let reported = app.reported();
    if reported.is_empty() {
        return None;
    }
    let (theme, texts) = (&look.theme, look.texts);
    let now = (app.clock)();
    let left = app.settings.limits_left;
    let mut said = Vec::new();
    let bars = reported.iter().take(MARKS).map(|it| {
        let tightest = tightest(it.limits, now);
        let (share, color) = match tightest {
            Some(limit) => {
                said.push(format!("{} {}", it.name, usage::percent(used(limit), left)));
                (usage::fill(used(limit), left), usage::color(limit, now, look))
            }
            None => {
                said.push(format!("{} –", it.name));
                (0.0, theme.frame_muted)
            }
        };
        el().key(format!("bar-{}", it.account)).w(24.0).child(meter(look, share, color))
    });
    let open = app.spending.limits_open;
    let trigger = col()
        .key("limits-rail")
        .w(size::RAIL_BUTTON)
        .py(8.0)
        .gap(5.0)
        .items_center()
        .radius(size::RAIL_RADIUS)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("button")
        .help(texts.limits_of_subscriptions)
        .children(bars.collect::<Vec<_>>())
        .on_press(|app: &mut App| app.spending.limits_open = !app.spending.limits_open);
    let trigger = trigger.label(format!("{}: {}", texts.limits_of_subscriptions, said.join(", ")));
    let trigger =
        if open { trigger.fill(theme.frame_selected) } else { trigger.hover_fill(theme.frame_hover) };
    Some(popover(app, &reported, trigger, Placement::RightEnd, look, layer))
}

/// Every window of every subscription, opened from either place.
fn popover(
    app: &App,
    reported: &[Reported],
    trigger: El,
    placement: Placement,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let mut popover = Popover::new("limits")
        .trigger(trigger)
        .label(look.texts.limits_of_subscriptions)
        .open(app.spending.limits_open)
        .on_close(|app: &mut App| app.spending.limits_open = false)
        .close_on_escape(true)
        .placement(placement)
        .boundary(crate::view::BELOW_BAR)
        .width(WIDTH);
    if app.spending.limits_open {
        popover = popover.child(content(app, reported, (app.clock)(), look));
    }
    popover.build(&look.theme.kit, layer)
}

fn content(app: &App, reported: &[Reported], now: Time, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let left = app.settings.limits_left;
    let accounts = reported.iter().map(|it| {
        let heading = row()
            .key("heading")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(emblem::agent_tile(it.provider, look, 16.0).a11y_hidden())
            .child(
                text(it.name.to_owned())
                    .key("name")
                    .font(font::UI_MEDIUM)
                    .color(theme.text)
                    .truncate()
                    .shrink(),
            )
            .child(spacer())
            .child(
                text(texts.limits_as_of.replace("{}", &ago(it.at, now, look)))
                    .key("as-of")
                    .font(font::SMALL)
                    .color(theme.muted),
            );
        let windows = it.limits.iter().map(|limit| window(limit, now, left, look).key(limit.window.clone()));
        let old = tightest(it.limits, now)
            .is_none()
            .then(|| text(texts.limits_old_all).key("old").font(font::SMALL).color(theme.muted).wrap());
        col()
            .key(format!("account-{}", it.account))
            .w_full()
            .gap(8.0)
            .child(heading)
            .children(windows)
            .children(old)
    });
    let choice = SegmentedControl::new(&[texts.limits_used, texts.limits_left], Some(usize::from(left)))
        .key("used-or-left")
        .label(texts.limits_of_subscriptions)
        .fit()
        .look(theme.segmented())
        .on_pick(|app: &mut App, choice, _| app.settings.limits_left = choice == 1)
        .build(&theme.kit);
    let all = row()
        .key("open-usage")
        .w_full()
        .h(size::ROW)
        .px(6.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .cursor(Cursor::Pointer)
        .hover(theme.pointed)
        .focusable(true)
        .role("button")
        .label(texts.open_usage)
        .child(text(texts.open_usage).font(font::UI).color(theme.text).truncate().shrink())
        .on_press(|app: &mut App| {
            app.spending.limits_open = false;
            app.show_page(Page::Usage);
        });
    col()
        .key("limits-content")
        .w_full()
        .max_h(480.0)
        .min_h(0.0)
        .shrink()
        .scroll(ScrollSpec::default())
        .gap(14.0)
        .children(accounts)
        .child(row().key("controls").w_full().child(choice))
        .child(all)
}

/// One window in the popover: its name, the meter, and when it starts over.
fn window(limit: &Limit, now: Time, left: bool, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let over = limit.resets.is_some_and(|it| it <= now);
    let name = usage::named(limit, texts);
    let value = limit.used.filter(|_| !over).map(|it| usage::percent(it, left));
    let value = value.unwrap_or_else(|| "–".to_owned());
    let again = limit
        .resets
        .filter(|_| !over)
        .map(|it| texts.limit_starts_over.replace("{}", &from_now(it - now, texts)));
    let detail = if over {
        Some(texts.limit_old.to_owned())
    } else if limit.reached {
        Some(texts.limit_used_up.to_owned())
    } else {
        let fast = usage::too_fast(limit, now).then(|| texts.limit_pace.to_owned());
        let said: Vec<String> = again.into_iter().chain(fast).collect();
        (!said.is_empty()).then(|| said.join(". "))
    };
    let share = limit.used.filter(|_| !over).map_or(0.0, |it| usage::fill(it, left));
    let top = row()
        .key("top")
        .w_full()
        .gap(8.0)
        .child(text(name).key("name").font(font::UI).color(theme.text).truncate().shrink())
        .child(spacer())
        .child(text(value).key("percent").font(font::UI_MEDIUM).color(theme.text));
    col()
        .w_full()
        .gap(4.0)
        .child(top)
        .child(meter(look, share, usage::color(limit, now, look)).key("meter"))
        .children(detail.map(|it| text(it).key("detail").font(font::SMALL).color(theme.muted).wrap()))
}
