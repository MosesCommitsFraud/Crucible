//! The credits that start the limits of a subscription over: how many are left, and using one of them.

use std::collections::BTreeMap;
use std::sync::Arc;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Failure, LimitReset, ResetCredits, Time};
use crucible_theme::{font, icons};
use rune::{El, col, icon, row, spacer, text};

use super::Home;
use super::figures::span;
use super::reported::Reported;
use crate::app::App;
use crate::confirm::Confirm;
use crate::reason;

/// An account on one of the computers.
type Owner = (Home, String);

#[derive(Default)]
pub struct Credits {
    /// The user is asked whether to use one of this account.
    asking: Option<Owner>,
    said: BTreeMap<Owner, Said>,
}

enum Said {
    /// It takes a while.
    Using,
    Known(LimitReset),
    Failed(Failure),
}

impl App {
    fn use_credit(&mut self) {
        let Some(owner) = self.spending.credits.asking.take() else { return };
        let Some(link) = &self.link else { return };
        if matches!(self.spending.credits.said.get(&owner), Some(Said::Using)) {
            return;
        }
        link.reset_limits(owner.0.as_deref(), owner.1.clone());
        self.spending.credits.said.insert(owner, Said::Using);
    }

    pub fn limits_reset(
        &mut self,
        home: Option<Arc<str>>,
        account: String,
        how: Result<LimitReset, Failure>,
    ) {
        let said = how.map_or_else(Said::Failed, Said::Known);
        self.spending.credits.said.insert((home.map(|it| it.to_string()), account), said);
    }
}

fn owner(of: &Reported) -> Owner {
    (of.home.map(str::to_owned), of.account.to_owned())
}

/// Those that can still be used.
pub fn left(of: &Reported) -> Option<ResetCredits> {
    of.resets.filter(|it| it.left > 0)
}

/// A line for an account with credits, and what came of using one. `several` accounts need their names.
pub fn line(app: &App, of: &Reported, several: bool, now: Time, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let owner = owner(of);
    let said = app.spending.credits.said.get(&owner);
    let using = matches!(said, Some(Said::Using));
    let quiet = |words: String| text(words).font(font::even(font::SMALL)).color(t.muted_foreground);
    let credits = left(of).map(|it| {
        let many = (texts.reset_credits)(it.left as usize);
        let words = match it.expires.filter(|it| *it > now) {
            Some(at) => {
                texts.credits_expire.replacen("{}", &many, 1).replacen("{}", &span(at - now, texts), 1)
            }
            None => many,
        };
        let name = several.then(|| text(of.name.to_owned()).font(font::SMALL_MEDIUM).color(t.foreground));
        let asked = owner.clone();
        let button = Button::new(texts.use_credit)
            .kind(Kind::Outline)
            .size(Size::Xs)
            .enabled(!using)
            .build(look, move |app: &mut App| app.spending.credits.asking = Some(asked.clone()));
        row()
            .key("banked")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(icon(&icons::TICKET, 14.0).color(t.muted_foreground))
            .children(name.map(|it| it.truncate().shrink()))
            .child(quiet(words).truncate().shrink())
            .child(spacer())
            .child(button.key("use"))
    });
    let said = said.map(|it| {
        let words = match it {
            Said::Using => texts.using_credit.to_owned(),
            Said::Known(LimitReset::Done) => texts.reset_done.to_owned(),
            Said::Known(LimitReset::Unconfirmed) => texts.reset_unconfirmed.to_owned(),
            Said::Known(LimitReset::Nothing) => texts.reset_nothing.to_owned(),
            Said::Known(LimitReset::NoCredit) => texts.reset_no_credit.to_owned(),
            Said::Known(LimitReset::Again) => texts.reset_again.to_owned(),
            Said::Known(LimitReset::Unknown) => texts.because_no_reset.to_owned(),
            Said::Failed(failure) => reason::said(failure, texts),
        };
        let words = if several { format!("{}: {words}", of.name) } else { words };
        quiet(words).key("said").role("status").wrap().w_full()
    });
    let lines: Vec<_> = [credits, said].into_iter().flatten().collect();
    (!lines.is_empty()).then(|| col().w_full().gap(4.0).children(lines))
}

/// Asks before one is used, as nobody can undo that.
pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    if app.spending.credits.asking.is_none() {
        return;
    }
    Confirm {
        key: "use-credit",
        title: texts.use_credit_ask,
        why: texts.use_credit_detail,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| app.spending.credits.asking = None),
        act: Some((texts.use_credit, App::use_credit)),
        harmless: true,
    }
    .show(look, layer);
}
