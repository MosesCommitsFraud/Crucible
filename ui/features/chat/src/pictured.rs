//! Images inside an answer, each as a file here. Everything else keeps its description.

use std::collections::HashMap;
use std::rc::Rc;

use crucible_proto::Attachment;
use rune::{Cursor, El, Image, PointerPress, Tx};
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

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn pictured(&self, state: &S, said: &str, shown: Markdown) -> Markdown {
        let access = self.access;
        let mut files: Vec<Attachment> = Vec::new();
        let mut found: HashMap<String, (usize, Image)> = HashMap::new();
        for source in sources(said) {
            let Some(file) = (access.image_at)(state, source) else { continue };
            let Some(image) = (access.picture)(state, &file.path) else { continue };
            let at = files.iter().position(|it| it.path == file.path).unwrap_or_else(|| {
                files.push(file);
                files.len() - 1
            });
            found.insert(source.to_owned(), (at, image));
        }
        if found.is_empty() {
            return shown;
        }
        let (found, files) = (Rc::new(found), Rc::new(files));
        let (edge, name) = (self.look.theme.t.border, self.look.texts.preview_named);
        let images = found.clone();
        shown.images(move |source| images.get(source).map(|it| it.1.clone())).image_frame(
            move |drawn, frame| {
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
            },
        )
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
