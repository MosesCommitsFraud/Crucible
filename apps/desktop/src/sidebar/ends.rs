//! Tells that a limit of a subscription runs out soon, until it starts over or the user puts that away.

use crucible_kit::{Look, clock};
use crucible_proto::{Limit, Time};
use crucible_theme::{font, icons};
use rune::{El, col, text};
use serde::{Deserialize, Serialize};

use super::row::aside;
use super::{SAID, Tone, asks, told};
use crate::app::App;
use crate::settings::Page;
use crate::usage::{DAY, limits, provider_name, span};

/// With so many percent left it is told, as the card with the details colours it then.
const LITTLE: f64 = 20.0;

/// A window of an account that the user does not want to hear of until it starts over.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Quiet {
    account: String,
    window: String,
    until: Time,
}

/// The window with the least left.
struct Ending {
    account: String,
    /// What it is of: the provider, or the account where there are several of one.
    of: String,
    limit: Limit,
    left: f64,
}

impl App {
    fn ending(&self, look: &Look) -> Option<Ending> {
        let now = (self.clock)();
        let quiet = |account: &str, limit: &Limit| {
            let mut all = self.list.quiet_limits.iter();
            all.any(|it| now < it.until && it.account == account && it.window == limit.window)
        };
        let reported = self.reported_here();
        let usable = |id: &str| self.accounts.iter().any(|it| it.id == id && !it.missing);
        let all = reported.iter().filter(|it| usable(it.account)).flat_map(|of| {
            of.limits.iter().filter(|it| it.used.is_some() || it.reached).map(move |limit| (of, limit))
        });
        let low = all.map(|(of, limit)| (of, limit, limits::left(limit, now)));
        let low = low.filter(|(of, limit, left)| *left <= LITTLE && !quiet(of.account, limit));
        let (of, limit, left) = low.min_by(|a, b| a.2.total_cmp(&b.2))?;
        let alone = reported.iter().filter(|it| it.provider == of.provider).count() < 2;
        let name = if alone { provider_name(of.provider, look) } else { of.name.to_owned() };
        Some(Ending { account: of.account.to_owned(), of: name, limit: limit.clone(), left })
    }

    fn quiet_limit(&mut self, account: &str, limit: &Limit) {
        let now = (self.clock)();
        let same = |it: &Quiet| it.account == account && it.window == limit.window;
        self.list.quiet_limits.retain(|it| now < it.until && !same(it));
        let until = limit.resets.filter(|it| *it > now).unwrap_or(now + DAY);
        let quiet = Quiet { account: account.to_owned(), window: limit.window.clone(), until };
        self.list.quiet_limits.push(quiet);
    }
}

/// The account that [`warning`] speaks of.
pub fn warned(app: &App, look: &Look) -> Option<String> {
    app.ending(look).map(|it| it.account)
}

pub fn warning(app: &App, look: &Look) -> Option<El> {
    let (t, texts, now) = (&look.theme.t, look.texts, (app.clock)());
    let Ending { account, of, limit, left } = app.ending(look)?;
    let used = app.settings.shows_used;
    let shown = limits::shown(left, used);
    let words = if used { texts.percent_used } else { texts.percent_left };
    let again = limit.resets.filter(|it| *it > now).map(|it| span(it - now, texts));
    let name = format!("{of} · {}", limits::named(&limit, texts));
    let words = words.replacen("{}", &shown.to_string(), 1);
    let mut said = vec![format!("{name}: {words}")];
    said.extend(limit.resets.zip(again.as_ref()).map(|(at, after)| {
        texts.limit_again_at.replacen("{in}", after, 1).replacen("{at}", &clock(texts, at, now), 1)
    }));
    let below = again.into_iter().fold(words, |all, it| format!("{all} · {it}"));
    let line = |it: String, font, ink| text(it).font(font).color(ink).truncate().a11y_hidden();
    let lines = col()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .child(line(name, SAID, t.sidebar_foreground).key("of"))
        .child(line(below, font::SMALL, t.sidebar_muted).key("left"));
    let hide = aside(&icons::X, texts.quiet_until_reset).sign_size(12.0);
    let hide = hide.build(look, move |app: &mut App| app.quiet_limit(&account, &limit));
    let row = asks(told(&icons::ALERT_TRIANGLE, lines, Tone::Warning, look), look).hover_group();
    let row = row.child(hide.key("aside").mr(-4.0).group_opacity(0.0, 1.0));
    let row = row.key("limit").label(said.join(". ")).help(said.join("\n"));
    Some(row.on_press(|app: &mut App| app.show_page(Page::Usage)))
}
