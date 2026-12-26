//! Which keys send a message, and whether it reaches the agent while it works.

use crucible_proto::{Delivery, TurnId};
use rune::{Key, KeyEvent, Mods, Tx};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::field::keys;
use crate::notices::{Told, Why};
use crate::shortcuts::Shortcut;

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
    /// Whether Enter alone begins a new line in what is `written`.
    fn needs_control(&self, written: &str) -> bool {
        match self.settings.sends {
            Sends::Enter => false,
            Sends::EnterInOneLine => written.contains('\n'),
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

    /// What Enter does where it is more than to send, if no shortcut has it. In an empty field the control key is
    /// about the first message that waits.
    pub fn enter(&self, mods: Mods) -> Option<Enter> {
        if mods.alt {
            return None;
        }
        let needs = self.needs_control(&self.draft().text);
        if !(mods.ctrl || mods.cmd) {
            // What was chosen as an answer needs no words.
            return (needs && !mods.shift && !self.draft().text.is_empty()).then_some(Enter::Line);
        }
        if self.asked().is_some() {
            return needs.then_some(Enter::Send(Delivery::Queue));
        }
        if self.can_send() || self.can_hold() {
            return Some(if mods.shift { Enter::Nothing } else { Enter::Send(self.delivery(false)) });
        }
        Some(self.first_waiting().map_or(Enter::Nothing, Enter::Now))
    }

    /// The same in the field of the thread beside the chat, where Enter alone is left to the field.
    pub fn enter_aside(&mut self, key: &KeyEvent) -> bool {
        let beside = self.aside().and_then(|it| self.drafts.get(&Some(it.id)));
        let (mods, needs) = (key.mods, self.needs_control(beside.map_or("", |it| &it.text)));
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

    /// Whether a message can be sent here and the thread be left with it. An answer or a changed message is not one.
    pub fn sends_and_goes(&self) -> bool {
        let Some(open) = self.open else { return false };
        self.asked().is_none() && self.changing(open).is_none() && self.can_send()
    }

    /// Starts the thread that is written, and stays where the next one is.
    pub fn send_behind(&mut self, tx: &mut Tx) {
        let (setup, base) = (self.setup.clone(), self.base.clone());
        let chosen = (self.apart, self.wished);
        self.send_as(Delivery::Queue);
        let Some(thread) = self.open else { return };
        self.new_thread(self.place());
        (self.setup, self.base) = (setup, base);
        (self.apart, self.wished) = chosen;
        self.show_toast(Told { thread, title: String::new(), why: Why::Started });
        self.write(tx);
    }

    pub fn send_and_new(&mut self, tx: &mut Tx) {
        self.send_as(self.delivery(false));
        self.new_thread(self.place());
        self.write(tx);
    }

    pub fn send_and_next(&mut self) {
        let Some(thread) = self.open else { return };
        self.send_as(Delivery::Queue);
        self.move_on(&[thread]);
    }

    /// The shortcut that sends with these keys in another way than Enter does. Where the control key is what sends,
    /// it takes Shift as well.
    pub fn sends_with(&self, key: &KeyEvent, tx: &Tx) -> Option<Shortcut> {
        let control = (key.mods.ctrl || key.mods.cmd) && !key.mods.alt;
        let mut asked = key.clone();
        let shifted = self.needs_control(&self.draft().text) && control;
        asked.mods.shift &= !shifted;
        let all = [Shortcut::SendOther, Shortcut::SendBehind, Shortcut::SendAndNew, Shortcut::SendAndNext];
        let mut all = all.into_iter().filter(|_| !shifted || key.mods.shift);
        let found = all.find(|it| it.works(self) && self.means(&asked, *it, tx));
        let queued = Shortcut::SendQueued;
        found.or_else(|| Some(queued).filter(|it| it.works(self) && self.means(key, *it, tx)))
    }

    pub fn enter_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if let Some(shortcut) = self.sends_with(key, tx) {
            shortcut.run(self, tx);
            return true;
        }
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
