//! The list of what completes the word at the caret, beside the field.

use crucible_kit::Look;
use crucible_proto::{Checks, PullState};
use crucible_theme::{font, icons, size};
use rune::{El, Tx, icon, row, text};
use rune_kit::{Placement, PopupItem, PopupList};

use super::completing::Offer;
use crate::app::App;
use crate::pull::signs_of;
use crate::pull_list::filters::face;
use crate::pull_list::row::{good, violet};

const LINE: f32 = 32.0;

pub fn popup(app: &App, look: &Look, layer: &mut Vec<El>) {
    let (Some((project, begun)), Some((field, _))) = (app.completes(), app.written_field()) else { return };
    let texts = look.texts;
    let (people, known) = (begun.sign == '@', app.suggestions.known(project, begun.what(), &begun.words));
    let offers = app.completions(project, &begun);
    let nothing = match (known.asking, known.failed.is_some(), people) {
        (true, _, true) => texts.searching_users,
        (true, _, false) => texts.searching,
        (_, true, true) => texts.users_not_searched,
        (_, true, false) => texts.host_not_searched,
        (_, _, true) => texts.no_users_match,
        _ => texts.no_references_match,
    };
    let line = app.completion_line(&begun, offers.len());
    let items = offers.iter().enumerate().map(|(at, it)| item(at, it, look));
    PopupList::new("completing", field)
        .placement(Placement::BottomStart)
        .width(if people { 256.0 } else { 320.0 })
        .padding(6.0)
        .label(if people { texts.mention_user } else { texts.reference_item })
        .active((!offers.is_empty()).then_some(line))
        .empty_message(nothing)
        .items(items)
        .on_active(|app: &mut App, line| app.point_at_completion(line))
        .on_choose(|app: &mut App, line: &str, _: &mut Tx| {
            if let Ok(line) = line.parse() {
                app.complete(line);
            }
        })
        .on_close(App::close_completions)
        .build(&look.theme.kit, layer);
    // It takes presses so that none goes through, which would be read out as a button without a name.
    if let Some(surface) = layer.pop() {
        layer.push(surface.role("group"));
    }
}

fn item(at: usize, offer: &Offer, look: &Look) -> PopupItem {
    let t = &look.theme.t;
    let (sign, more) = match offer {
        Offer::Person(it) => (face(look, &it.login, 20.0), it.name.clone()),
        Offer::Reference(_, it) => (state(offer, look), it.title.clone()),
    };
    let name = match offer {
        Offer::Person(it) => it.login.clone(),
        Offer::Reference(..) => offer.written(),
    };
    let more = if more == name { String::new() } else { more };
    let said = row()
        .gap(8.0)
        .min_w(0.0)
        .center_y()
        .child(text(name.clone()).font(font::even(font::UI_MEDIUM)).color(t.foreground).truncate())
        .child(text(more.clone()).font(font::UI).color(t.muted_foreground).truncate().shrink());
    let label = if more.is_empty() { name } else { format!("{name} {more}") };
    PopupItem::new(at.to_string(), label).label_with(said).leading(sign).height(LINE)
}

fn state(offer: &Offer, look: &Look) -> El {
    let (glyph, color) = match offer.state() {
        Some((true, state)) => {
            let (glyph, color, ..) = signs_of(0, state, Checks::default(), look);
            (glyph, color)
        }
        Some((false, PullState::Open)) => (&icons::CIRCLE_DOT, good(look)),
        _ => (&icons::CIRCLE_CHECK, violet(look)),
    };
    icon(glyph, size::ICON).color(color).a11y_hidden()
}
