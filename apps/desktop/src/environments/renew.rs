//! Another computer gets the daemon that came with this window, if its own is older. It goes there over SSH, as when the
//! computer was added, and then the old one makes room for it.

use std::sync::Arc;

use crucible_client::ssh::{Host, Trouble};
use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_theme::{font, icons};
use rune::{El, LiveRegion, el, row, text};

use super::join::said_trouble;
use crate::app::App;
use crate::confirm::Confirm;
use crate::daemon::{OWN, numbers};
use crate::others::{Reach, Thing};
use crate::toasts::Tone;

/// How far a computer is with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Renewal {
    /// The new one goes there.
    Loading,
    /// The old one ends. `gone` once it did not answer any more.
    Restarting {
        gone: bool,
    },
    Failed(String),
}

impl App {
    /// The version there, if this window brings a newer one.
    pub fn behind(&self, address: &str) -> Option<&str> {
        let other = self.others.get(address).filter(|it| it.reach == Reach::Connected)?;
        let version = other.version.as_deref()?;
        (numbers(version)? < numbers(OWN)?).then_some(version)
    }

    /// Those that could be renewed now.
    pub fn all_behind(&self) -> Vec<Arc<str>> {
        let idle = |it: &&crate::others::Other| matches!(it.renewal, None | Some(Renewal::Failed(_)));
        let all = self.others.all.iter().filter(idle).map(|it| it.address.clone());
        all.filter(|it| self.behind(it).is_some()).collect()
    }

    pub fn terminals_on(&self, address: &str) -> usize {
        let there = |it: &&crucible_proto::Terminal| self.machine_of(Thing::Terminal(it.id)) == Some(address);
        self.terminals.iter().filter(there).count()
    }

    /// Asks first if something runs there that would end.
    pub fn ask_to_renew(&mut self, addresses: Vec<Arc<str>>) {
        let runs = addresses.iter().any(|it| self.working_on(it) + self.terminals_on(it) > 0);
        self.environments.renewing = addresses;
        if !runs {
            self.renew();
        }
    }

    fn renew(&mut self) {
        for address in std::mem::take(&mut self.environments.renewing) {
            self.renew_at(&address);
        }
    }

    /// Without a question.
    pub fn renew_at(&mut self, address: &Arc<str>) {
        let Some(host) = Host::parse(address) else { return };
        if let Some(link) = &self.link {
            link.renew(address.clone(), host);
        }
        if let Some(other) = self.others.get_mut(address) {
            other.renewal = Some(Renewal::Loading);
        }
    }

    /// The new daemon is there, or why it is not. An inner `None` says that there is none for that system here.
    pub fn renewed(&mut self, address: &str, result: Result<(), Option<Trouble>>) {
        let texts = self.texts(self.language.as_deref());
        let Some(other) = self.others.get_mut(address).filter(|it| it.renewal.is_some()) else { return };
        other.renewal = Some(match &result {
            Ok(()) => Renewal::Restarting { gone: false },
            Err(None) => Renewal::Failed(texts.machine_by_hand.into()),
            Err(Some(trouble)) => Renewal::Failed(said_trouble(trouble, texts).into()),
        });
        if let Some(link) = self.link.as_ref().filter(|_| result.is_ok()) {
            link.replace_daemon_of(address);
        }
    }

    /// The computer answered with its version, or stopped answering.
    pub fn renewal_goes_on(&mut self, address: &str, met: Option<&str>) {
        let texts = self.texts(self.language.as_deref());
        let Some(other) = self.others.get_mut(address) else { return };
        let Some(Renewal::Restarting { gone }) = &mut other.renewal else { return };
        let Some(version) = met else {
            *gone = true;
            return;
        };
        if numbers(version) < numbers(OWN) {
            // The old one may answer once more before it ends.
            if *gone {
                other.renewal = Some(Renewal::Failed(texts.renew_still_old.into()));
            }
            return;
        }
        other.renewal = None;
        if self.everything.run.as_ref().is_some_and(|it| it.renews(address)) {
            return;
        }
        let title = texts.renewed.replacen("{}", &self.name_of(&Some(address.into())), 1);
        self.say(title, Some(texts.renewed_to.replacen("{}", version, 1)), Tone::Good);
    }
}

/// The sign that brings the new one there.
pub fn button(app: &App, address: &Arc<str>, look: &Look) -> Option<El> {
    let texts = look.texts;
    let old = app.behind(address)?;
    let words = match app.others.get(address)?.renewal {
        None => texts.update,
        Some(Renewal::Failed(_)) => texts.update_again,
        Some(_) => return None,
    };
    let of = address.clone();
    let help = format!("{words}\n{}", available(old, texts));
    let said = format!("{words}: {}", app.name_of(&Some(address.clone())));
    let button = Button::sign(&icons::CIRCLE_ARROW_UP, words)
        .said(&said)
        .help(&help)
        .kind(Kind::GhostMuted)
        .size(Size::Xs);
    Some(button.build(look, move |app: &mut App| app.ask_to_renew(vec![of.clone()])).key("renew"))
}

pub fn available(old: &str, texts: &Texts) -> String {
    texts.update_from_to.replacen("{}", old, 1).replacen("{}", OWN, 1)
}

/// How far it is, below the name of the computer.
pub fn progress(renewal: &Renewal, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (words, ink, style) = match renewal {
        Renewal::Loading => (texts.renew_loading, t.foreground, font::SMALL_MEDIUM),
        Renewal::Restarting { .. } => (texts.renew_restarting, t.foreground, font::SMALL_MEDIUM),
        Renewal::Failed(why) => (why.as_str(), t.destructive, font::SMALL),
    };
    let dot = el().key("dot").size(6.0, 6.0).radius(3.0).fill(ink).a11y_hidden();
    let said = text(words.to_owned()).key("said").font(style).color(ink).truncate().shrink();
    let line = row().key("renewal").w_full().pt(8.0).gap(8.0).center_y().live_region(LiveRegion::Polite);
    line.child(dot).child(said.help(words.to_owned()))
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let all = &app.environments.renewing;
    if all.is_empty() {
        return;
    }
    let names: Vec<String> = all.iter().map(|it| app.name_of(&Some(it.clone()))).collect();
    let line = |key: &str, words: String| {
        text(words).key(key.to_owned()).font(font::UI).color(look.theme.t.destructive_foreground).wrap()
    };
    let working: usize = all.iter().map(|it| app.working_on(it)).sum();
    let terminals: usize = all.iter().map(|it| app.terminals_on(it)).sum();
    let working = (working > 0).then(|| line("working", (texts.turns_broken_off)(working)));
    let terminals = (terminals > 0).then(|| line("terminals", (texts.terminals_end)(terminals)));
    Confirm {
        key: "renew-machine",
        title: &texts.renew_title.replacen("{}", &names.join(", "), 1),
        why: texts.renew_why,
        lines: working.into_iter().chain(terminals).collect(),
        cancel: (texts.cancel, |app: &mut App| app.environments.renewing.clear()),
        act: Some((texts.update, App::renew)),
        harmless: false,
    }
    .show(look, layer);
}
