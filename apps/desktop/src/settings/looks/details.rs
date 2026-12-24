//! What the card with the details of a thread shows.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::icons;
use rune::{El, row};
use rune_kit::{Menu, Placement};

use crate::app::App;
use crate::info::items::{Item, choices};
use crate::settings::lines::{held, line_with, put_back};

const BUTTON: f32 = 160.0;

pub fn line(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let shown = Item::ALL.into_iter().filter(|it| app.settings.details.has(*it)).count();
    let count = |said: &str| {
        said.replacen("{}", &shown.to_string(), 1).replacen("{}", &Item::ALL.len().to_string(), 1)
    };
    let (count, said) = (count(texts.details_shown), count(texts.details_shown_said));
    let button = Button::new(&count)
        .after(&icons::CHEVRON_DOWN)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .said(&said)
        .face(look)
        .w(BUTTON)
        .justify_between();
    let menu = Menu::new("thread-details-items")
        .label(texts.show_in_details)
        .trigger(button)
        .placement(Placement::BottomEnd)
        .open_state(&app.details.chooser, |app: &mut App| &mut app.details.chooser);
    let menu = choices(app, menu, look).build(&look.theme.kit, layer);
    let shape = Button::new(texts.customize).kind(Kind::Outline).size(Size::Sm);
    let shape = shape.build(look, App::shape_details).key("shape");
    let reset = (!app.has_usual_details()).then(|| put_back(look, |app, _| app.reset_details()));
    line_with(look, texts.info, Some(texts.details_detail), reset)
        .key("thread-details")
        .child(held(look, row().gap(8.0).child(menu).child(shape)))
}
