//! The models of an account as the user wants them: which are favourites, which are offered, their order, and those
//! that the agent does not name itself.

use std::collections::HashMap;

use crucible_proto::{Account, AccountSetup, Call, Model, Offer};
use rune::{TextEdit, Tx};

use super::chosen;
use crate::app::App;

/// Of the field for the id of another model, and for the name of the one that is changed.
pub const ADDING: &str = "custom-model";
pub const NAMING: &str = "custom-name";
/// How long the id of a model may be.
pub const LONGEST: usize = 256;

/// What cannot be taken as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    Nothing,
    Known,
    Kept,
    Long,
    NoChoice,
    NoValue,
    Twice,
}

/// What the user does with the models of the account on the page.
#[derive(Default)]
pub struct Custom {
    /// The id of another one.
    pub adding: Option<TextEdit>,
    pub wrong: Option<Wrong>,
    pub editing: Option<Draft>,
    /// Takes what is typed into a field that is gone.
    spare: TextEdit,
}

/// One of the user's own while it is changed.
#[derive(Clone)]
pub struct Draft {
    pub id: String,
    pub name: TextEdit,
    /// How hard it can be told to think.
    pub efforts: Option<Vec<TextEdit>>,
    pub offers: Vec<Offer>,
    pub wrong: Option<Wrong>,
}

impl Draft {
    pub fn new(model: &Model) -> Self {
        let name = if model.name == model.id { String::new() } else { model.name.clone() };
        let mut draft = Self {
            id: model.id.clone(),
            name: TextEdit::new(name),
            efforts: None,
            offers: Vec::new(),
            wrong: None,
        };
        draft.take(&model.efforts, &model.offers);
        draft
    }

    fn take(&mut self, efforts: &[String], offers: &[Offer]) {
        let efforts: Vec<_> = efforts.iter().map(TextEdit::new).collect();
        self.efforts = (!efforts.is_empty()).then_some(efforts);
        self.offers = offers.to_vec();
        self.wrong = None;
    }

    fn model(&self) -> Result<Model, Wrong> {
        let efforts: Vec<String> =
            self.efforts.iter().flatten().map(|it| it.text.trim().to_owned()).collect();
        if self.efforts.is_some() && efforts.is_empty() {
            return Err(Wrong::NoChoice);
        }
        if efforts.iter().any(String::is_empty) {
            return Err(Wrong::NoValue);
        }
        if efforts.iter().enumerate().any(|(at, it)| efforts[..at].contains(it)) {
            return Err(Wrong::Twice);
        }
        let name = self.name.text.trim();
        let name = if name.is_empty() { &self.id } else { name };
        // Without anything of its own it is told what the others of the account are.
        let steady = efforts.is_empty() && !self.offers.is_empty();
        Ok(Model { efforts, steady, offers: self.offers.clone(), ..Model::new(self.id.clone(), name) })
    }
}

fn of(account: &Account, model: &Model) -> (String, String) {
    (account.id.clone(), model.id.clone())
}

pub fn is_hidden(app: &App, account: &Account, model: &Model) -> bool {
    let kept = account.setup.as_deref().is_some_and(|it| it.hidden.contains(&model.id));
    !model.custom && (kept || app.hidden.contains(&of(account, model)))
}

pub fn is_starred(app: &App, account: &Account, model: &Model) -> bool {
    let kept = account.setup.as_deref().is_some_and(|it| it.starred.contains(&model.id));
    kept || app.starred.contains(&of(account, model))
}

/// In the order that the user gave them. The first one is not always the agent's own choice then.
pub fn ordered(account: &Account) -> Vec<&Model> {
    let order: HashMap<&str, usize> = match account.setup.as_deref() {
        Some(setup) => setup.order.iter().enumerate().map(|(at, it)| (it.as_str(), at)).collect(),
        None => HashMap::new(),
    };
    let mut models: Vec<&Model> = account.models.iter().collect();
    models.sort_by_key(|it| order.get(it.id.as_str()).copied().unwrap_or(usize::MAX));
    models
}

/// With or without `one`.
fn switch(all: &mut Vec<String>, one: &str, on: bool) {
    all.retain(|it| it != one);
    if on {
        all.push(one.to_owned());
    }
}

impl App {
    /// Changes how the account on the daemon is set up. Returns whether that can be.
    fn arrange(&mut self, account: &str, change: impl FnOnce(&mut AccountSetup)) -> bool {
        self.arrange_at(None, account, change)
    }

    /// The same on `home`, `None` for this computer.
    fn arrange_at(
        &mut self,
        home: Option<&str>,
        account: &str,
        change: impl FnOnce(&mut AccountSetup),
    ) -> bool {
        let accounts = match home {
            None => &mut self.accounts,
            Some(address) => match self.others.get_mut(address) {
                Some(it) => &mut it.accounts,
                None => return false,
            },
        };
        let found = accounts.iter_mut().find(|it| it.id == account);
        let Some(setup) = found.and_then(|it| it.setup.as_deref_mut()) else { return false };
        let before = setup.clone();
        change(setup);
        if *setup == before {
            return true;
        }
        let call = Call::SetUpAccount { account: account.to_owned(), setup: setup.clone() };
        if let Some(link) = &self.link {
            link.accounts_at(home, call);
        }
        true
    }

    fn setup_at(&self, home: Option<&str>, account: &str) -> Option<&AccountSetup> {
        let accounts = match home {
            None => &self.accounts,
            Some(address) => &self.others.get(address)?.accounts,
        };
        accounts.iter().find(|it| it.id == account)?.setup.as_deref()
    }

    /// `home` is the computer of the account, `None` for this one.
    pub fn star(&mut self, home: Option<&str>, account: &str, model: &str) {
        let of = (account.to_owned(), model.to_owned());
        let here = self.starred.remove(&of);
        let on =
            !here && !self.setup_at(home, account).is_some_and(|it| it.starred.iter().any(|it| it == model));
        if !self.arrange_at(home, account, |it| switch(&mut it.starred, model, on)) && on {
            self.starred.insert(of);
        }
    }

    /// Whether it is offered where a model is chosen.
    pub fn offer_models(&mut self, account: &str, models: &[String], offered: bool) {
        for it in models {
            self.hidden.remove(&(account.to_owned(), it.clone()));
        }
        let all = |it: &mut AccountSetup| models.iter().for_each(|one| switch(&mut it.hidden, one, !offered));
        if !self.arrange(account, all) && !offered {
            self.hidden.extend(models.iter().map(|it| (account.to_owned(), it.clone())));
        }
    }

    /// The daemon keeps the order of all of them, so that a new one comes last.
    pub fn order_models(&mut self, account: &str, order: Vec<String>) {
        self.arrange(account, |it| it.order = order);
    }

    /// Hands what older versions kept in the window over to the daemon, where every window finds it.
    pub fn hand_over_models(&mut self) {
        let mut wanted = Vec::new();
        for account in &self.accounts {
            let Some(setup) = account.setup.as_deref() else { continue };
            let mut next = setup.clone();
            for (from, to) in [(&self.hidden, &mut next.hidden), (&self.starred, &mut next.starred)] {
                let new = from.iter().filter(|it| it.0 == account.id && !to.contains(&it.1));
                let new: Vec<_> = new.map(|it| it.1.clone()).collect();
                to.extend(new);
            }
            if next != *setup && self.agents.handed.insert(account.id.clone()) {
                wanted.push((account.id.clone(), next));
            }
        }
        // It is only dropped here once the daemon said that it has it.
        let setup = |id: &str| self.accounts.iter().find(|it| it.id == id)?.setup.as_deref();
        self.hidden.retain(|it| !setup(&it.0).is_some_and(|setup| setup.hidden.contains(&it.1)));
        self.starred.retain(|it| !setup(&it.0).is_some_and(|setup| setup.starred.contains(&it.1)));
        if let Some(link) = &self.link {
            for (account, setup) in wanted {
                link.accounts(Call::SetUpAccount { account, setup });
            }
        }
    }

    pub fn start_custom(&mut self, tx: &mut Tx) {
        self.agents.custom = Custom { adding: Some(TextEdit::default()), ..Custom::default() };
        tx.focus_when_shown(ADDING, false);
    }

    pub fn stop_custom(&mut self) {
        (self.agents.custom.adding, self.agents.custom.wrong) = (None, None);
    }

    pub fn custom_field(&mut self) -> &mut TextEdit {
        let custom = &mut self.agents.custom;
        custom.adding.as_mut().unwrap_or(&mut custom.spare)
    }

    pub fn add_custom(&mut self) {
        let (Some(account), Some(typed)) = (chosen(self), &self.agents.custom.adding) else { return };
        let id = typed.text.trim().to_owned();
        let known = account.models.iter().find(|it| it.id == id);
        let wrong = match known {
            _ if id.is_empty() => Some(Wrong::Nothing),
            Some(it) => Some(if it.custom { Wrong::Kept } else { Wrong::Known }),
            None => (id.chars().count() > LONGEST).then_some(Wrong::Long),
        };
        if wrong.is_some() {
            self.agents.custom.wrong = wrong;
            return;
        }
        let account = account.id.clone();
        self.agents.filter = TextEdit::default();
        self.stop_custom();
        self.arrange(&account, |it| it.models.push(Model::new(id.clone(), id)));
    }

    pub fn remove_custom(&mut self, account: &str, model: &str) {
        self.agents.custom.editing.take_if(|it| it.id == model);
        self.starred.remove(&(account.to_owned(), model.to_owned()));
        self.arrange(account, |it| {
            it.models.retain(|it| it.id != model);
            it.order.retain(|it| it != model);
            it.starred.retain(|it| it != model);
        });
    }

    /// Opens what can be changed about it, or closes that.
    pub fn edit_custom(&mut self, model: &str, tx: &mut Tx) {
        let custom = &mut self.agents.custom;
        if custom.editing.take().is_some_and(|it| it.id == model) {
            return;
        }
        let setup = chosen(self).and_then(|it| it.setup.as_deref());
        let found = setup.and_then(|it| it.models.iter().find(|it| it.id == model));
        self.agents.custom.editing = found.map(Draft::new);
        tx.focus_when_shown(NAMING, false);
    }

    pub fn change_custom(&mut self, change: impl FnOnce(&mut Draft)) {
        if let Some(it) = &mut self.agents.custom.editing {
            it.wrong = None;
            change(it);
        }
    }

    pub fn draft_name(&mut self) -> &mut TextEdit {
        let custom = &mut self.agents.custom;
        custom.editing.as_mut().map_or(&mut custom.spare, |it| &mut it.name)
    }

    pub fn draft_effort(&mut self, at: usize) -> &mut TextEdit {
        let custom = &mut self.agents.custom;
        let found = custom.editing.as_mut().and_then(|it| it.efforts.as_mut()?.get_mut(at));
        found.unwrap_or(&mut custom.spare)
    }

    /// Takes over what a model of the agent can be told.
    pub fn copy_options(&mut self, model: &str) {
        let Some(account) = chosen(self) else { return };
        let Some(from) = account.models.iter().find(|it| it.id == model).cloned() else { return };
        let efforts = from.efforts_in(account).to_vec();
        self.change_custom(|it| it.take(&efforts, &from.offers));
    }

    pub fn save_custom(&mut self) {
        let Some(draft) = &mut self.agents.custom.editing else { return };
        let model = match draft.model() {
            Ok(it) => it,
            Err(wrong) => return draft.wrong = Some(wrong),
        };
        self.agents.custom.editing = None;
        let Some(account) = chosen(self).map(|it| it.id.clone()) else { return };
        self.arrange(&account, |it| {
            if let Some(old) = it.models.iter_mut().find(|it| it.id == model.id) {
                *old = model;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_is_only_kept_with_choices_that_make_sense() {
        let mut draft = Draft::new(&Model::new("gpt-x", "gpt-x"));
        assert_eq!(draft.model(), Ok(Model::new("gpt-x", "gpt-x")));
        let mut with = |efforts: &[&str]| {
            draft.efforts = Some(efforts.iter().map(|it| TextEdit::new(*it)).collect());
            draft.model()
        };
        assert_eq!(with(&[]), Err(Wrong::NoChoice));
        assert_eq!(with(&["low", " "]), Err(Wrong::NoValue));
        assert_eq!(with(&["low", " low"]), Err(Wrong::Twice));
        assert_eq!(with(&["low", "high "]).unwrap().efforts, ["low", "high"]);
    }

    #[test]
    fn models_stand_as_the_user_put_them_and_new_ones_after_those() {
        let models = ["a", "b", "c", "d"].map(|it| Model::new(it, it)).to_vec();
        let order = vec!["c".to_owned(), "gone".to_owned(), "a".to_owned()];
        let setup = Some(Box::new(AccountSetup { order, ..AccountSetup::default() }));
        let account = Account { models, setup, ..Account::default() };
        let ids: Vec<_> = ordered(&account).into_iter().map(|it| it.id.as_str()).collect();
        assert_eq!(ids, ["c", "a", "b", "d"]);
    }
}
