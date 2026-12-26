//! Images and files that were given to messages. They are kept beside the database, since what was pasted is nowhere else
//! and other files may change or go.

use std::collections::HashSet;
use std::io::{Cursor, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use crucible_agent::prompt::media;
use crucible_proto::{Attachment, Failure, FailureKind, ItemId, Reason, Reply};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage};

/// Providers refuse more than this, and then the whole conversation may be stuck.
const SIDE: u32 = 2000;
const BYTES: usize = 3_500_000;
/// What is kept as it is where the user wants that.
const WHOLE: usize = 10 * 1024 * 1024;
/// Against images that are small as a file and huge in memory.
const MEMORY: u64 = 512 * 1024 * 1024;
/// How much of a name is kept, in letters.
const LONGEST: usize = 80;
/// And in bytes. The id stands before it, and Linux takes 255 for both.
const BYTES_OF_NAME: usize = 200;
/// How long one is kept that no message has. It may still belong to a draft.
const GRACE: Duration = Duration::from_secs(30 * 24 * 60 * 60);

#[derive(Clone)]
pub struct Attachments {
    folder: PathBuf,
}

impl Attachments {
    pub fn new(folder: PathBuf) -> Self {
        Self { folder }
    }

    /// Takes an image, smaller if some providers would not take it like this, or if `whole` only if none would.
    /// With `file` also what is none, as it is.
    pub async fn keep(
        &self,
        name: String,
        bytes: Vec<u8>,
        whole: bool,
        file: bool,
    ) -> Result<Reply, Failure> {
        let folder = self.folder.clone();
        let kept = tokio::task::spawn_blocking(move || {
            let unlike = if file { Some(bytes.clone()) } else { None };
            let (bytes, end, image) = match (fitting(bytes, whole), unlike) {
                (Some((bytes, kind)), _) => (bytes, format!(".{kind}"), true),
                (None, Some(bytes)) => (bytes, format!("-{}", plain(&name)), false),
                (None, None) => return Err(Reason::NoImage.into()),
            };
            let path = folder.join(format!("{}{end}", ItemId::new()));
            write(&folder, &path, &bytes)
                .map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))?;
            let path = path.to_str().context("this path has no text").map(str::to_owned);
            let path = path.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?;
            Ok(Reply::Attached { attachment: Attachment { name, path, image } })
        });
        kept.await.map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))?
    }

    /// Removes old ones that are not in `used`.
    pub fn tidy(&self, used: &HashSet<String>) -> Result<usize> {
        let entries = match std::fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(0),
            Err(error) => return Err(error.into()),
        };
        let mut count = 0;
        for entry in entries {
            let entry = entry?;
            let found = entry.metadata()?;
            let old = found.modified()?.elapsed().is_ok_and(|it| it > GRACE);
            let used = entry.path().to_str().is_none_or(|it| used.contains(it));
            if found.is_file() && old && !used {
                std::fs::remove_file(entry.path())?;
                count += 1;
            }
        }
        Ok(count)
    }
}

/// A name that every system takes. The agent sees it, and its end says what the file is.
fn plain(name: &str) -> String {
    let fine = |it: char| if it.is_alphanumeric() || "-_.".contains(it) { it } else { '-' };
    let mut bytes = 0;
    let fits = |it: &char| {
        bytes += it.len_utf8();
        bytes <= BYTES_OF_NAME
    };
    let name: String = name.chars().rev().take(LONGEST).take_while(fits).map(fine).collect();
    name.chars().rev().collect::<String>().trim_end_matches('.').to_owned()
}

fn write(folder: &Path, path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::create_dir_all(folder).with_context(|| format!("could not create {}", folder.display()))?;
    std::fs::write(path, bytes).with_context(|| format!("could not write {}", path.display()))
}

/// The image as providers take it, and how its file ends. `None` if it is none.
fn fitting(bytes: Vec<u8>, whole: bool) -> Option<(Vec<u8>, &'static str)> {
    let kind = media(&bytes)?.strip_prefix("image/")?;
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), ImageFormat::from_extension(kind)?);
    let mut limits = Limits::default();
    limits.max_alloc = Some(MEMORY);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let (width, height) = decoder.dimensions();
    let turned = decoder.orientation().ok()?;
    // Also decodes one that stays as it is: what is broken should be refused here, and not by the provider.
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    let fits = width.max(height) <= SIDE && bytes.len() <= BYTES;
    if fits || whole && bytes.len() <= WHOLE {
        return Some((bytes, kind));
    }
    image.apply_orientation(turned);
    if width.max(height) > SIDE {
        image = image.resize(SIDE, SIDE, FilterType::CatmullRom);
    }
    let mut smaller = Cursor::new(Vec::new());
    if kind != "jpeg" {
        image.write_to(&mut smaller, ImageFormat::Png).ok()?;
        if smaller.get_ref().len() <= BYTES {
            return Some((smaller.into_inner(), "png"));
        }
        smaller = Cursor::new(Vec::new());
    }
    JpegEncoder::new_with_quality(&mut smaller, 85).encode_image(&on_white(&image)).ok()?;
    Some((smaller.into_inner(), "jpeg"))
}

/// JPEG cannot be transparent, and would show black there.
fn on_white(image: &DynamicImage) -> RgbImage {
    let image = image.to_rgba8();
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let [r, g, b, a] = image.get_pixel(x, y).0.map(u32::from);
        Rgb([r, g, b].map(|it| ((it * a + 255 * (255 - a)) / 255) as u8))
    })
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::time::SystemTime;

    use image::{Rgba, RgbaImage};

    use super::*;

    fn png(width: u32, height: u32, pixel: impl Fn(u32, u32) -> Rgba<u8>) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let image = RgbaImage::from_fn(width, height, pixel);
        DynamicImage::from(image).write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn a_name_fits_every_system() {
        assert_eq!(plain("notes: day 1.txt"), "notes--day-1.txt");
        assert_eq!(plain("../../a\\b."), "..-..-a-b");
        assert_eq!(plain(&("x".repeat(200) + ".txt")).len(), LONGEST);
        let long = plain(&("語".repeat(100) + ".txt"));
        assert!(long.len() == 199 && long.ends_with("語.txt"), "{}", long.len());
    }

    #[test]
    fn images_become_small_enough() {
        let small = png(20, 10, |_, _| Rgba([1, 2, 3, 255]));
        assert_eq!(fitting(small.clone(), false), Some((small.clone(), "png")));
        let (wide, kind) = fitting(png(4000, 10, |_, _| Rgba([1, 2, 3, 0])), false).unwrap();
        let wide = image::load_from_memory(&wide).unwrap();
        assert_eq!((kind, wide.width(), wide.height()), ("png", 2000, 5));
        // Nothing repeats, so it does not get smaller as a PNG.
        let noise = |x: u32, y: u32| {
            let it = (x * 2000 + y).wrapping_mul(2_654_435_761).rotate_left(7).wrapping_mul(1_597_334_677);
            Rgba([(it >> 24) as u8, (it >> 16) as u8, (it >> 8) as u8, 255])
        };
        let (bytes, kind) = fitting(png(1200, 1200, noise), false).unwrap();
        assert!(kind == "jpeg" && bytes.len() <= BYTES, "{kind}, {}", bytes.len());

        assert_eq!(fitting(b"no image".to_vec(), false), None);
        assert_eq!(fitting(small[..small.len() / 2].to_vec(), false), None);
    }

    #[test]
    fn images_stay_as_they_are_where_that_is_wanted() {
        let wide = png(4000, 10, |_, _| Rgba([1, 2, 3, 255]));
        assert_eq!(fitting(wide.clone(), true), Some((wide, "png")));
        assert_eq!(fitting(b"no image".to_vec(), true), None);
    }

    #[test]
    fn what_is_transparent_becomes_white() {
        let image = RgbaImage::from_fn(2, 1, |x, _| Rgba([0, 0, 0, if x == 0 { 0 } else { 255 }]));
        let image = on_white(&image.into());
        assert_eq!((image.get_pixel(0, 0).0, image.get_pixel(1, 0).0), ([255; 3], [0; 3]));
    }

    #[test]
    fn only_old_images_that_nobody_uses_go() {
        let folder = tempfile::tempdir().unwrap();
        let attachments = Attachments::new(folder.path().join("attachments"));
        assert_eq!(attachments.tidy(&HashSet::new()).unwrap(), 0);
        let path = |name: &str| folder.path().join("attachments").join(name);
        for name in ["used", "old", "new"] {
            write(&path(""), &path(name), b"").unwrap();
        }
        for name in ["used", "old"] {
            let file = File::options().write(true).open(path(name)).unwrap();
            file.set_modified(SystemTime::now() - 2 * GRACE).unwrap();
        }
        let used = HashSet::from([path("used").to_str().unwrap().to_owned()]);
        assert_eq!(attachments.tidy(&used).unwrap(), 1);
        assert_eq!(["used", "old", "new"].map(|it| path(it).exists()), [true, false, true]);
    }
}
