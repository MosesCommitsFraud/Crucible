//! Pictures and recordings of a page that the user takes: the button for them, and where they go once they are
//! there. After T3 Code, see THIRD_PARTY_NOTICES.md.

use std::path::PathBuf;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Attachment, BrowserDownload, BrowserInput, BrowserTaken, ThreadId};
use crucible_theme::icons;
use rune::{El, LoopSpec, Tx, el};

use super::asks::{Goal, Saving, shown};
use super::bar::sign;
use super::{Browsing, Live, lock};
use crate::app::App;
use crate::link::Given;
use crate::toasts::Tone;

pub struct Taken {
    pub file: BrowserDownload,
    /// On the computer of the browser, which is that of the thread.
    pub path: String,
    pub film: bool,
    /// The recording ends early, as it got too large.
    pub cut: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotTaken {
    Picture,
    Film,
    Filmed,
}

/// A picture that came from another computer, for the next message of this thread.
pub struct Came {
    pub thread: Option<ThreadId>,
    pub picture: Vec<u8>,
}

impl Live {
    pub(super) fn hear_taken(&mut self, taken: BrowserTaken) {
        let wanted = self.takes.take();
        match taken {
            BrowserTaken::Films => self.films = true,
            BrowserTaken::There { file, path, film, cut } => {
                self.films = false;
                self.taken.push(Taken { file, path, film, cut });
            }
            BrowserTaken::Failed { said } => {
                // What was to be stopped is no longer recorded either.
                self.films = false;
                self.not_taken = Some((wanted.unwrap_or(NotTaken::Picture), said));
            }
        }
    }
}

impl App {
    /// Takes a picture, or begins a recording with Shift. While one is made, it ends.
    pub fn take_page(&mut self, films: bool) {
        let input = {
            let mut live = lock(&self.browser.live);
            // The last one is not there yet.
            if live.takes.is_some() {
                return;
            }
            let (wish, input) = match (live.films, films) {
                (true, _) => (NotTaken::Filmed, BrowserInput::Film { on: false }),
                (false, true) => (NotTaken::Film, BrowserInput::Film { on: true }),
                (false, false) => (NotTaken::Picture, BrowserInput::Shoot),
            };
            live.takes = Some(wish);
            input
        };
        self.browser.send(&input);
    }

    fn refuse_taken(&mut self, id: &str) {
        lock(&self.browser.live).taken.retain(|it| it.file.id != id);
    }

    /// Puts it into the message that is written now.
    fn attach_taken(&mut self, id: &str) {
        let here = self.browser.place.as_ref().is_some_and(|it| it.0.is_none());
        let thread = self.open;
        let taken = {
            let mut live = lock(&self.browser.live);
            let Some(at) = live.taken.iter().position(|it| it.file.id == id) else { return };
            let taken = live.taken.remove(at);
            if !taken.film && !here {
                live.saving = Some(Saving::new(&taken.file.name, Goal::Message(thread, Vec::new())));
            }
            taken
        };
        if taken.film {
            // The agent works on the computer where the file is.
            let draft = self.take_files();
            self.add(draft, Attachment { name: taken.file.name, path: taken.path, image: false });
        } else if here {
            self.attach_files(&[PathBuf::from(taken.path)]);
        } else {
            self.browser.send(&BrowserInput::Keep { id: taken.file.id });
        }
    }

    pub(super) fn hear_what_was_taken(&mut self) {
        let (failed, came) = {
            let mut live = lock(&self.browser.live);
            (live.not_taken.take(), live.came.take())
        };
        let texts = self.spoken();
        if let Some((what, said)) = failed {
            let title = match what {
                NotTaken::Picture => texts.browser_no_shot,
                NotTaken::Film => texts.browser_no_film,
                NotTaken::Filmed => texts.browser_no_filmed,
            };
            self.say(title.to_owned(), Some(said), Tone::Warning);
        }
        match came {
            Some(it) if it.thread == self.open => self.attach(Given::Pasted(it.picture)),
            Some(_) => self.say(texts.browser_other_chat.to_owned(), None, Tone::Warning),
            None => {}
        }
    }
}

/// In the bar above the page.
pub(super) fn button(films: bool, shown: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (said, help) = if films {
        (texts.browser_film_stop, texts.browser_film_stop)
    } else {
        (texts.browser_shoot, texts.browser_shoot_or_film)
    };
    let button = sign(&icons::CAMERA, said).help(help).on(films).enabled(shown);
    let button = if films { button.ink(t.destructive) } else { button };
    let button = button.build(look, |app: &mut App, tx: &mut Tx| app.take_page(tx.mods().shift)).key("take");
    let dot = films.then(|| {
        let dot = el().key("films").absolute(16.0, 2.0).size(6.0, 6.0).radius(3.0).fill(t.destructive);
        dot.looping(LoopSpec::opacity(2.0, 0.0, 0.5, 1.0)).inert().a11y_hidden()
    });
    button.children(dot)
}

impl Taken {
    /// What can be done with it, above the page.
    pub(super) fn shown(&self, browsing: &Browsing, look: &Look) -> El {
        let texts = look.texts;
        let said = match (self.film, self.cut) {
            (false, _) => texts.browser_shot,
            (true, false) => texts.browser_filmed,
            (true, true) => texts.browser_filmed_cut,
        };
        let (gone, file, id) = (self.file.id.clone(), self.file.clone(), self.file.id.clone());
        let no = Button::new(texts.browser_dismiss).size(Size::Sm);
        let no = no.build(look, move |app: &mut App| app.refuse_taken(&gone));
        let save = Button::new(texts.save).size(Size::Sm);
        let save = save.build(look, move |app: &mut App, tx: &mut Tx| app.save_download(file.clone(), tx));
        let attach = Button::new(texts.browser_to_chat).kind(Kind::Main).size(Size::Sm);
        let attach = attach.build(look, move |app: &mut App| app.attach_taken(&id));
        let acts = [("no", no), ("save", save), ("yes", attach)];
        shown(browsing, said, said.to_owned(), Vec::new(), acts, look)
    }
}
