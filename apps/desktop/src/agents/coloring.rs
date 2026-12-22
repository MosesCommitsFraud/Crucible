//! The color that tells an account from the others.

use crucible_proto::{Account, AccountSetup};
use rune::{Color, TextEdit};
use rune_kit::Hsv;

use super::adding::NEW;
use crate::app::App;

/// What the picker begins with where there is no color yet.
const FIRST: &str = "#2563eb";

/// The picker that is open.
pub struct Coloring {
    pub account: String,
    /// Keeps the hue while the color is grey.
    pub hsv: Hsv,
    pub hex: TextEdit,
}

/// The color the user gave it.
pub fn color(account: &Account) -> Option<Color> {
    rune::hex(&account.setup.as_deref()?.color)
}

impl App {
    /// Opens the picker, or closes it.
    pub fn toggle_coloring(&mut self, account: &str) {
        if self.agents.coloring.take().is_some_and(|it| it.account == account) {
            return;
        }
        let now = match self.new_account().filter(|_| account == NEW) {
            Some(draft) => draft.color.clone(),
            None => {
                let found = self.accounts.iter().find(|it| it.id == account);
                let Some(setup) = found.and_then(|it| it.setup.as_deref()) else { return };
                setup.color.clone()
            }
        };
        let now = if now.is_empty() { FIRST } else { &now };
        let Some(hsv) = Hsv::from_hex(now) else { return };
        self.agents.coloring =
            Some(Coloring { account: account.to_owned(), hsv, hex: TextEdit::new(now.to_lowercase()) });
    }

    pub fn stop_coloring(&mut self) {
        self.agents.coloring = None;
    }

    /// While the user still drags, only the picker shows it.
    pub fn mix_account(&mut self, hsv: Hsv) {
        if let Some(it) = &mut self.agents.coloring {
            (it.hsv, it.hex) = (hsv, TextEdit::new(hsv.hex()));
        }
    }

    /// Gives the account the color of the picker.
    pub fn color_account(&mut self) {
        if let Some(it) = &self.agents.coloring {
            let (account, color) = (it.account.clone(), it.hsv.hex());
            self.set_color(&account, color);
        }
    }

    pub fn clear_color(&mut self) {
        if let Some(it) = self.agents.coloring.take() {
            self.set_color(&it.account, String::new());
        }
    }

    /// Takes what is typed once it is a color.
    pub fn typed_account_color(&mut self) {
        let Some(it) = &mut self.agents.coloring else { return };
        let typed = it.hex.text.trim();
        let whole = typed.len() == 7 && typed.starts_with('#');
        if let Some(hsv) = Hsv::from_hex(typed).filter(|_| whole) {
            it.hsv = hsv;
            self.color_account();
        }
    }

    /// The field says again what the color is.
    pub fn settle_account_color(&mut self) {
        if let Some(it) = &mut self.agents.coloring {
            it.hex = TextEdit::new(it.hsv.hex());
        }
    }

    fn set_color(&mut self, account: &str, color: String) {
        if account == NEW {
            if let Some(draft) = self.new_account() {
                draft.color = color;
            }
            return;
        }
        let found = self.accounts.iter().find(|it| it.id == account);
        let known = found.and_then(|it| it.setup.as_deref()).cloned();
        if let Some(known) = known.filter(|it| it.color != color) {
            self.set_up_account(account, AccountSetup { color, ..known });
        }
    }
}
