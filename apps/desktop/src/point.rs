//! Pointing at a part of something that is shown: a box is drawn on a picture, a page of a PDF or a page of HTML, and
//! what is said about it goes into the message together with where it is.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::Attachment;
use crucible_theme::{icons, size};
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, TextEdit, Tx, col, el, row, spacer};
use rune_kit::TextArea;

use crate::app::App;
use crate::field::chips;

const FIELD: &str = "point-comment";
/// How wide the card is, and about how high.
const CARD: [f32; 2] = [340.0, 100.0];
const APART: f32 = 8.0;
/// A smaller box was only a press.
const SMALLEST: f32 = 6.0;

/// What a box is drawn on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum On {
    Picture(Attachment),
    /// A file, and which page of it.
    Page(String, Option<usize>),
}

/// One box, from which something is said.
struct Boxed {
    on: On,
    /// Two corners, as shares of the width and the height.
    from: [f32; 2],
    to: [f32; 2],
    /// The width and the height in pixels, where that says something.
    whole: Option<[f32; 2]>,
    /// Once the button is up.
    words: Option<TextEdit>,
}

impl Boxed {
    /// Left, top, right and bottom.
    fn sides(&self) -> [f32; 4] {
        let [a, b] = [self.from, self.to];
        [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
    }
}

/// While the pointer draws boxes instead of what it does otherwise.
#[derive(Default)]
pub struct Pointing {
    boxed: Option<Boxed>,
}

impl Pointing {
    /// With a box about which something is being said, for stills.
    pub fn begun(on: On, whole: [f32; 2]) -> Self {
        let words = Some(TextEdit::new("This is too far to the left"));
        Self { boxed: Some(Boxed { on, from: [0.2, 0.25], to: [0.55, 0.5], whole: Some(whole), words }) }
    }
}

impl App {
    pub fn points(&self) -> bool {
        self.pointing.is_some()
    }

    pub fn toggle_pointing(&mut self) {
        self.pointing = if self.points() { None } else { Some(Pointing::default()) };
    }

    /// One step back: the box first, and then the pointing. Whether there was any.
    pub fn stop_pointing(&mut self) -> bool {
        let Some(it) = &mut self.pointing else { return false };
        if it.boxed.take().is_none() {
            self.pointing = None;
        }
        true
    }

    /// Where the box is, in words.
    fn boxed_in_words(&self, it: &Boxed, said: &str) -> String {
        let texts = self.spoken();
        let ([left, top, right, bottom], [wide, high]) = (it.sides(), it.whole.unwrap_or([100.0; 2]));
        let span = |from: f32, to: f32, all: f32| format!("{:.0}\u{2013}{:.0}", from * all, to * all);
        let place = match it.whole {
            Some(_) => texts.point_pixels.replace("{size}", &format!("{wide:.0}×{high:.0}")),
            None => texts.point_share.to_owned(),
        };
        let place = place.replace("{x}", &span(left, right, wide)).replace("{y}", &span(top, bottom, high));
        let what = match &it.on {
            On::Picture(it) => it.name.clone(),
            On::Page(path, None) => chips::file(&self.inside(path)),
            On::Page(path, Some(page)) => {
                let page = texts.pdf_page.replacen("{}", &(page + 1).to_string(), 1);
                format!("{} {page}", chips::file(&self.inside(path)))
            }
        };
        format!("{what} ({place}): {said}")
    }

    fn keep_point(&mut self, tx: &mut Tx) -> bool {
        let Some(it) = self.pointing.as_mut().and_then(|it| it.boxed.take()) else { return false };
        let said = it.words.as_ref().map(|it| it.text.trim().to_owned()).unwrap_or_default();
        let told = self.boxed_in_words(&it, &said);
        if let On::Picture(picture) = it.on {
            self.add(self.open, picture);
        }
        let draft = self.written_text();
        let apart = if draft.trim().is_empty() || draft.ends_with('\n') { "" } else { "\n" };
        self.rewrite(format!("{draft}{apart}{told}\n"));
        self.save();
        tx.focus_when_shown_in("composer", "input", false);
        true
    }

    fn send_point(&mut self, tx: &mut Tx) {
        if self.keep_point(tx) {
            (self.pointing, self.enlarged, self.enlarged_page) = (None, None, None);
            self.send();
        }
    }

    fn point_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        match key.key {
            Key::Escape => {
                self.stop_pointing();
            }
            Key::Enter if key.mods.shift => return false,
            Key::Enter if key.mods.ctrl || key.mods.cmd => self.send_point(tx),
            Key::Enter => {
                self.keep_point(tx);
            }
            _ => return false,
        }
        true
    }

    fn draw_box(&mut self, on: &On, whole: Option<[f32; 2]>, drag: &Drag, shown: [f32; 2], tx: &mut Tx) {
        let Some(it) = &mut self.pointing else { return };
        let at = [(drag.x / shown[0]).clamp(0.0, 1.0), (drag.y / shown[1]).clamp(0.0, 1.0)];
        match drag.phase {
            Phase::Down => {
                it.boxed = Some(Boxed { on: on.clone(), from: at, to: at, whole, words: None });
            }
            Phase::Move => {
                if let Some(it) = it.boxed.as_mut().filter(|it| it.words.is_none()) {
                    it.to = at;
                }
            }
            Phase::Up => {
                let sides = it.boxed.as_ref().map(Boxed::sides);
                let large = sides.is_some_and(|[a, b, c, d]| {
                    (c - a) * shown[0] >= SMALLEST && (d - b) * shown[1] >= SMALLEST
                });
                if drag.cancelled() || !large {
                    it.boxed = None;
                } else if let Some(it) = &mut it.boxed {
                    it.words = Some(TextEdit::new(""));
                    tx.focus_when_shown(FIELD, false);
                }
            }
        }
    }
}

/// Lies exactly over what is shown, while something is pointed at. `whole` is how large it is in pixels.
pub fn over(app: &App, look: &Look, on: On, whole: Option<[f32; 2]>, shown: [f32; 2]) -> Option<El> {
    let it = app.pointing.as_ref()?;
    let t = &look.theme.t;
    let boxed = it.boxed.as_ref().filter(|it| it.on == on);
    let sides = boxed.map(|it| {
        let [left, top, right, bottom] = it.sides();
        [left * shown[0], top * shown[1], right * shown[0], bottom * shown[1]]
    });
    let frame = sides.map(|[left, top, right, bottom]| {
        el().key("box")
            .absolute(left, top)
            .size(right - left, bottom - top)
            .radius(size::SMALL_RADIUS)
            .fill(t.primary.alpha(0.12))
            .border(2.0, t.primary)
    });
    let card = boxed.and_then(|it| it.words.as_ref()).zip(sides).map(|(words, [left, top, _, bottom])| {
        let below = bottom + APART;
        let above = top - APART - CARD[1];
        let y = if below + CARD[1] <= shown[1] || above < 0.0 { below } else { above };
        let y = y.min((shown[1] - CARD[1]).max(0.0));
        card(words, look).absolute(left.min(shown[0] - CARD[0]).max(0.0), y)
    });
    let ground = el()
        .key("point-ground")
        .absolute(0.0, 0.0)
        .size(shown[0], shown[1])
        .cursor(Cursor::Crosshair)
        .wheel_passes_below()
        .role("img")
        .label(look.texts.point_hint)
        .on_drag(move |app: &mut App, drag: &mut Drag, tx: &mut Tx| {
            app.draw_box(&on, whole, drag, shown, tx)
        });
    Some(
        el().key("pointing")
            .absolute(0.0, 0.0)
            .size(shown[0], shown[1])
            .child(ground)
            .children(frame)
            .children(card),
    )
}

fn card(words: &TextEdit, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let words = TextArea::new(words)
        .plain()
        .label(texts.cite_comment)
        .placeholder(texts.point_hint)
        .auto_grow(2, 4)
        .width(None)
        .on_edit(|app: &mut App| {
            let words = app.pointing.as_mut().and_then(|it| it.boxed.as_mut()?.words.as_mut());
            words.map_or(&mut app.list.search, |it| it)
        })
        .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| app.point_key(key, tx))
        .build(&theme.kit)
        .key(FIELD);
    let button = |said, kind| Button::new(said).kind(kind).size(Size::Xs);
    let cancel = button(texts.cancel, Kind::Ghost).build(look, |app: &mut App| {
        app.stop_pointing();
    });
    let save = button(texts.save, Kind::Outline).build(look, |app: &mut App, tx: &mut Tx| {
        app.keep_point(tx);
    });
    let send = button(texts.send, Kind::Main).build(look, |app: &mut App, tx: &mut Tx| app.send_point(tx));
    let buttons = row()
        .w_full()
        .gap(6.0)
        .child(spacer())
        .child(cancel.key("cancel"))
        .child(save.key("save"))
        .child(send.key("send"));
    col()
        .key("point-card")
        .w(CARD[0])
        .padding(APART)
        .gap(APART)
        .radius(size::MESSAGE_RADIUS)
        .fill(theme.t.popover.alpha(1.0))
        .border(1.0, theme.t.border)
        .child(words)
        .child(buttons)
}

/// Begins and ends it. It is of this kind while nothing is pointed at.
pub fn button<'a>(app: &App, look: &'a Look, idle: Kind) -> Button<'a> {
    let (texts, on) = (look.texts, app.points());
    Button::sign(&icons::SQUARE_DASHED, if on { texts.point_stop } else { texts.point_at })
        .help(if on { texts.point_stop } else { texts.point_at })
        .kind(if on { Kind::Main } else { idle })
}
