//! What stands in the place of a file while it is brought here from another computer, and if that fails.

use crucible_kit::{Button, Kind, Look, Size, file, no_preview, placeholder, spinner};
use crucible_theme::font;
use rune::{El, col, row, text};

use crate::afar::Here;
use crate::app::App;
use crate::reason::said;
use crate::storage::bytes;

/// In place of the open file.
pub fn view(look: &Look, there: &Here) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    match there {
        Here::Large => placeholder(look, texts.file_large),
        Here::Failed(failure) => {
            let again = Button::new(texts.try_again).kind(Kind::Outline).size(Size::Sm);
            let again = again.build(look, |app: &mut App| app.afar.try_again()).key("again");
            no_preview(look, &said(failure, texts)).child(col().pt(12.0).child(again))
        }
        Here::Coming(got, all) => {
            // What comes at once needs no numbers.
            let far = (*got > 0).then(|| {
                let far = texts.loaded_of.replacen("{}", &bytes(*got, texts), 1);
                text(far.replacen("{}", &bytes(*all, texts), 1)).font(font::SMALL).color(t.muted_foreground)
            });
            let all = col().key("coming").w_full().grow(1.0).center().gap(12.0);
            all.role("status")
                .label(texts.file_loading)
                .child(spinner(look, 20.0, t.muted_foreground))
                .children(far)
        }
        Here::At(_) => col(),
    }
}

/// In place of a film or a sound in the conversation.
pub fn coming(look: &Look, name: &str) -> El {
    let turns = spinner(look, 14.0, look.theme.t.muted_foreground);
    row().key("coming").w_full().gap(8.0).center_y().child(file(look, name)).child(turns)
}
