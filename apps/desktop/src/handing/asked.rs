//! An agent may ask to go on somewhere else, where it finds what it needs. The user decides, and then the thread
//! takes the same way as from its menu. What the agent wants to do there first is sent once it has arrived.

use crucible_kit::{Look, Texts};
use crucible_proto::{Command, Delivery, Onward, Thread, ThreadId};
use crucible_theme::icons;

use super::Home;
use super::fetch::{Goal, Place};
use crate::app::App;
use crate::banner::{Note, act, plain};
use crate::others::{Reach, Thing};

impl App {
    /// What the agent of a thread asked for, as long as the thread is here.
    pub(super) fn wished(&self, thread: ThreadId) -> Option<&Onward> {
        self.state.threads.get(&thread).filter(|it| it.gone.is_none())?.onward.as_ref()
    }

    /// What is left of a thread where it came from, if that is known.
    pub(super) fn went_from(&self, thread: ThreadId) -> Option<&Thread> {
        let id = self.state.threads.get(&thread)?.came.as_ref()?.id;
        self.state.threads.values().find(|it| it.gone.as_ref().is_some_and(|it| it.id == id))
    }

    fn way_back(&self, thread: ThreadId) -> Option<Home> {
        self.went_from(thread).map(|it| self.home_of(Thing::Thread(it.id)))
    }

    /// What the place is called that an agent wants to go on at.
    fn name_of_wish(&self, thread: ThreadId, to: &Onward, texts: &Texts) -> String {
        if !to.back {
            return self.name_of_place(&place(to), texts);
        }
        let came = self.state.threads.get(&thread).and_then(|it| it.came.as_ref());
        let named = || came.map(|it| it.from.clone()).unwrap_or_default();
        self.way_back(thread).map_or_else(named, |home| self.name_of(&home))
    }

    /// The user agrees.
    fn agree_to_go(&mut self, thread: ThreadId) {
        let Some(to) = self.wished(thread) else { return };
        if to.back {
            let home = self.way_back(thread).filter(|it| self.reach_of(it) == Reach::Connected);
            return match home {
                Some(home) => self.continue_on(thread, Goal::Ready(home)),
                None => self.ask_to_hand_over(thread),
            };
        }
        let place = place(to);
        // Another computer looks after machines of its own, which this one has no way to.
        if self.home_of(Thing::Thread(thread)).is_some() {
            return self.ask_to_hand_over(thread);
        }
        let home = Some(self.address_of(&place).into());
        let there = !matches!(place, Place::Template(..)) && self.reach_of(&home) == Reach::Connected;
        self.continue_on(thread, if there { Goal::Ready(home) } else { Goal::Fetch(place) });
    }

    fn refuse_to_go(&mut self, thread: ThreadId) {
        self.run(Command::Onward { thread, to: None });
    }

    /// Tells the agent what to do first, once its thread is there.
    pub fn send_first(&mut self) {
        let Some((thread, _)) = &self.first_there else { return };
        if !self.state.threads.contains_key(thread) {
            return;
        }
        if let Some((thread, text)) = self.first_there.take() {
            self.run(Command::Send { thread, text, attachments: Vec::new(), delivery: Delivery::Queue });
        }
    }
}

fn place(to: &Onward) -> Place {
    let machine = to.machine.clone();
    match (&to.vm, &to.template) {
        (_, Some(template)) => Place::Template(machine, template.clone()),
        (Some(vm), None) => Place::Vm(machine, vm.clone()),
        (None, None) => Place::Machine(machine),
    }
}

/// That the agent of the open thread wants to go on somewhere else.
pub(super) fn note(app: &App, look: &Look) -> Option<Note> {
    let (thread, texts) = (app.open?, look.texts);
    let to = app.wished(thread).filter(|_| app.handing.is_none() && app.can_hand_over(thread))?;
    let asks = if to.back { texts.onward_back_asks } else { texts.onward_asks };
    let said = asks.replacen("{}", &app.name_of_wish(thread, to, texts), 1);
    let no = act(look, "stay", texts.onward_no).on_press(move |app: &mut App| app.refuse_to_go(thread));
    let yes = act(look, "go", texts.onward_yes).on_press(move |app: &mut App| app.agree_to_go(thread));
    let note = Note::new("onward", plain(look, &icons::HAND_OVER), said);
    Some(note.detail(to.why.clone()).acts(vec![no, yes]))
}
