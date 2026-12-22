//! Servers that say what is left of quotas: a card for each on the page of the limits, and why one says nothing.

use crucible_kit::{Look, Texts, Tone, alert};
use crucible_proto::{QuotaSource, QuotaWindow, Time};
use crucible_theme::{font, icons, size};
use rune::{El, col, row, text};

use super::figures::{span, whole_percent};
use super::limits::shown;
use crate::app::App;

/// The name the user gave it, else its server.
pub fn named(source: &QuotaSource) -> &str {
    if source.label.is_empty() { server(&source.url) } else { &source.label }
}

fn server(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |it| it.1);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// Every source of the computers the page shows, with the name it has among several of them.
fn all<'a>(app: &'a App, texts: &Texts) -> Vec<(String, &'a QuotaSource)> {
    let places: Vec<_> = app.shown_places().collect();
    let several = places.len() > 1;
    let of = |place: &super::Computer<'a>| {
        let sources = place.counted.into_iter().flat_map(|it| &it.quotas);
        let name = place.name(texts).to_owned();
        let sources = sources.map(move |it| {
            let known = named(it);
            (if several { format!("{name} · {known}") } else { known.to_owned() }, it)
        });
        sources.collect::<Vec<_>>()
    };
    places.iter().flat_map(of).collect()
}

/// A card for each that said something.
pub fn cards(app: &App, look: &Look) -> Vec<El> {
    let now = (app.clock)();
    let (t, taken) = (&look.theme.t, app.settings.shows_used);
    let title = |it: &str| text(it.to_owned()).font(font::UI_MEDIUM).color(t.foreground).truncate();
    let sources = all(app, look.texts).into_iter().enumerate();
    let sources = sources.filter_map(|(at, (name, source))| {
        let accounts = source.read.as_ref().map(|it| &it.accounts).filter(|it| !it.is_empty())?;
        let accounts = accounts.iter().enumerate().map(|(at, account)| {
            let windows = account.windows.iter().enumerate();
            let windows = windows.map(|(at, it)| line(it, now, taken, look).key(format!("window-{at}")));
            col()
                .key(format!("account-{at}"))
                .w_full()
                .gap(4.0)
                .child(title(&account.name))
                .children(windows.collect::<Vec<_>>())
        });
        Some(
            col()
                .key(format!("quota-{at}"))
                .w_full()
                // A border takes room of its own in the reference.
                .padding(17.0)
                .gap(12.0)
                .radius(size::CARD_RADIUS)
                .border(1.0, t.border)
                .child(title(&name).key("name").role("heading"))
                .children(accounts.collect::<Vec<_>>()),
        )
    });
    sources.collect()
}

fn line(window: &QuotaWindow, now: Time, taken: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let words = |it: String| text(it).font(font::UI).color(t.muted_foreground);
    let over = window.resets.is_some_and(|it| it <= now);
    let left = if over { 100.0 } else { ((1.0 - window.used) * 100.0).round() };
    let said = if taken { texts.limit_used } else { texts.limit_left };
    let said = said.replacen("{}", &whole_percent(shown(left, taken), texts), 1);
    let resets = window.resets.filter(|it| *it > now);
    let resets = resets.map(|it| texts.limit_resets_in.replacen("{}", &span(it - now, texts), 1));
    let said = [Some(said), resets].into_iter().flatten().collect::<Vec<_>>().join(" · ");
    row()
        .w_full()
        .gap(12.0)
        .justify_between()
        .child(words(window.name.clone()).truncate().shrink())
        .child(words(said))
}

/// The sources that could not be read or have nothing to say.
pub fn notes(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let said = all(app, texts).into_iter().filter_map(|(name, source)| {
        let read = source.read.as_ref()?;
        let why = match (read.failed, read.accounts.is_empty()) {
            (true, _) => texts.quota_failed,
            (_, true) => texts.quota_empty,
            _ => return None,
        };
        Some(format!("{name}: {why}"))
    });
    let said: Vec<_> = said.collect();
    let note = (!said.is_empty())
        .then(|| alert(look, Tone::Warning, &icons::TRIANGLE_ALERT, &said.join("\n"), "", []));
    note.map(|it| it.key("quota-notes"))
}
