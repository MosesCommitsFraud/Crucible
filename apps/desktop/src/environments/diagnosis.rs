//! Why a computer cannot be reached: which step of the way failed, what to try, and all of it to copy.

use std::sync::Arc;

use crucible_client::ssh::Trouble;
use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_theme::{font, icons, size};
use rune::{El, TextStyle, Tx, col, icon, row, text};

use super::join::said_trouble;
use crate::app::App;
use crate::others::{Other, Reach};

const FACT: TextStyle = TextStyle { size: 12.0, line_height: 18.0, ..font::CODE };

/// How far the way to the daemon there was free.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
    /// Nothing answered there.
    Silent,
    /// SSH answered and did not let the user in, or should not be trusted.
    Closed,
    /// SSH let the user in, and Crucible did not answer.
    Inside,
}

struct Diagnosis {
    headline: String,
    end: End,
    steps: Vec<String>,
    /// What is known about it, with what it is called.
    facts: Vec<(&'static str, String)>,
}

/// What `ssh` says when it does not get to the other computer.
const SILENT: [&str; 7] = [
    "Could not resolve hostname",
    "Connection timed out",
    "Operation timed out",
    "Connection refused",
    "No route to host",
    "Network is unreachable",
    "Connection reset",
];

fn end(trouble: &Trouble) -> End {
    match trouble {
        Trouble::NoSsh => End::Silent,
        Trouble::Unknown | Trouble::Changed | Trouble::Denied => End::Closed,
        Trouble::Other(said) if SILENT.iter().any(|it| said.contains(it)) => End::Silent,
        Trouble::Other(_) => End::Inside,
    }
}

impl App {
    fn diagnosis(&self, other: &Other, texts: &'static Texts) -> Option<Diagnosis> {
        let Reach::Lost(why) = &other.reach else { return None };
        let host = self.name_of(&Some(other.address.clone()));
        let trouble = Trouble::said(why);
        let end = end(&trouble);
        let of = |it: &str| it.replace("{}", &host);
        let headline = match end {
            End::Silent => of(texts.host_silent),
            End::Closed => of(texts.host_closed),
            End::Inside => of(texts.daemon_silent),
        };
        let mut steps = match (&trouble, end) {
            (Trouble::Other(_), End::Silent) if why.contains("Could not resolve") => vec![of(texts.try_name)],
            (Trouble::Other(_), End::Silent) => vec![of(texts.try_awake), of(texts.try_ssh)],
            (Trouble::Other(_), _) => vec![of(texts.try_daemon)],
            (known, _) => vec![said_trouble(known, texts).to_owned()],
        };
        steps.push(texts.try_again_or_copy.to_owned());
        let said = why.lines().map(str::trim).rfind(|it| !it.is_empty());
        let mut facts = vec![(texts.fact_address, other.address.to_string())];
        facts.extend((other.tries > 0).then(|| (texts.fact_attempts, other.tries.to_string())));
        facts.push((texts.fact_app, crate::daemon::OWN.to_owned()));
        facts.extend(other.version.clone().map(|it| (texts.fact_host, it)));
        facts.extend(said.map(|it| (texts.fact_error, it.to_owned())));
        Some(Diagnosis { headline, end, steps, facts })
    }

    /// Tries at once instead of after the pause.
    fn reach_again(&mut self, address: &str) {
        if let Some(link) = &self.link {
            link.reach_again(address);
        }
        if let Some(other) = self.others.get_mut(address) {
            other.reach = Reach::Connecting;
        }
    }

    fn copy_diagnosis(&self, address: &str, tx: &mut Tx) {
        let texts = self.spoken();
        if let Some(it) = self.others.get(address).and_then(|it| self.diagnosis(it, texts)) {
            tx.copy(it.written(&self.name_of(&Some(address.into())), texts));
        }
    }

    fn open_diagnosis(&mut self, address: &Arc<str>) {
        let open = &mut self.environments.diagnosed;
        if !open.remove(address) {
            open.insert(address.clone());
        }
    }
}

impl Diagnosis {
    /// The steps of the way: what each is called, and whether it went well. `None` was not tried.
    fn hops(&self, host: &str, texts: &Texts) -> [(String, Option<bool>); 3] {
        let (ssh, daemon) = match self.end {
            End::Silent | End::Closed => (Some(false), None),
            End::Inside => (Some(true), Some(false)),
        };
        [
            (texts.this_device.to_owned(), Some(true)),
            (texts.hop_ssh.replacen("{}", host, 1), ssh),
            (texts.hop_daemon.replacen("{}", host, 1), daemon),
        ]
    }

    /// As text, for a report.
    fn written(&self, host: &str, texts: &Texts) -> String {
        let hops = self.hops(host, texts).map(|(name, went)| match went {
            Some(true) => format!("{name}: {}", texts.hop_fine),
            Some(false) => format!("{name}: {}", texts.hop_failed),
            None => format!("{name}: {}", texts.hop_untried),
        });
        let facts = self.facts.iter().map(|(name, said)| format!("{name}: {said}"));
        let lines = [self.headline.clone(), String::new()].into_iter().chain(hops);
        lines.chain([String::new()]).chain(facts).collect::<Vec<_>>().join("\n")
    }
}

/// Below the name of a computer that does not answer.
pub fn below(app: &App, other: &Other, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let found = app.diagnosis(other, texts)?;
    let open = app.environments.diagnosed.contains(&other.address);
    let small = |said: String| text(said).font(font::SMALL).color(t.muted_foreground);
    let arrow = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let address = other.address.clone();
    let details = row()
        .key("details")
        .min_h(size::TARGET)
        .gap(2.0)
        .center_y()
        .radius(4.0)
        .cursor(rune::Cursor::Pointer)
        .role("button")
        .label(texts.diagnosis_details)
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .on_press(move |app: &mut App| app.open_diagnosis(&address))
        .child(small(texts.diagnosis_details.to_owned()))
        .child(icon(arrow, 12.0).color(t.muted_foreground).a11y_hidden());
    let tries = (other.tries > 1).then(|| texts.attempt.replacen("{}", &other.tries.to_string(), 1));
    let tries = tries.map(|it| small(format!("{it} ·")).key("tries"));
    let line = row().key("state").gap(4.0).center_y().children(tries).child(details);
    let headline =
        text(found.headline.clone()).key("headline").font(font::SMALL).color(t.destructive_foreground);
    let whole = open.then(|| panel(app, other, &found, look));
    Some(col().key("diagnosis").w_full().child(headline.wrap()).child(line).children(whole))
}

fn panel(app: &App, other: &Other, found: &Diagnosis, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let host = app.name_of(&Some(other.address.clone()));
    let said = |it: String, color| text(it).font(font::SMALL).color(color).wrap();
    let hops = found.hops(&host, texts).map(|(name, went)| {
        let (mark, ink, note) = match went {
            Some(true) => ("✓", t.foreground, None),
            Some(false) => ("✕", t.destructive_foreground, Some(texts.hop_failed)),
            None => ("–", t.muted_foreground, Some(texts.hop_untried)),
        };
        row()
            .key(name.clone())
            .gap(8.0)
            .child(text(mark).font(font::SMALL).color(ink).w(12.0).a11y_hidden())
            .child(said(name, ink).shrink())
            .children(note.map(|it| said(it.to_owned(), ink)))
    });
    let steps = found.steps.iter().enumerate().map(|(at, it)| {
        row()
            .key(format!("step-{at}"))
            .w_full()
            .gap(6.0)
            .child(said(format!("{}.", at + 1), t.muted_foreground))
            .child(said(it.clone(), t.muted_foreground).w(0.0).grow(1.0))
    });
    let tries = text(texts.diagnosis_try).font(font::SMALL_MEDIUM).color(t.foreground);
    let facts = found.facts.iter().enumerate().map(|(at, (name, it))| {
        let name = text(*name).key("name").font(FACT).color(t.muted_foreground).w(112.0);
        let it = text(it.clone()).key("said").font(FACT).color(t.foreground).wrap().wrap_anywhere();
        row()
            .key(format!("fact-{at}"))
            .w_full()
            .gap(12.0)
            .child(name)
            .child(it.w(0.0).grow(1.0).selectable(true))
    });
    let (again, copied) = (other.address.clone(), other.address.clone());
    let press = |said: &'static str| Button::new(said).kind(Kind::Outline).size(Size::Xs);
    let acts = row()
        .key("acts")
        .gap(8.0)
        .flex_wrap()
        .child(press(texts.retry_now).build(look, move |app: &mut App| app.reach_again(&again)).key("retry"))
        .child(
            press(texts.copy_diagnosis)
                .build(look, move |app: &mut App, tx: &mut Tx| app.copy_diagnosis(&copied, tx))
                .key("copy"),
        );
    col()
        .key("panel")
        .w_full()
        .mt(8.0)
        .pt(8.0)
        .gap(12.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
        .child(col().key("hops").gap(2.0).children(hops))
        .child(col().key("steps").w_full().gap(2.0).child(tries).children(steps))
        .child(col().key("facts").w_full().gap(2.0).children(facts))
        .child(acts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ssh_says_tells_how_far_the_way_was_free() {
        for (said, far) in [
            ("ssh: connect to host a port 22: Connection timed out", End::Silent),
            ("ssh: Could not resolve hostname a: No such host is known.", End::Silent),
            ("a@b: Permission denied (publickey).", End::Closed),
            ("Host key verification failed.", End::Closed),
            ("bash: line 1: crucibled: command not found", End::Inside),
        ] {
            assert_eq!(end(&Trouble::said(said)), far, "{said}");
        }
    }
}
