//! What is written in a font looks like this. The page is the one of DevBench, see tools/licenses.toml.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

use crucible_kit::{Look, Texts, spinner};
use rune::{El, Family, ScrollSpec, TextStyle, Tx, Waker, col, text};

use crate::typefaces::lasting;

/// Larger files are not read.
const MOST: u64 = 10 * 1024 * 1024;
const SIZES: [f32; 5] = [12.0, 16.0, 24.0, 40.0, 64.0];
const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ\nabcdefghijklmnopqrstuvwxyz\n0123456789 !?&@#%(){}[]";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Unread,
    Large,
    Broken,
}

impl Why {
    fn said(self, texts: &Texts) -> &'static str {
        match self {
            Self::Unread => texts.font_unread,
            Self::Large => texts.font_large,
            Self::Broken => texts.font_broken,
        }
    }
}

/// How heavy the letters are, and what they are called by.
type Face = (&'static str, f32);

pub struct Font {
    bytes: Receiver<Result<Arc<[u8]>, Why>>,
    face: Option<Result<Face, Why>>,
}

impl Font {
    pub fn open(path: &Path, waker: Option<&Waker>) -> Self {
        let (send, bytes) = channel();
        let (path, waker) = (path.to_owned(), waker.cloned());
        std::thread::spawn(move || {
            let _ = send.send(read(&path));
            if let Some(waker) = waker {
                waker();
            }
        });
        Self { bytes, face: None }
    }

    /// Whether it has arrived just now.
    pub fn arrived(&mut self, tx: &mut Tx) -> bool {
        let Ok(bytes) = self.bytes.try_recv() else { return false };
        self.face = Some(bytes.and_then(|bytes| {
            let heavy = weight(&bytes).unwrap_or(400.0);
            let name = tx.add_font(bytes).into_iter().next().ok_or(Why::Broken)?;
            Ok((lasting(&name), heavy))
        }));
        true
    }
}

fn read(path: &Path) -> Result<Arc<[u8]>, Why> {
    if path.metadata().map_err(|_| Why::Unread)?.len() > MOST {
        return Err(Why::Large);
    }
    std::fs::read(path).map(Into::into).map_err(|_| Why::Unread)
}

/// Without it the letters would be drawn by the usual weight of a font with the same name.
fn weight(bytes: &[u8]) -> Option<f32> {
    let two = |at: usize| Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let four = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    // Packed fonts begin otherwise, and collections hold several.
    if !matches!(bytes.get(..4)?, [0, 1, 0, 0] | b"OTTO" | b"true") {
        return None;
    }
    let mut tables = (0..usize::from(two(4)?)).map(|it| 12 + it * 16);
    let table = four(tables.find(|it| bytes.get(*it..it + 4) == Some(b"OS/2"))? + 8)?;
    two(table + 4).map(f32::from).filter(|it| (1.0..=1000.0).contains(it))
}

pub fn view(font: &Font, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (name, weight) = match font.face {
        None => {
            return col().key("font").w_full().grow(1.0).center().child(spinner(
                look,
                16.0,
                t.muted_foreground,
            ));
        }
        Some(Err(why)) => return super::unseen(look, &texts.save_to_open.replacen("{}", why.said(texts), 1)),
        Some(Ok(face)) => face,
    };
    let line = |said: &str, size: f32, high: f32| {
        let style = TextStyle { family: Family::Named(name), ..TextStyle::new(size, weight).lh(size * high) };
        text(said.to_owned()).font(style).color(t.foreground).wrap().wrap_anywhere()
    };
    let samples = SIZES.map(|size| {
        let small = TextStyle { size: 12.0, line_height: 16.0, ..look.theme.fonts.code };
        let said = text(format!("{size} px")).font(small).color(t.foreground.alpha(0.6));
        col().key(format!("sample-{size}")).w_full().gap(8.0).child(said).child(line(
            texts.font_sample,
            size,
            1.4,
        ))
    });
    let page = col()
        .key("page")
        .w_full()
        .padding(32.0)
        .gap(24.0)
        .child(line(texts.font_preview, 40.0, 1.2).key("title").role("heading"))
        .child(line(LETTERS, 24.0, 1.4).key("letters"))
        .children(samples);
    col().key("font").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(page)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weight_stands_in_the_font() {
        assert_eq!(weight(b"no font at all"), None);
        // Regular, Medium and SemiBold, then Regular, Bold and Italic of the other one.
        let weights: Vec<_> = crucible_theme::fonts::FILES.iter().filter_map(|it| weight(it)).collect();
        assert_eq!(weights, [400.0, 500.0, 600.0, 400.0, 700.0, 400.0]);
    }
}
