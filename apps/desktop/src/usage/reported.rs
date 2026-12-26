//! The limits of every subscription, as far as the agents' own programs said them. Nothing is guessed or fetched.

use crucible_proto::{Limit, ResetCredits, Time};
use rune::Color;

use super::Computer;
use crate::agents::coloring::color;
use crate::app::App;

/// How often accounts that tell their limits only when asked are asked again.
pub const AGAIN: Time = 10 * 60_000;

/// What an account said last about its limits.
pub struct Reported<'a> {
    /// The address of its computer if it is not this one.
    pub home: Option<&'a str>,
    pub account: &'a str,
    pub name: &'a str,
    pub provider: &'a str,
    /// What its subscription is called.
    pub plan: Option<&'a str>,
    /// What the user gave the account to tell it from others.
    pub color: Option<Color>,
    pub limits: Vec<Limit>,
    pub resets: Option<ResetCredits>,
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

    /// What each account said last about its limits, in a turn or when its program was looked at. A turn may not name
    /// every window. The account closest to a limit comes first.
    pub fn reported(&self) -> Vec<Reported<'_>> {
        let now = (self.clock)();
        let mut reported: Vec<_> = self.shown_places().flat_map(|it| self.reported_by(&it)).collect();
        let closeness = |it: &Reported| tightest(&it.limits, now).map_or(-1.0, used);
        reported.sort_by(|a, b| closeness(b).total_cmp(&closeness(a)));
        reported
    }

    /// What the accounts of the computer the window works with say.
    pub fn reported_here(&self) -> Vec<Reported<'_>> {
        self.places().next().map(|it| self.reported_by(&it)).unwrap_or_default()
    }

    fn reported_by<'a>(&'a self, place: &Computer<'a>) -> Vec<Reported<'a>> {
        let Computer { address: home, accounts, counted, .. } = *place;
        let mut last: Vec<(&str, Time, &[Limit])> = Vec::new();
        let turns = counted.and_then(|it| it.known.as_ref()).into_iter().flat_map(|it| &it.1);
        let turns = turns.filter(|it| !it.limits.is_empty());
        let from_turns = turns.filter_map(|turn| {
            let account = self.state.threads.get(&turn.thread)?.account.as_str();
            Some((account, turn.at, turn.limits.as_slice()))
        });
        let from_accounts = accounts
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
        let of = |(account, _, limits): (&'a str, Time, &'a [Limit])| {
            let found = accounts.iter().find(|it| it.id == account);
            let name = found.map_or(account, |it| it.name.as_str());
            let asked = found.into_iter().flat_map(|it| &it.limits);
            let more = asked.filter(|it| limits.iter().all(|known: &Limit| known.window != it.window));
            let limits = limits.iter().chain(more).cloned().collect();
            let (provider, color) = (found.map_or("", |it| it.provider.as_str()), found.and_then(color));
            let resets = found.and_then(|it| it.resets);
            let plan = found.and_then(|it| it.plan.as_deref());
            Reported { home, account, name, provider, plan, color, limits, resets }
        };
        last.into_iter().map(of).collect()
    }
}

impl App {
    /// The window of an account that is closest to its limit, as last said, if any has not started over since.
    pub fn tightest(&self, account: &str) -> Option<Limit> {
        tightest(&self.limits_of(account), (self.clock)()).cloned()
    }

    /// All windows of an account that have not started over since they were reported. It is one of the computer that
    /// what is in front of the user belongs to, as the same account may be on several.
    pub fn limits_of(&self, account: &str) -> Vec<Limit> {
        // The settings are about this computer.
        let there = self.elsewhere().filter(|_| self.page.is_none());
        self.limits_at(there.map(|it| &*it.address), account)
    }

    /// The same for an account of any computer.
    pub fn limits_at(&self, home: Option<&str>, account: &str) -> Vec<Limit> {
        let Some(here) = self.places().find(|it| it.address == home) else { return Vec::new() };
        let now = (self.clock)();
        let found = self.reported_by(&here).into_iter().find(|it| it.account == account);
        let limits = found.map_or(Vec::new(), |it| it.limits).into_iter();
        limits.filter(|it| it.resets.is_none_or(|it| it > now)).collect()
    }

    /// Whether an account cannot work until a window of it starts over.
    pub fn used_up(&self, account: &str) -> bool {
        is_used_up(self.tightest(account))
    }

    pub fn used_up_at(&self, home: Option<&str>, account: &str) -> bool {
        is_used_up(tightest(&self.limits_at(home, account), (self.clock)()).cloned())
    }
}

fn is_used_up(tightest: Option<Limit>) -> bool {
    tightest.is_some_and(|it| used(&it) >= 1.0)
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
