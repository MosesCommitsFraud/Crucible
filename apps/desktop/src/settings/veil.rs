//! Something that may be on somebody else's screen, such as whose account it is. It is read only after a press.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{Cursor, El, TextStyle, el, row, text};

use crate::app::App;

/// `words` are what it is called while it is hidden, and what a press does then and afterwards.
pub fn veiled(
    look: &Look,
    said: &str,
    shown: bool,
    words: [&'static str; 3],
    act: impl Fn(&mut App) + 'static,
) -> El {
    /// How far the veil goes beyond the letters.
    const BEYOND: f32 = 3.0;
    const STYLE: TextStyle = TextStyle { size: 11.0, line_height: 16.0, ..font::CODE };
    let [hidden, show, hide] = words;
    let letters = if shown { said.to_owned() } else { scrambled(said) };
    let wide = rune::text::measure(&letters, &[], STYLE, None).0.ceil();
    let letters = text(letters).key("words").font(STYLE).color(look.theme.t.muted_foreground);
    let veil = (!shown).then(|| {
        let veil = el().key("veil").absolute(-BEYOND, -BEYOND).size(wide + 2.0 * BEYOND, 16.0 + 2.0 * BEYOND);
        veil.backdrop_blur(4.0).a11y_hidden()
    });
    row()
        .key("account")
        .min_h(size::TARGET)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(if shown { said } else { hidden }.to_owned())
        .help(if shown { hide } else { show })
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(row().child(letters.a11y_hidden()).children(veil))
        .on_press(act)
}

/// Letters as long as the name, that say nothing about it.
fn scrambled(name: &str) -> String {
    const LETTERS: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut state =
        name.bytes().fold(0x811c_9dc5_u32, |it, byte| (it ^ u32::from(byte)).wrapping_mul(0x0100_0193));
    let letter = |it: char| {
        if matches!(it, '@' | '.' | '-' | '_') {
            return it;
        }
        state = (state ^ (state >> 13)).wrapping_mul(0x85eb_ca6b);
        state = (state ^ (state >> 16)).wrapping_mul(0xc2b2_ae35);
        char::from(LETTERS[state as usize % LETTERS.len()])
    };
    name.chars().map(letter).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hidden_name_says_nothing_but_how_long_it_is() {
        let hidden = scrambled("anna.b@example.org");
        assert_eq!(hidden.len(), "anna.b@example.org".len());
        assert!(!hidden.contains("anna") && hidden.contains('@'), "{hidden}");
        assert_eq!(hidden, scrambled("anna.b@example.org"));
    }
}
