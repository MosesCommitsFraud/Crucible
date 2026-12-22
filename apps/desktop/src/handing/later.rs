//! A thread that is to go to another computer while its agent still works. It goes when the turn ends.

use crucible_kit::{Look, word};
use crucible_proto::ThreadId;
use crucible_theme::icons;
use rune::El;

use super::Handing;
use crate::app::App;
use crate::banner::{plain, told};
use crate::others::Thing;

impl App {
    /// Whether nothing is done in it and nothing waits to be.
    fn rests(&self, thread: ThreadId) -> bool {
        self.state.active_turn(thread).is_none()
            && self.state.threads.get(&thread).is_none_or(|it| it.queue.is_empty())
    }

    /// Keeps what was chosen until the turn ends, if one runs. Says whether it does.
    pub(super) fn hand_over_later(&mut self) -> bool {
        let Some(thread) = self.handing.as_ref().map(|it| it.thread) else { return false };
        if self.rests(thread) {
            return false;
        }
        self.keep_here(thread);
        self.handing_later.extend(self.handing.take());
        true
    }

    /// A thread that was to go stays.
    pub fn keep_here(&mut self, thread: ThreadId) {
        self.handing_later.retain(|it| it.thread != thread);
    }

    /// Goes on with the open thread once its turn has ended. What goes along is still looked at first, so one that
    /// is not open waits until it is.
    pub fn hand_over_now(&mut self) {
        let Some(thread) = self.open.filter(|_| self.handing.is_none()) else { return };
        let Some(at) = self.handing_later.iter().position(|it| it.thread == thread) else { return };
        if !self.rests(thread) {
            return;
        }
        let handing = self.handing_later.remove(at);
        // Either of the two may have gone in the meantime.
        let there = handing.to.as_ref().is_some_and(|it| self.reachable(&handing.from).contains(it));
        if there && self.can_hand_over(thread) && self.home_of(Thing::Thread(thread)) == handing.from {
            self.handing = Some(handing);
            self.pack_up();
        }
    }
}

/// That the open thread goes when its turn ends.
pub(super) fn bar(app: &App, look: &Look) -> Option<El> {
    let (thread, texts) = (app.open?, look.texts);
    let waits = app.handing_later.iter().find(|it| it.thread == thread)?;
    let there = app.name_of(waits.to.as_ref()?);
    let keep =
        word(look, texts.keep_here).key("keep-here").on_press(move |app: &mut App| app.keep_here(thread));
    let said = texts.goes_when_done.replacen("{}", &there, 1);
    let sign = plain(look, &icons::MONITOR_UP);
    Some(told(look, sign, said, texts.sending_keeps_here.to_owned(), vec![keep]).key("handed-later"))
}

/// Whether what is chosen in the dialog waits for the end of a turn.
pub(super) fn waits(app: &App, handing: &Handing) -> bool {
    !app.rests(handing.thread)
}
