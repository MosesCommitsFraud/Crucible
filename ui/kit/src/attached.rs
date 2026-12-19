//! What is attached to a message.

use crucible_theme::{font, icons, size};
use rune::{El, Image, SurfaceFit, el, icon, row, text};

use crate::{Look, split_path};

/// How wide an image may get in relation to its height.
const WIDEST: f32 = 2.4;

/// An image of this height. It is square until it is loaded, and only its name if it cannot be.
pub fn picture(look: &Look, name: &str, image: Option<&Image>, height: f32) -> El {
    let Some(image) = image.filter(|it| it.error().is_none()) else { return file(look, name) };
    let ratio = image.intrinsic_size().map_or(1.0, |[width, height]| width / height.max(1.0));
    let size = [height * ratio.clamp(0.5, WIDEST), height];
    framed(look, name, image, size)
}

/// As large as it fits in this space, but no larger than it is.
pub fn full(look: &Look, name: &str, image: &Image, [width, height]: [f32; 2]) -> El {
    let [wide, high] = image.intrinsic_size().unwrap_or([width, height]).map(|it| it.max(1.0));
    let scale = (width / wide).min(height / high).min(1.0);
    framed(look, name, image, [wide * scale, high * scale])
}

fn framed(look: &Look, name: &str, image: &Image, [width, height]: [f32; 2]) -> El {
    el().size(width, height)
        .radius(size::CONTROL_RADIUS)
        .clip_rounded(size::CONTROL_RADIUS)
        .fill(look.theme.code)
        .border(1.0, look.theme.line)
        .role("img")
        .label(name)
        .help(name)
        .pixels_fit(image.pixels(), SurfaceFit::Fill)
}

/// A file that the agent reads itself, by its name.
pub fn file(look: &Look, path: &str) -> El {
    let name = split_path(path).1;
    row()
        .h(size::ROW)
        .px(8.0)
        .gap(6.0)
        .max_w(260.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .border(1.0, look.theme.line)
        .help(path)
        .child(icon(&icons::FILE_TEXT, 14.0).color(look.theme.muted).a11y_hidden())
        .child(text(name.to_owned()).font(font::SMALL).color(look.theme.text).truncate().shrink())
}
