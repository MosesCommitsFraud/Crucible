//! When the agent at hand has used up its subscription for now, the others that can work are offered.

use crucible_kit::Look;
use crucible_proto::Chosen;
use crucible_theme::icons;

use crate::app::App;
use crate::banner::{Note, Rank, act, named, plain, warning};
use crate::picker::{Wish, picked};
use crate::usage::from_now;

/// How many other agents are offered at most.
const OFFERED: usize = 2;

impl App {
    /// The other agents that can work while the one at hand cannot, the first one first.
    pub fn instead(&self) -> Vec<&crucible_proto::Account> {
        let Some(account) = self.account() else { return Vec::new() };
        let project = self.project();
        let others = self.accounts_here().iter().filter(|it| {
            it.id != account.id
                && it.problem.is_none()
                && it.same_as.is_none()
                && !it.missing
                && !it.off_in(project)
                && !self.used_up(&it.id)
        });
        others.collect()
    }
}

/// Above the field of the message, while the agent at hand cannot work.
pub fn note(app: &App, look: &Look) -> Option<Note> {
    let texts = look.texts;
    if let Some(before) = app.stands_in.as_ref().filter(|_| app.open.is_none()) {
        return replaced(app, before, look);
    }
    let account = app.account()?;
    if !app.used_up(&account.id) {
        return None;
    }
    let now = (app.clock)();
    let again = app.tightest(&account.id).and_then(|it| it.resets).filter(|it| *it > now);
    let said = match again {
        Some(at) => {
            let when = from_now(at - now, texts);
            texts.limit_reached_until.replacen("{}", &account.name, 1).replacen("{}", &when, 1)
        }
        None => texts.limit_reached.replace("{}", &account.name),
    };
    let offers = app.instead().into_iter().take(OFFERED).map(|it| {
        let id = it.id.clone();
        named(look, format!("with-{}", it.id), &texts.continue_with.replace("{}", &it.name))
            .on_press(move |app: &mut App| app.continue_with(&id))
    });
    Some(Note::new("used-up", warning(look), said).rank(Rank::Warns).acts(offers.collect()))
}

/// Says that a new thread takes the fallback, with the way back to the model it stands in for.
fn replaced(app: &App, before: &Chosen, look: &Look) -> Option<Note> {
    let texts = look.texts;
    let now = (app.clock)();
    let (_, model) = picked(app, Wish::Message)?;
    let account = app.accounts_here().iter().find(|it| it.id == before.account)?;
    let usual = account.models.iter().find(|it| it.id == before.model)?;
    let detail = match app.tightest(&account.id).and_then(|it| it.resets).filter(|it| *it > now) {
        Some(at) => {
            let detail = texts.no_usage_until.replacen("{}", &account.name, 1);
            detail.replacen("{}", &from_now(at - now, texts), 1)
        }
        None => texts.no_usage.replacen("{}", &account.name, 1),
    };
    let back = act(look, "default", &texts.use_model.replacen("{}", &usual.name, 1));
    let said = texts.uses_model.replacen("{}", &model.name, 1);
    let note = Note::new("replaced", plain(look, &icons::GAUGE), said).detail(look, detail);
    Some(note.acts(vec![back.on_press(App::use_default)]))
}
