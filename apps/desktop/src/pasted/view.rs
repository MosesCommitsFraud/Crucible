//! What stands below a message about the keys that wait: each by its name, with a card about it, and the button that
//! has all of them kept.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size};
use crucible_theme::{font, icons, size};
use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover, TextInput};

use super::{Card, NAME, PastedKey};
use crate::app::App;

/// How wide a name gets.
const WIDEST: f32 = 224.0;
const CARD: f32 = 320.0;

pub fn chips(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let keys = app.waiting_keys();
    let chips: Vec<_> = keys.iter().map(|it| chip(app, it, look, layer)).collect();
    let row = row().key("keys").w_full().px(13.0).pb(8.0).gap(6.0).flex_wrap();
    (!chips.is_empty()).then(|| row.children(chips))
}

/// Has the daemon keep all of them.
pub fn secure(app: &App, look: &Look) -> Option<El> {
    let (texts, count) = (look.texts, app.waiting_keys().len());
    let words = match count {
        0 => return None,
        1 => texts.secure_key.to_owned(),
        _ => texts.secure_keys.replacen("{}", &count.to_string(), 1),
    };
    let twice = app.waiting_keys().iter().any(|it| app.is_named_twice(it));
    let can = app.link.is_some() && !twice && !app.saves_keys();
    let button = Button::new(&words).kind(Kind::Main).size(Size::Xs).enabled(can);
    Some(button.build(look, App::secure_keys).key("secure").keeps_focus())
}

fn chip(app: &App, key: &PastedKey, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, number, twice) = (look.texts, key.number, app.is_named_twice(key));
    let card = app.pasted.card.as_ref().filter(|it| it.number == number);
    let sign = if twice { &icons::ALERT_TRIANGLE } else { &icons::KEY_ROUND };
    let button = Button::new(&key.name)
        .kind(if twice { Kind::WarningOutline } else { Kind::Outline })
        .size(Size::Xs)
        .before(icon(sign, 14.0).color(look.theme.t.warning_foreground).a11y_hidden())
        .after(&icons::CHEVRON_DOWN)
        .enabled(!app.saves_keys());
    let open = card.is_some();
    let trigger = button
        .build(look, move |app: &mut App, tx: &mut Tx| {
            app.open_key(number);
            tx.focus_when_shown(NAME, false);
        })
        .key(format!("key-{number}"))
        .max_w(WIDEST + 60.0)
        .expanded(open);
    let popover = Popover::new(format!("pasted-key-{number}"))
        .trigger(trigger)
        .label(&key.name)
        .open(open)
        .on_close(|app: &mut App| app.pasted.card = None)
        .close_on_escape(true)
        .placement(Placement::TopStart)
        .gutter(4.0)
        .padding(0.0)
        .width(CARD);
    let popover = match card {
        Some(card) if card.sure => popover.child(sure(key, look, texts.cancel)),
        Some(card) => popover.child(details(app, key, card, look, twice)),
        None => popover,
    };
    popover.build(&look.theme.kit, layer)
}

fn small(words: &str, kind: Kind) -> Button<'_> {
    Button::new(words).kind(kind).size(Size::Xs)
}

fn frame() -> El {
    col().key("card").w_full().px(12.0).py(8.0).gap(8.0)
}

/// Asks before the key gets into the conversation.
fn sure(key: &PastedKey, look: &Look, cancel: &str) -> El {
    let (texts, number) = (look.texts, key.number);
    let why = text(texts.key_in_chat).key("why").font(font::SMALL).color(look.theme.t.foreground).wrap();
    let back = small(cancel, Kind::Ghost).build(look, |app: &mut App| {
        if let Some(card) = &mut app.pasted.card {
            card.sure = false;
        }
    });
    let plain = small(texts.paste_as_is, Kind::Destructive);
    let plain = plain.build(look, move |app: &mut App, tx: &mut Tx| app.paste_plain_key(number, tx));
    let buttons = row().key("buttons").w_full().gap(4.0).justify_end();
    frame().child(why).child(buttons.child(back.key("cancel")).child(plain.key("act")))
}

fn details(app: &App, key: &PastedKey, card: &Card, look: &Look, twice: bool) -> El {
    let (t, texts, number) = (&look.theme.t, look.texts, key.number);
    let name = TextInput::new(&card.name)
        .label(texts.key_name)
        .width(None)
        .on_edit(|app: &mut App| &mut app.pasted.card.as_mut().expect("its field is shown").name)
        .on_submit(|app: &mut App, _| app.rename_key())
        .build(&look.theme.kit)
        .key(NAME)
        .h(size::STEP)
        .grow(1.0)
        .min_w(0.0);
    let rename = (card.name.text.trim() != key.name).then(|| {
        small(texts.rename, Kind::Main).enabled(app.renames_key()).build(look, App::rename_key).key("rename")
    });
    let name = row().key("name").w_full().gap(4.0).center_y().child(name).children(rename);
    let shown = if card.seen { key.value.clone() } else { hidden(&key.value) };
    let glyph = if card.seen { &icons::EYE_OFF } else { &icons::EYE };
    let says = texts.show_key.replacen("{}", &key.name, 1);
    let see = Button::sign(glyph, &says).kind(Kind::Ghost).size(Size::Xs).on(card.seen).build(
        look,
        |app: &mut App| {
            if let Some(card) = &mut app.pasted.card {
                card.seen = !card.seen;
            }
        },
    );
    let ink = t.foreground;
    let shown = text(shown).key("shown").font(look.theme.fonts.code).color(ink).wrap().wrap_anywhere();
    let value = row().key("value").w_full().gap(8.0).center_y().justify_between();
    let value = value.child(shown.min_w(0.0).shrink()).child(see.key("see"));
    let twice = twice.then(|| {
        let said = text(texts.key_twice).font(font::SMALL).color(t.warning_foreground);
        let replace = small(texts.replace_key, Kind::WarningOutline);
        let replace = replace.build(look, move |app: &mut App| app.replace_key(number)).key("replace");
        row().key("twice").w_full().gap(4.0).center_y().justify_between().child(said).child(replace)
    });
    let note = text(texts.keys_kept_apart).key("note").font(font::SMALL).color(t.muted_foreground).wrap();
    let remove = small(texts.remove, Kind::GhostDestructive);
    let remove = remove.build(look, move |app: &mut App, tx: &mut Tx| app.drop_key(number, tx));
    let plain = small(texts.paste_as_is, Kind::Outline).build(look, |app: &mut App| {
        if let Some(card) = &mut app.pasted.card {
            card.sure = true;
        }
    });
    let buttons = row().key("buttons").w_full().gap(4.0).justify_between();
    let buttons = buttons.child(remove.key("remove")).child(plain.key("plain"));
    frame().child(name).child(value).children(twice).child(note).child(buttons)
}

/// Only its end is shown, by which its owner knows it.
fn hidden(key: &str) -> String {
    let count = key.chars().count();
    let end: String = key.chars().skip(count.saturating_sub(4)).collect();
    format!("•••• •••• {end}")
}
