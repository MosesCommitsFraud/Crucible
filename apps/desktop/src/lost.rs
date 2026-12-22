//! What a thread can do whose folder is gone. How it is asked for follows DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Failure, Folder, ProjectId, Reason, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{El, Tx, col, icon, row, text};

use crate::app::App;
use crate::handing::Home;
use crate::others::Thing;
use crate::palette::View;
use crate::toasts::Tone;

/// A thread and the folder it works in, which may be another one by the time an answer comes.
type Place = (ThreadId, String);

#[derive(Default)]
pub struct Lost {
    pub gone: Option<Place>,
    pub asked: Option<Place>,
}

impl App {
    /// The folder of the open thread, unless its worktree is made as soon as there is work for it.
    fn workplace(&self) -> Option<Place> {
        let thread = self.thread().filter(|it| it.branch.is_none() && it.gone.is_none())?;
        Some((thread.id, thread.workdir.clone()))
    }

    pub fn lost_folder(&self) -> Option<&str> {
        let gone = self.lost.gone.as_ref().filter(|it| self.workplace().as_ref() == Some(*it))?;
        Some(&gone.1)
    }

    pub fn look_at_folder(&mut self) {
        let Some(place) = self.workplace() else { return };
        if let Some(link) = &self.link {
            link.stands(place.0, place.1.clone());
            self.lost.asked = Some(place);
        }
    }

    pub fn folder_seen(&mut self, thread: ThreadId, path: String, found: Result<Folder, Failure>) {
        let place = (thread, path);
        self.lost.asked.take_if(|it| *it == place);
        match found {
            Err(it) if it.reason == Some(Reason::NoFolder) => self.lost.gone = Some(place),
            // Whether it is there is not known, and that keeps nobody from writing.
            _ => _ = self.lost.gone.take_if(|it| *it == place),
        }
    }

    /// Asks in the palette where the project is now.
    fn find_project(&mut self, project: ProjectId, tx: &mut Tx) {
        let home: Home = self.home_of(Thing::Project(project));
        self.open_palette_at(View::Rehome(project), home, tx);
    }

    pub fn rehome(&mut self, project: ProjectId, root: String) {
        if let Some(link) = &self.link {
            link.move_project(project, root);
        }
    }

    pub fn rehomed(&mut self, result: Result<(), Failure>) {
        match result {
            Ok(()) => {
                self.say(self.spoken().rehomed.to_owned(), None, Tone::Good);
                self.look_at_project();
                self.look_at_changes();
                self.look_at_files();
            }
            Err(problem) => self.problem = Some(problem),
        }
    }
}

pub fn card(app: &App, look: &Look) -> Option<El> {
    let path = app.lost_folder()?;
    let thread = app.thread()?;
    let (t, texts, id) = (&look.theme.t, look.texts, thread.id);
    let button = |words, kind| Button::new(words).kind(kind).size(Size::Xs);
    let first = match thread.project {
        Some(project) => button(texts.change_project_folder, Kind::Main)
            .build(look, move |app: &mut App, tx: &mut Tx| app.find_project(project, tx)),
        None => {
            button(texts.choose_folder, Kind::Main).build(look, move |app: &mut App| app.ask_to_relocate(id))
        }
    };
    let checks = app.lost.asked.is_some();
    let moves = app.can_relocate(id).then(|| {
        let away = button(texts.go_on_without_project, Kind::Outline);
        [
            first.key("change"),
            away.build(look, move |app: &mut App| app.ask_to_leave_project(id)).key("leave"),
        ]
    });
    let again = button(if checks { texts.checking } else { texts.check_again }, Kind::Ghost)
        .enabled(!checks)
        .build(look, App::look_at_folder)
        .key("again");
    let ink = t.warning_foreground;
    let title = text(texts.folder_gone).key("title").font(font::SMALL_MEDIUM).color(ink).wrap();
    let path = text(path.to_owned())
        .key("path")
        .font(font::CODE)
        .color(ink.alpha(ink.a * 0.8))
        .wrap()
        .wrap_anywhere()
        .selectable(true);
    let buttons = row().key("buttons").w_full().gap(6.0).wrap().children(moves.into_iter().flatten());
    let words = col().key("words").grow(1.0).min_w(0.0).gap(2.0).child(title);
    let words = words.child(col().w_full().gap(8.0).child(path).child(buttons.child(again)));
    let sign = icon(&icons::FOLDER_X, size::ICON).color(t.warning).a11y_hidden();
    let card = row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .items_start()
        .radius(size::CARD_RADIUS)
        .fill(t.warning_surface)
        .border(1.0, t.warning.alpha(t.warning.a * 0.32))
        .role("alert")
        .child(row().h(font::SMALL_MEDIUM.line_height).center_y().child(sign))
        .child(words);
    Some(col().key("folder-gone").w_full().py(12.0).child(card))
}
