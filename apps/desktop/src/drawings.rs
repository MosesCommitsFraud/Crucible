//! Images from files. The words of an SVG are drawn in the letters of the app, as nothing else would draw them.

use std::path::Path;
use std::sync::Arc;

use base64::Engine;
use image::ImageEncoder;
use rune::{Image, ImageCache, ImageError, SvgRasterOptions, svg_rgba_with_options};
use sha2::{Digest, Sha256};

/// At most this large, in points and for screens this sharp.
type Most = (f32, f32);

fn is_svg(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|it| it.1.eq_ignore_ascii_case("svg"))
}

pub fn from_file(cache: &ImageCache, path: &Path, (size, scale): Most) -> Image {
    let name = path.to_string_lossy();
    if !is_svg(&name) {
        return cache.file_scaled(path, size, scale);
    }
    let changed = std::fs::metadata(path).and_then(|it| it.modified()).ok();
    let key = Sha256::digest(format!("{name}\n{changed:?}"));
    let path = path.to_owned();
    cache.fetch_keyed_scaled(key.into(), size, scale, move |most| {
        let bytes = std::fs::read(&path).map_err(|error| ImageError(error.to_string()))?;
        if bytes.len() > most {
            return Err(ImageError("it is too large".into()));
        }
        Ok(with_words(&bytes).map_or_else(|| bytes.into(), Arc::from))
    })
}

/// From the bytes of a file with this name.
pub fn from_bytes(cache: &ImageCache, name: &str, bytes: &Arc<[u8]>, (size, scale): Most) -> Image {
    if !is_svg(name) {
        return cache.load_scaled(bytes.clone(), size, scale);
    }
    let (key, bytes) = (Sha256::digest(bytes), bytes.clone());
    cache.fetch_keyed_scaled(key.into(), size, scale, move |_| {
        Ok(with_words(&bytes).map_or_else(|| bytes.clone(), Arc::from))
    })
}

/// The same drawing with its words, if it has some. It is an SVG again, since only that keeps its size.
fn with_words(svg: &[u8]) -> Option<Vec<u8>> {
    std::str::from_utf8(svg).ok().filter(|it| it.contains("<text"))?;
    // Without a size it is drawn twice as large as it is.
    let options = SvgRasterOptions::new(0).fallback_family("Inter");
    let options = crucible_theme::fonts::FILES.iter().fold(options, |all, it| all.font_bytes(*it));
    let (wide, high, dots) = svg_rgba_with_options(svg, &options).ok()?;
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png);
    encoder.write_image(&dots, wide, high, image::ExtendedColorType::Rgba8).ok()?;
    let png = base64::engine::general_purpose::STANDARD.encode(png);
    let [w, h] = [wide, high].map(|it| f64::from(it) / 2.0);
    let drawn = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><image width="{w}" height="{h}" href="data:image/png;base64,{png}"/></svg>"#
    );
    Some(drawn.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_of_a_drawing_are_drawn_and_its_size_stays() {
        let svg = |inside: &str| {
            format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="40">{inside}</svg>"#)
        };
        assert_eq!(with_words(svg("<rect width='9' height='9'/>").as_bytes()), None);
        let words = svg("<text x='4' y='30' font-family='Arial' font-size='24'>Log</text>");
        let cache = ImageCache::new(Arc::new(|| {}));
        let image = from_bytes(&cache, "a.svg", &words.into_bytes().into(), (200.0, 1.0));
        assert!(image.wait().is_ok());
        assert_eq!(image.intrinsic_size(), Some([80.0, 40.0]));
        let (.., dots) = image.pixels().to_rgba().unwrap();
        assert!(dots.chunks(4).filter(|it| it[3] > 200).count() > 50);
    }
}
