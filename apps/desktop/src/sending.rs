//! Which keys send a message, and whether it reaches the agent while it works.

use crucible_proto::{Delivery, TurnId};
use rune::{Key, KeyEvent, Mods};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::field::keys;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sends {
    #[default]
    Enter,
    /// The control key is needed once there is a second line.
    EnterInOneLine,
    WithControl,
}

/// What happens to a message for an agent that works.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Follows {
    Queue,
    #[default]
    Steer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enter {
    /// Begins a new line.
    Line,
    Send(Delivery),
    /// Sends one that waits.
    Now(TurnId),
    Nothing,
}

impl App {
    /// Whether Enter alone begins a new line in what is written.
    fn needs_control(&self) -> bool {
        match self.settings.sends {
            Sends::Enter => false,
            Sends::EnterInOneLine => self.draft().text.contains('\n'),
            Sends::WithControl => true,
        }
    }

    /// Whether the agent takes messages while it works.
    pub fn steers(&self) -> bool {
        self.account().is_some_and(|it| it.capabilities.steer)
    }

    /// The same for the thread in the tab beside the chat.
    pub fn steers_aside(&self) -> bool {
        let account = self.aside().and_then(|thread| self.accounts.iter().find(|it| it.id == thread.account));
        account.is_some_and(|it| it.capabilities.steer)
    }

    /// How a message gets to the agent: as the settings say, or the `other` way.
    pub fn delivery(&self, other: bool) -> Delivery {
        let steers = self.open.is_some_and(|it| self.chat.working() && !self.cleared.contains(&it));
        self.way(steers && self.steers(), other)
    }

    pub fn delivery_aside(&self, other: bool) -> Delivery {
        self.way(self.aside.chat.working() && self.steers_aside(), other)
    }

    fn way(&self, steers: bool, other: bool) -> Delivery {
        let wanted = (self.settings.follows == Follows::Steer) != other;
        if steers && wanted { Delivery::Steer } else { Delivery::Queue }
    }

    /// What Enter does where it is more than to send. With the control key a message goes the other way; where that
    /// key is what sends, the other way takes Shift as well. In an empty field it is about the first one that waits.
    pub fn enter(&self, mods: Mods) -> Option<Enter> {
        if mods.alt {
            return None;
        }
        let needs = self.needs_control();
        if !(mods.ctrl || mods.cmd) {
            // What was chosen as an answer needs no words.
            return (needs && !mods.shift && !self.draft().text.is_empty()).then_some(Enter::Line);
        }
        if self.asked().is_some() {
            return needs.then_some(Enter::Send(Delivery::Queue));
        }
        if self.can_send() {
            return Some(Enter::Send(self.delivery(!needs || mods.shift)));
        }
        Some(self.first_waiting().map_or(Enter::Nothing, Enter::Now))
    }

    /// The same in the field of the thread beside the chat, where Enter alone is left to the field.
    pub fn enter_aside(&mut self, key: &KeyEvent) -> bool {
        let (mods, needs) = (key.mods, self.needs_control());
        if key.key != Key::Enter || mods.alt || (!mods.primary() && (mods.shift || !needs)) {
            return false;
        }
        if mods.primary() {
            self.send_aside(self.delivery_aside(!needs || mods.shift));
        } else if let Some(written) =
            self.aside().map(|it| it.id).and_then(|it| self.drafts.get_mut(&Some(it)))
        {
            written.insert("\n");
        }
        true
    }

    pub fn enter_key(&mut self, key: &KeyEvent) -> bool {
        if key.key != Key::Enter {
            return false;
        }
        let Some(enter) = self.enter(key.mods) else { return false };
        match enter {
            Enter::Line => match self.settings.rich_text {
                true => keys::new_line(self.draft_mut()),
                false => self.draft_mut().insert("\n"),
            },
            Enter::Send(delivery) => self.send_as(delivery),
            Enter::Now(waiting) => self.send_now(waiting),
            Enter::Nothing => {}
        }
        true
    }
}
