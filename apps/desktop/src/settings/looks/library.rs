//! All themes as cards, each with a ball for its light and one for its dark version.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::{Named, font, icons, size};
use rune::{Color, Cursor, El, FileDialogOptions, Icon, Tx, col, icon, row, text};

use super::preview::{ball, sample};
use crate::app::App;
use crate::reason::own;
use crate::themes::{Choice, NAME, Own, lifted};

const BETWEEN: f32 = 8.0;
/// No card is narrower where there is room for it.
const NARROWEST: f32 = 256.0;
/// A ball with the room for the ring around it.
const RING: f32 = 68.0;

/// The heading with what makes new themes.
pub fn head(look: &Look) -> El {
    let (t, texts, dark) = (&look.theme.t, look.texts, look.theme.dark);
    let words = text(texts.themes).key("title").font(font::SECTION).color(t.foreground);
    let make = Button::new(texts.create_theme)
        .size(Size::Xs)
        .glyph(&icons::PAINTBRUSH)
        .build(look, move |app: &mut App, tx: &mut Tx| {
            app.new_theme(dark);
            tx.focus(NAME, false);
        })
        .key("create");
    let add = Button::new(texts.add_theme)
        .size(Size::Xs)
        .glyph(&icons::PLUS)
        .build(look, |_: &mut App, tx: &mut Tx| {
            tx.open_file(file(), |app: &mut App, chosen, _| match chosen {
                Ok(Some(path)) => app.import_theme(&path),
                Ok(None) => {}
                Err(error) => app.problem = Some(own(&error)),
            });
        })
        .key("add");
    row()
        .key("head")
        .w_full()
        .min_h(44.0)
        .pt(20.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .justify_between()
        .flex_wrap()
        .child(words)
        .child(row().key("buttons").gap(8.0).child(make).child(add))
}

fn file() -> FileDialogOptions {
    FileDialogOptions { filters: vec![("JSON".into(), vec!["json".into()])], ..Default::default() }
}

pub fn cards(app: &App, look: &Look, room: f32) -> El {
    let named = Named::ALL.map(|it| (Choice::Named(it), None));
    let mine = app.themes.own.iter().map(|it| (Choice::Own(it.id), Some(it)));
    let all: Vec<_> = named.into_iter().chain(mine).collect();
    let columns = (((room + BETWEEN) / (NARROWEST + BETWEEN)) as usize).clamp(1, all.len());
    let wide = ((room - (columns - 1) as f32 * BETWEEN) / columns as f32 * 64.0).floor() / 64.0;
    let rows = all.chunks(columns).enumerate().map(|(at, line)| {
        let cards = line.iter().map(|(choice, own)| card(app, look, *choice, *own).w(wide));
        row().key(format!("row-{at}")).w_full().gap(BETWEEN).children(cards)
    });
    col().key("cards").w_full().gap(BETWEEN).children(rows)
}

fn card(app: &App, look: &Look, choice: Choice, own: Option<&Own>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (name, dark) = (app.themes.name(choice, texts), look.theme.dark);
    let halves = [false, true].map(|dark| sample(app, choice, dark).map(|it| (dark, it)));
    let both = halves.iter().flatten().count() == 2;
    let help = match (both, halves[0].is_some()) {
        (true, _) => texts.theme_for_both,
        (_, true) => texts.theme_for_light,
        _ => texts.theme_for_dark,
    };
    let balls = halves.into_iter().flatten().map(|(dark, it)| {
        let on = app.theme_of(dark) == choice;
        let said = if dark { texts.use_theme_dark } else { texts.use_theme_light };
        let round = row()
            .key(if dark { "dark" } else { "light" })
            .size(RING, RING)
            .radius(RING / 2.0)
            .center()
            .role("radio")
            .label(said.replace("{}", &name))
            .checked(on)
            .help(if dark { texts.theme_for_dark } else { texts.theme_for_light })
            .focusable(true)
            .focus_ring(2.0, -5.0, look.focus)
            .cursor(Cursor::Pointer)
            .child(ball(look, it, dark))
            .on_press(move |app: &mut App| app.choose_half(choice, dark));
        if !on {
            return round.hover_scale(1.05);
        }
        round.border(2.0, t.ring).child(badge(look, if dark { &icons::MOON } else { &icons::SUN }))
    });
    let words = text(name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate().shrink();
    let act = |glyph: &'static Icon, said: &str, help: &'static str, kind: Kind| {
        Button::sign(glyph, &said.replace("{}", &name)).help(help).kind(kind).size(Size::Xs).face(look)
    };
    let copy = act(&icons::COPY, texts.duplicate_named, texts.duplicate_theme, Kind::Ghost)
        .key("copy")
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.copy_theme(choice, dark, texts);
            tx.focus(NAME, false);
        });
    let changes = own.into_iter().flat_map(|own| {
        let (id, file_name) = (own.id, Some(own.file_name()));
        let edit = act(&icons::PEN_LINE, texts.edit_named, texts.edit_theme, Kind::Ghost)
            .key("edit")
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.edit_theme(id, dark);
                tx.focus(NAME, false);
            });
        let export = act(&icons::UPLOAD, texts.export_named, texts.export_theme, Kind::Ghost)
            .key("export")
            .on_press(move |_: &mut App, tx: &mut Tx| {
                let options = FileDialogOptions { file_name: file_name.clone(), ..file() };
                tx.save_file(options, move |app: &mut App, chosen, _| match chosen {
                    Ok(Some(path)) => app.export_theme(id, &path, texts),
                    Ok(None) => {}
                    Err(error) => app.problem = Some(crate::reason::own(&error)),
                });
            });
        let remove = act(&icons::TRASH, texts.remove_named, texts.remove_theme, Kind::GhostDestructive)
            .key("remove")
            .on_press(move |app: &mut App| app.themes.deleting = Some(id));
        [edit, export, remove]
    });
    let foot = row()
        .key("foot")
        .w_full()
        .h(45.0)
        .px(13.0)
        .pt(8.0)
        .pb(13.0)
        .gap(8.0)
        .center_y()
        .child(row().grow(1.0).min_w(0.0).child(words))
        .child(row().key("acts").gap(4.0).child(copy).children(changes));
    let share = |it: Color, share: f32| it.alpha(it.a * share);
    col()
        .key(match choice {
            Choice::Named(it) => format!("{it:?}"),
            Choice::Own(id) => id.to_string(),
        })
        .radius(size::CARD_RADIUS)
        .fill(share(t.card, 0.6))
        .border(1.0, share(t.border, 0.7))
        .hover_fill(share(t.accent, 0.1))
        .role("button")
        .label(texts.use_theme.replace("{}", &name))
        .help(help)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .cursor(Cursor::Pointer)
        .child(row().key("balls").w_full().h(81.0).pt(13.0).gap(10.0).center().children(balls))
        .child(foot)
        .on_press(move |app: &mut App| app.choose_theme(choice))
}

/// The sign on the ball of the version that is in use.
fn badge(look: &Look, glyph: &'static Icon) -> El {
    let t = &look.theme.t;
    lifted(row())
        .key("badge")
        .absolute(RING - 22.0, RING - 22.0)
        .size(20.0, 20.0)
        .radius(10.0)
        .fill(t.background)
        .border(1.0, t.border.alpha(t.border.a * 0.7))
        .center()
        .child(icon(glyph, 12.0).color(t.foreground))
        .a11y_hidden()
}
