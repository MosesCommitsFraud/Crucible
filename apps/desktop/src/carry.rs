//! What the conversation and the cards beside it name can be dragged into the message: files, links, threads, pull
//! requests, subagents and pictures.
//!
//! A link is a part of a text, which cannot be dragged by itself. So a handle lies over the one under the pointer. It
//! takes only the button of the mouse, and everything else goes on to the text.

use crucible_kit::chip::Refers;
use crucible_kit::{Link, Look, split_path};
use crucible_proto::{Attachment, ItemId, Quote};
use crucible_theme::{file_icon, font, icons, size};
use rune::{Color, Cursor, DragPayload, El, Icon, PointerPress, Tx, el, icon, row, text};

use crate::app::App;
use crate::field::chips;

/// The longest name that hangs at the pointer.
const WIDEST: f32 = 260.0;
/// So far the pointer goes before a press becomes a drag.
const FAR: f32 = 6.0;

/// What a drag brings along.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Carried {
    Link(Link),
    /// A subagent that has no thread, by what it does.
    Helper(ItemId, String),
}

impl App {
    /// What a message says for it.
    fn words_for(&self, it: &Carried) -> Option<String> {
        Some(match it {
            Carried::Link(Link::Web(address)) => address.clone(),
            Carried::Link(Link::Number(said)) => said.clone(),
            Carried::Link(Link::File(place)) => chips::file(&self.inside(&place.path)),
            Carried::Link(Link::Thread(id)) => {
                let id = id.parse().ok()?;
                self.state.threads.contains_key(&id).then(|| self.thread_named(id))?
            }
            Carried::Helper(item, task) if self.question().is_none() => {
                Quote::new(*item, task.clone()).written()
            }
            Carried::Helper(_, task) => task.clone(),
        })
    }

    /// Whether the message takes it.
    pub fn takes_carried(&self, dragged: &DragPayload) -> bool {
        // An answer to a question is only words.
        dragged.is::<Attachment>() && self.question().is_none()
            || dragged.downcast_ref::<Carried>().is_some_and(|it| self.words_for(it).is_some())
    }

    pub fn put_carried(&mut self, dragged: &DragPayload, tx: &mut Tx) {
        if let Some(words) = dragged.downcast_ref::<Carried>().and_then(|it| self.words_for(it)) {
            self.add_to_draft(&format!("{words} "), tx);
        } else if let Some(picture) = dragged.downcast_ref::<Attachment>() {
            self.add(self.open, picture.clone());
            tx.focus_when_shown_in("composer", "input", false);
        }
        self.save();
    }
}

/// Lets something be dragged into the message.
pub fn carries(element: El, it: Carried, look: &Look) -> El {
    let (look, shown) = (look.clone(), it.clone());
    element
        .drag_payload(it)
        .drag_threshold(FAR)
        .drag_preview(move |app: &App| {
            let (sign, ink, name) = told(app, &shown, &look);
            lifted(sign, ink, name, &look)
        })
        .drag_preview_opacity(1.0)
}

fn told(app: &App, it: &Carried, look: &Look) -> (&'static Icon, Color, String) {
    let ink = |refers: Refers| refers.ink(look);
    match it {
        Carried::Link(Link::File(place)) => {
            let path = place.path.trim_end_matches(['/', '\\']);
            let sign = if path.len() < place.path.len() { &icons::FOLDER } else { &file_icon(path).icon };
            (sign, ink(Refers::File), split_path(path).1.to_owned())
        }
        Carried::Link(Link::Thread(id)) => {
            let title = id.parse().ok().and_then(|id| app.state.threads.get(&id)).map(|it| it.title.clone());
            let title = title.filter(|it| !it.is_empty()).unwrap_or_else(|| look.texts.thread.to_owned());
            (&icons::MESSAGES_SQUARE, ink(Refers::Talk), title)
        }
        Carried::Link(Link::Number(said)) => (&icons::LINK, look.theme.t.primary, said.clone()),
        Carried::Link(Link::Web(address)) => {
            let short = address.split_once("://").map_or(address.as_str(), |it| it.1);
            (&icons::WORLD, look.theme.t.primary, short.to_owned())
        }
        Carried::Helper(_, task) => (&icons::AGENT, ink(Refers::Talk), task.clone()),
    }
}

/// What hangs at the pointer.
pub fn lifted(sign: &'static Icon, ink: Color, name: String, look: &Look) -> El {
    let t = &look.theme.t;
    row()
        .h(28.0)
        .px(10.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(t.popover.alpha(1.0))
        .border(1.0, t.border)
        .child(icon(sign, 14.0).color(ink))
        .child(text(name).font(font::SMALL).color(t.foreground).truncate().max_w(WIDEST))
}

/// The handle over the link under the pointer.
pub fn handle(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some((link, [x, y, wide, high])) = app.over_link.clone() else { return };
    let (followed, offered) = (link.clone(), link.clone());
    let handle = el()
        .key("link-handle")
        .absolute(x, y)
        .size(wide, high)
        .a11y_hidden()
        .cursor(Cursor::Pointer)
        .hover_passes_below()
        .wheel_passes_below()
        .on_press(move |app: &mut App, tx: &mut Tx| app.follow_link(followed.clone(), tx))
        .on_secondary_press(move |app: &mut App, at: PointerPress, _: &mut Tx| {
            app.offer_link(offered.clone(), at);
        });
    layer.push(carries(handle, Carried::Link(link), look));
}
