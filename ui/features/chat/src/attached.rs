//! What the user sent along with a message: images as they are, several in one frame, films and sounds to play, and
//! files as cards.

use crucible_kit::{Link, Place, file_sign, mosaic, split_path};
use crucible_proto::Attachment;
use crucible_theme::{font, size};
use rune::{Color, Cursor, El, Image, PointerPress, SurfaceFit, Tx, col, el, row, text};

use crate::view::Rows;

/// The corner between two parts of the same message.
pub(crate) const TIGHT: f32 = 6.0;
/// Between the parts of a message.
pub(crate) const GAP: f32 = 4.0;
/// How high one image alone gets, and how narrow it may be.
const HIGHEST: f32 = 192.0;
const NARROWEST: f32 = 24.0;
/// How wide several images are together.
const FRAME: f32 = 320.0;
const HALF: f32 = 96.0;
const CARD: f32 = 256.0;
/// The sides of a film are as 4 to 3 there. Between several there is more room.
const FILM: f32 = 0.75;
const APART: f32 = 8.0;

/// The size one image alone is shown in.
fn alone([width, height]: [f32; 2], widest: f32) -> [f32; 2] {
    let (width, height) = (width.max(1.0), height.max(1.0));
    let high = height.min(HIGHEST);
    let wide = (high * width / height).max(NARROWEST.min(width));
    let share = (widest / wide).min(1.0);
    [wide * share, high * share]
}

/// Where so many images are in their frame, and how large.
fn places(count: usize, wide: f32) -> Vec<[f32; 4]> {
    let half = (wide - 1.0) / 2.0;
    match count {
        2 => vec![[0.0, 0.0, half, HIGHEST], [half + 1.0, 0.0, half, HIGHEST]],
        3 => {
            let first = ((wide - 1.0) * 0.6).round();
            let (left, high) = (first + 1.0, (HIGHEST - 1.0) / 2.0);
            let rest = wide - left;
            vec![[0.0, 0.0, first, HIGHEST], [left, 0.0, rest, high], [left, high + 1.0, rest, high]]
        }
        _ => {
            let place = |at: usize| {
                let whole = count % 2 == 1 && at + 1 == count;
                let y = (at / 2) as f32 * (HALF + 1.0);
                [(at % 2) as f32 * (half + 1.0), y, if whole { wide } else { half }, HALF]
            };
            (0..count).map(place).collect()
        }
    }
}

impl<S: 'static> Rows<'_, S> {
    /// `words` says that a text comes below it.
    pub(crate) fn attached(&self, state: &S, all: &[Attachment], widest: f32, words: bool) -> Option<El> {
        let (images, files): (Vec<_>, Vec<_>) = all.iter().partition(|it| it.image);
        let last = |it: bool| if it { TIGHT } else { size::MESSAGE_RADIUS };
        let round = size::MESSAGE_RADIUS;
        let images = match &images[..] {
            [] => None,
            [one] => {
                let image = self.loaded(state, one);
                let size = image.as_ref().and_then(Image::intrinsic_size).unwrap_or([HIGHEST, HIGHEST]);
                let [wide, high] = alone(size, widest);
                let below = last(words || !files.is_empty());
                Some(self.image(one, image).size(wide, high).corners([round, round, below, round]))
            }
            several => {
                let wide = FRAME.min(widest);
                let places = places(several.len(), wide);
                let high = places.iter().map(|it| it[1] + it[3]).fold(0.0, f32::max);
                let parts = several.iter().zip(places).map(|(it, [x, y, wide, high])| {
                    self.image(it, self.loaded(state, it)).absolute(x, y).size(wide, high)
                });
                Some(el().key("images").size(wide, high).clip_rounded(round).children(parts))
            }
        };
        let alone =
            images.is_none() && files.iter().filter(|it| self.film(state, it, 1.0).is_some()).count() == 1;
        let wide = FRAME.min(widest);
        let wide = if alone { wide } else { ((wide - APART) / 2.0).floor() };
        let (mut films, mut sounds, mut others) = (Vec::new(), Vec::new(), Vec::new());
        for it in files {
            if let Some(film) = self.film(state, it, wide) {
                films.push(film.radius(round).clip_rounded(round));
            } else if let Some(sound) = (self.access.clip)(state, self.look, &it.path) {
                sounds.push(sound.key(it.path.clone()));
            } else {
                others.push(it);
            }
        }
        let files = others;
        let count = files.len();
        let films = (!films.is_empty()).then(|| {
            row().key("films").max_w(FRAME.min(widest)).flex_wrap().justify_end().gap(APART).children(films)
        });
        let any = images.is_some() || count > 0 || films.is_some() || !sounds.is_empty();
        let cards = files.iter().enumerate().map(|(at, it)| {
            let below = last(words && at + 1 == count);
            self.card(it).max_w(widest).corners([round, round, below, round])
        });
        any.then(|| {
            let all = col().key("attached").gap(GAP).items_end().children(images).children(films);
            all.children(sounds.into_iter().map(|it| it.w(FRAME.min(widest)))).children(cards)
        })
    }

    /// The images that a tool gave back.
    pub(crate) fn given(&self, state: &S, all: &[Attachment]) -> El {
        let images = all.iter().map(|it| {
            let image = self.loaded(state, it);
            let size = image.as_ref().and_then(Image::intrinsic_size).unwrap_or([HIGHEST, HIGHEST]);
            let [wide, high] = alone(size, FRAME.min(self.wide / 2.0));
            self.image(it, image).size(wide, high).radius(TIGHT)
        });
        row().key("images").w_full().padding(APART).gap(APART).flex_wrap().children(images)
    }

    fn film(&self, state: &S, it: &Attachment, wide: f32) -> Option<El> {
        let film = (self.access.film)(state, self.look, &it.path, [wide, (wide * FILM).round()])?;
        Some(film.key(it.path.clone()))
    }

    fn loaded(&self, state: &S, it: &Attachment) -> Option<Image> {
        (self.access.picture)(state, &it.path).filter(|it| it.error().is_none())
    }

    fn image(&self, it: &Attachment, image: Option<Image>) -> El {
        let theme = &self.look.theme;
        let edge = if theme.dark { Color::WHITE.alpha(0.12) } else { Color::BLACK.alpha(0.09) };
        let (enlarge, this) = (self.access.enlarge, it.clone());
        let (offer, path) = (self.access.offer_picture, it.path.clone());
        let place = el()
            .key(it.path.clone())
            .fill(theme.t.background.alpha(0.7))
            .border(1.0, edge)
            .role("button")
            .label(it.name.clone())
            .cursor(Cursor::Pointer)
            .focusable(true)
            // It can be dragged into the message.
            .drag_payload(it.clone())
            .drag_threshold(6.0)
            .on_press(move |state: &mut S| enlarge(state, this.clone()))
            .on_secondary_press(move |state: &mut S, at: PointerPress, _: &mut Tx| offer(state, &path, at));
        match image {
            Some(image) if image.is_ready() => place.pixels_fit(image.pixels(), SurfaceFit::Fill),
            Some(_) => place.clip_x().clip_y().child(mosaic(self.look)),
            None => {
                let name = text(it.name.clone()).font(font::TINY).color(theme.muted).truncate();
                place.center().px(8.0).child(name.shrink())
            }
        }
    }

    /// A file that the agent reads itself. A press shows it.
    fn card(&self, it: &Attachment) -> El {
        let (theme, texts) = (&self.look.theme, self.look.texts);
        let name = split_path(&it.path).1.to_owned();
        let kind = name.rsplit_once('.').map(|it| it.1).filter(|it| (1..=8).contains(&it.len()));
        let kind = kind.map_or(texts.some_file.to_owned(), str::to_uppercase);
        let (follow, place) = (self.access.follow, Place { path: it.path.clone(), line: None });
        let sign = row().key("place").size(36.0, 36.0).center().radius(size::CONTROL_RADIUS);
        let sign = sign.fill(theme.t.background.alpha(0.6)).child(file_sign(self.look, &it.path, size::ICON));
        let about = col()
            .key("about")
            .min_w(0.0)
            .grow(1.0)
            .child(text(name.clone()).key("name").font(font::UI_MEDIUM).color(theme.text).truncate())
            .child(text(kind).key("kind").font(font::SMALL).color(theme.muted).truncate());
        row()
            .key(it.path.clone())
            .w(CARD)
            .padding(8.0)
            .gap(12.0)
            .center_y()
            .fill(theme.t.message)
            .role("button")
            .label(name)
            .help(it.path.clone())
            .cursor(Cursor::Pointer)
            .focusable(true)
            .child(sign)
            .child(about)
            .on_press(move |state: &mut S, tx: &mut Tx| follow(state, Link::File(place.clone()), tx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_fill_their_frame() {
        assert_eq!(alone([400.0, 200.0], 500.0), [384.0, 192.0]);
        assert_eq!(alone([400.0, 200.0], 192.0), [192.0, 96.0]);
        assert_eq!(alone([40.0, 20.0], 500.0), [40.0, 20.0]);
        for count in 2..8 {
            let places = places(count, 321.0);
            let high = places.iter().map(|it| it[1] + it[3]).fold(0.0, f32::max);
            let covered: f32 = places.iter().map(|it| (it[2] + 1.0) * (it[3] + 1.0)).sum();
            assert_eq!((places.len(), covered), (count, 322.0 * (high + 1.0)), "{count}");
        }
    }
}
