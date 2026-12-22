//! Puts what was drawn into the file of an image.

use std::io::{Cursor, Error, Result};
use std::sync::Arc;

use crucible_proto::Attachment;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{FilterType, overlay, resize};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};

/// Width, height and colours of what lies over an image.
pub type Layer = (u32, u32, Arc<[u8]>);

const QUALITY: u8 = 92;

/// The name of the new image, and its bytes.
pub fn paint(over: &Attachment, (wide, high, rgba): &Layer) -> Result<(String, Vec<u8>)> {
    let mut read = ImageReader::open(&over.path)?.with_guessed_format()?;
    read.no_limits();
    let format = read.format();
    let mut read = read.into_decoder().map_err(Error::other)?;
    let turned = read.orientation().map_err(Error::other)?;
    let mut whole = DynamicImage::from_decoder(read).map_err(Error::other)?;
    whole.apply_orientation(turned);
    let mut whole = whole.into_rgba8();
    let layer = RgbaImage::from_raw(*wide, *high, rgba.to_vec()).ok_or_else(|| Error::other("no layer"))?;
    let size = whole.dimensions();
    let layer =
        if layer.dimensions() == size { layer } else { resize(&layer, size.0, size.1, FilterType::Triangle) };
    overlay(&mut whole, &layer, 0, 0);
    let mut data = Vec::new();
    if format == Some(ImageFormat::Jpeg) {
        let whole = DynamicImage::from(whole).into_rgb8();
        JpegEncoder::new_with_quality(&mut data, QUALITY).encode_image(&whole).map_err(Error::other)?;
        return Ok((over.name.clone(), data));
    }
    whole.write_to(&mut Cursor::new(&mut data), ImageFormat::Png).map_err(Error::other)?;
    let stem = over.name.rsplit_once('.').map_or(over.name.as_str(), |it| it.0);
    Ok((format!("{stem}.png"), data))
}

#[cfg(test)]
mod tests {
    use image::{Rgba, load_from_memory};

    use super::*;

    #[test]
    fn what_is_drawn_lies_over_the_image() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("shot.gif");
        RgbaImage::from_pixel(8, 4, Rgba([0, 0, 255, 255])).save(&path).unwrap();
        let image =
            Attachment { name: "shot.gif".into(), path: path.to_string_lossy().into_owned(), image: true };
        let mut layer = RgbaImage::new(8, 4);
        layer.put_pixel(2, 1, Rgba([255, 0, 0, 255]));
        let (name, data) = paint(&image, &(8, 4, layer.into_raw().into())).unwrap();
        let drawn = load_from_memory(&data).unwrap().into_rgba8();
        assert_eq!((name.as_str(), drawn.dimensions()), ("shot.png", (8, 4)));
        assert_eq!((drawn.get_pixel(2, 1).0, drawn.get_pixel(3, 1).0), ([255, 0, 0, 255], [0, 0, 255, 255]));
        assert!(paint(&image, &(3, 3, Vec::new().into())).is_err());
    }
}
