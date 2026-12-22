//! Images, films and sounds inside an answer, each as a file here. Everything else keeps its description.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crucible_proto::Attachment;
use rune::{Cursor, El, Image, ImageCache, PointerPress, Tx};
use rune_kit::Markdown;

use crate::view::Rows;

/// How wide and high one gets.
const MOST: f32 = 480.0;

/// Where the images of a text are, in their order.
fn sources(said: &str) -> impl Iterator<Item = &str> {
    said.match_indices("](").filter_map(|(at, _)| {
        let open = said[..at].rfind('[')?;
        let rest = &said[at + 2..];
        let end = match rest.strip_prefix('<') {
            Some(rest) => return said[..open].ends_with('!').then(|| rest.split('>').next()).flatten(),
            None => rest.find(|it: char| it == ')' || it.is_whitespace())?,
        };
        said[..open].ends_with('!').then_some(&rest[..end])
    })
}

/// Stands where a film or a sound will be drawn, since Markdown only knows images.
fn stand_in() -> Image {
    thread_local!(static EMPTY: Image = ImageCache::new(Arc::new(|| {})).rgba(1, 1, vec![0; 4]));
    EMPTY.with(Image::clone)
}

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn pictured(&self, state: &S, said: &str, shown: Markdown) -> Markdown {
        let access = self.access;
        let mut files: Vec<Attachment> = Vec::new();
        let mut found: HashMap<String, (usize, Image)> = HashMap::new();
        let mut clips: HashMap<String, Vec<El>> = HashMap::new();
        for source in sources(said) {
            if let Some(clip) = (access.clip)(state, self.look, source) {
                clips.entry(source.to_owned()).or_default().push(clip);
                continue;
            }
            let Some(file) = (access.image_at)(state, source) else { continue };
            let Some(image) = (access.picture)(state, &file.path) else { continue };
            let at = files.iter().position(|it| it.path == file.path).unwrap_or_else(|| {
                files.push(file);
                files.len() - 1
            });
            found.insert(source.to_owned(), (at, image));
        }
        if found.is_empty() && clips.is_empty() {
            return shown;
        }
        let (found, files) = (Rc::new(found), Rc::new(files));
        let (edge, name) = (self.look.theme.t.border, self.look.texts.preview_named);
        let images = found.clone();
        let clips = Rc::new(RefCell::new(clips));
        let played = clips.clone();
        let image = move |source: &str| match images.get(source) {
            Some(it) => Some(it.1.clone()),
            None => played.borrow().contains_key(source).then(stand_in),
        };
        shown.images(image).image_frame(move |drawn, frame| {
            if let Some(clips) = clips.borrow_mut().get_mut(frame.src) {
                return clips.pop().unwrap_or(drawn);
            }
            let Some((at, _)) = found.get(frame.src) else { return drawn };
            let [wide, high] = frame.image.intrinsic_size().unwrap_or([MOST, MOST]);
            let (all, at, path) = (files.clone(), *at, files[*at].path.clone());
            let said = if frame.alt.trim().is_empty() { &files[at].name } else { frame.alt };
            framed(drawn, wide * (MOST / wide).min(MOST / high).min(1.0))
                .border(1.0, edge.alpha(edge.a * 0.4))
                .help(path.clone())
                .label(name.replacen("{}", said, 1))
                .on_press(move |state: &mut S| (access.enlarge_one_of)(state, all.to_vec(), at))
                .on_secondary_press(move |state: &mut S, at: PointerPress, _: &mut Tx| {
                    (access.offer_picture)(state, &path, at);
                })
        })
    }
}

fn framed(drawn: El, wide: f32) -> El {
    drawn.max_w(wide).radius(8.0).cursor(Cursor::ZoomIn).role("button").focusable(true)
}

#[cfg(test)]
mod tests {
    use super::sources;

    #[test]
    fn only_images_are_found() {
        let said = "See [a](a.png), ![b](out/b.png), ![c c](<c c.png>) and ![](d.png \"D\").";
        assert_eq!(sources(said).collect::<Vec<_>>(), ["out/b.png", "c c.png", "d.png"]);
    }
}
