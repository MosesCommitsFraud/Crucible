//! Servers that say what is left of quotas: a line for each window below the limits, and why one says nothing.

use crucible_kit::{Look, Texts, Tone, alert};
use crucible_proto::{QuotaSource, QuotaWindow, Time};
use crucible_theme::{font, icons};
use rune::{El, row, text};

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

/// A line for each window of the accounts they told of.
pub fn lines(app: &App, look: &Look) -> Vec<El> {
    let now = (app.clock)();
    let taken = app.settings.shows_used;
    let mut lines = Vec::new();
    for (at, (name, source)) in all(app, look.texts).into_iter().enumerate() {
        let accounts = source.read.iter().flat_map(|it| &it.accounts);
        let windows = accounts.flat_map(|it| it.windows.iter().map(|window| (it.name.as_str(), window)));
        let windows = windows.enumerate().map(|(number, (account, window))| {
            line([&name, account, &window.name], window, now, taken, look).key(format!("quota-{at}-{number}"))
        });
        lines.extend(windows);
    }
    lines
}

fn line(names: [&str; 3], window: &QuotaWindow, now: Time, taken: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let words = |it: &str| text(it.to_owned()).font(font::even(font::LINE));
    let over = window.resets.is_some_and(|it| it <= now);
    let left = if over { 100.0 } else { ((1.0 - window.used) * 100.0).round() };
    let said = if taken { texts.limit_used } else { texts.limit_left };
    let said = said.replacen("{}", &whole_percent(shown(left, taken), texts), 1);
    let resets = window.resets.filter(|it| *it > now);
    let resets = resets.map(|it| texts.limit_resets_in.replacen("{}", &span(it - now, texts), 1));
    let [source, account, name] = names;
    row()
        .w_full()
        .min_h(28.0)
        .gap(8.0)
        .center_y()
        .child(words(source).color(t.foreground).truncate().shrink())
        .child(words(account).color(t.muted_foreground).truncate().shrink())
        .child(words(name).color(t.muted_foreground).truncate().shrink())
        .child(rune::spacer())
        .child(words(&said).color(t.foreground))
        .children(resets.map(|it| words(&it).color(t.muted_foreground)))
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
    note.map(|it| it.key("quota-notes").mt(8.0))
}
