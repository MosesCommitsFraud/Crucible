//! A pull request that the user names, brought here for a new thread: in the folder of the project, or in a worktree
//! of its own.

pub mod reference;
mod view;

use std::time::Duration;

use crucible_kit::Texts;
use crucible_proto::{Failure, ProjectId, Pull, PullDetail, Reason, Time};
use rune::{TextEdit, Tx};

pub use self::view::{dialog, sign};

use self::reference::Reference;
use crate::app::App;
use crate::reason::said;

const FIELD: &str = "checkout-reference";
/// The user goes on writing for as long before the forge is asked, in milliseconds.
const PAUSE: Time = 450;

/// The dialog, while it is open.
pub struct Checkout {
    project: ProjectId,
    field: TextEdit,
    /// The user wrote in it, so it is said what is wrong with it.
    touched: bool,
    /// When that was, until the forge is asked.
    written: Option<Time>,
    /// The number that was asked for last, and what came of it.
    asked: Option<(u64, Option<Result<Pull, Failure>>)>,
    /// The branch is on its way, and whether to a worktree.
    doing: Option<bool>,
    /// Why it did not come.
    failed: Option<Failure>,
}

/// How far the one that is named is known.
enum Known<'a> {
    Nothing,
    Waits,
    There(&'a Pull),
    Not(String),
}

impl Checkout {
    fn reference(&self) -> Option<Reference> {
        Reference::read(&self.field.text)
    }

    fn known(&self, texts: &Texts) -> Known<'_> {
        let Some(meant) = self.reference() else { return Known::Nothing };
        match &self.asked {
            Some((number, Some(found))) if *number == meant.number => match found {
                Ok(pull) if meant.is_at(&pull.url) => Known::There(pull),
                Ok(_) => {
                    let place = meant.place.unwrap_or_default();
                    Known::Not(texts.checkout_elsewhere.replacen("{}", &place, 1))
                }
                Err(failure) => Known::Not(said(failure, texts)),
            },
            _ => Known::Waits,
        }
    }

    /// What is wrong, if anything is.
    fn problem(&self, texts: &Texts) -> Option<String> {
        if self.touched && self.reference().is_none() {
            let empty = self.field.text.trim().is_empty();
            let said = if empty { texts.checkout_empty } else { texts.checkout_not_one };
            return Some(said.to_owned());
        }
        let failed = self.failed.as_ref().map(|it| said(it, texts));
        failed.or_else(|| match self.known(texts) {
            Known::Not(why) => Some(why),
            _ => None,
        })
    }
}

impl App {
    /// The one that a search among the branches names. Only a new thread can begin on it.
    pub fn named_pull(&self, typed: &str) -> Option<Reference> {
        Reference::read(typed).filter(|_| self.open.is_none() && self.project().is_some())
    }

    pub fn start_checkout(&mut self, named: &str, tx: &mut Tx) {
        let Some(project) = self.project() else { return };
        let mut field = TextEdit::new(named);
        // What is written next takes its place.
        (field.anchor, field.focus) = (0, field.text.len());
        self.checkout = Some(Checkout {
            project,
            field,
            touched: false,
            written: Some(0),
            asked: None,
            doing: None,
            failed: None,
        });
        tx.focus_when_shown(FIELD, false);
        self.keep_checkout((self.clock)(), tx);
    }

    fn drop_checkout(&mut self) {
        if self.checkout.as_ref().is_some_and(|it| it.doing.is_none()) {
            self.checkout = None;
        }
    }

    fn named_anew(&mut self) {
        let now = (self.clock)();
        if let Some(it) = &mut self.checkout {
            (it.touched, it.written, it.failed) = (true, Some(now), None);
        }
    }

    /// Asks the forge once the user has written which one is meant. Says whether the window has to be drawn again.
    pub fn keep_checkout(&mut self, now: Time, tx: &mut Tx) -> bool {
        let Some(open) = &mut self.checkout else { return false };
        let Some(written) = open.written else { return false };
        let rest = (written + PAUSE).saturating_sub(now);
        if rest > 0 {
            tx.wake_after(Duration::from_millis(rest));
            return false;
        }
        open.written = None;
        let Some(number) = open.reference().map(|it| it.number) else { return false };
        let fine =
            |it: &(u64, Option<Result<Pull, Failure>>)| it.0 == number && !matches!(it.1, Some(Err(_)));
        if !open.asked.as_ref().is_some_and(fine) {
            open.asked = Some((number, None));
            if let Some(link) = &self.link {
                link.pull_detail(open.project, number);
            }
        }
        true
    }

    /// Hears what a pull request is, for the dialog that waits for it.
    pub fn checkout_known(&mut self, project: ProjectId, number: u64, found: &Result<PullDetail, Failure>) {
        let Some(open) = self.checkout.as_mut().filter(|it| it.project == project) else { return };
        if let Some((asked, known)) = &mut open.asked
            && *asked == number
        {
            let pull = |it: PullDetail| it.pull.map(|it| *it).ok_or(Reason::Unknown.into());
            *known = Some(found.clone().and_then(pull));
        }
    }

    fn check_out(&mut self, apart: bool) {
        let texts = self.settings.texts(self.language.as_deref());
        let Some(open) = self.checkout.as_mut().filter(|it| it.doing.is_none()) else { return };
        if open.reference().is_none() {
            open.touched = true;
            return;
        }
        let Known::There(pull) = open.known(texts) else { return };
        let number = pull.number;
        (open.doing, open.failed) = (Some(apart), None);
        if let Some(link) = &self.link {
            link.take_pull(open.project, number, !apart);
        }
    }

    /// The branch came, or it did not. Says whether the dialog had asked for it.
    pub fn checked_out(&mut self, project: ProjectId, number: u64, taken: &Result<String, Failure>) -> bool {
        let Some(open) = self.checkout.as_mut().filter(|it| it.project == project) else { return false };
        let Some(apart) = open.doing.filter(|_| open.asked.as_ref().is_some_and(|it| it.0 == number)) else {
            return false;
        };
        open.doing = None;
        match taken {
            Err(failure) => open.failed = Some(failure.clone()),
            Ok(branch) => {
                self.checkout = None;
                // Whatever is written there already stays.
                if self.open.is_some() || self.project() != Some(project) {
                    self.new_thread(Some(project));
                }
                self.start_on(apart.then(|| branch.clone()));
                self.pulls.brought = true;
                self.look_at_project();
            }
        }
        true
    }
}
