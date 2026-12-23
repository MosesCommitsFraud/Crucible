//! All themes as cards: those that come with Crucible as a small window, and those of the user with a ball for their
//! light and one for their dark version.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::{Named, font, icons, size};
use rune::{Color, Cursor, El, FileDialogOptions, Icon, Tx, col, el, icon, row, text};

use super::preview::{ball, sample, window};
use super::variants;
use crate::app::App;
use crate::settings::Brightness;
use crate::themes::{Adding, Choice, FIELD, NAME, Own, json, lifted};

const BETWEEN: f32 = 8.0;
/// No card is narrower where there is room for it.
const NARROWEST: f32 = 256.0;
/// How high a small window on a card is, and how far it stays from its edge.
const HIGH: f32 = 124.0;
const AROUND: f32 = 8.0;
/// The line with the name.
const FOOT: f32 = 45.0;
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
        .build(look, |app: &mut App, tx: &mut Tx| {
            app.themes.adding = Some(Adding::default());
            tx.focus(FIELD, false);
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

/// First those without colour, then those over a picture, then the user's.
pub fn cards(app: &App, look: &Look, room: f32) -> El {
    let texts = look.texts;
    let columns = (((room + BETWEEN) / (NARROWEST + BETWEEN)) as usize).max(1);
    let base = [(false, texts.base_light), (true, texts.base_dark)];
    let base = base.map(|(dark, name)| (Choice::Named(Named::Crucible), dark, name));
    let pictures = Named::ALL.into_iter().filter(|it| it.picture().is_some());
    let pictures: Vec<_> = pictures.map(|it| (Choice::Named(it), true, it.name())).collect();
    let shown = |all: &[(Choice, bool, &str)], columns: usize| {
        rows(all, columns, room, |(choice, dark, name), wide| seen(app, look, (*choice, *dark), name, wide))
    };
    let base = shown(&base, columns.min(2));
    let pictures = shown(&pictures, columns);
    let mine = app.themes.groups();
    let mine = (!mine.is_empty()).then(|| {
        let rows = rows(&mine, columns, room, |group, wide| match group.as_slice() {
            [own] => card(app, look, own),
            group => variants::card(app, look, group, wide),
        });
        part(look, "mine", texts.own_themes, rows)
    });
    col()
        .key("cards")
        .w_full()
        .gap(20.0)
        .child(part(look, "base", texts.base_themes, base))
        .child(part(look, "pictures", texts.picture_themes, pictures))
        .children(mine)
}

/// Cards that belong together, below what they have in common.
fn part(look: &Look, key: &'static str, name: &'static str, rows: Vec<El>) -> El {
    let name = text(name).key("about").font(font::SMALL_MEDIUM).color(look.theme.t.muted_foreground);
    col().key(key).w_full().gap(BETWEEN).child(row().px(16.0).child(name)).children(rows)
}

/// Cards in lines of so many, each as wide as the others.
fn rows<T>(all: &[T], columns: usize, room: f32, card: impl Fn(&T, f32) -> El) -> Vec<El> {
    let wide = ((room - (columns - 1) as f32 * BETWEEN) / columns as f32 * 64.0).floor() / 64.0;
    let line = |(at, line): (usize, &[T])| {
        let cards = line.iter().map(|it| card(it, wide).w(wide));
        row().key(format!("row-{at}")).w_full().gap(BETWEEN).children(cards)
    };
    all.chunks(columns).enumerate().map(line).collect()
}

/// A theme that comes with Crucible in one version, as the window looks in it.
fn seen(app: &App, look: &Look, (choice, dark): (Choice, bool), name: &str, wide: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    // Of a window that is always light, only the light theme is in use.
    let used = match app.settings.brightness {
        Brightness::System => true,
        Brightness::Light => !dark,
        Brightness::Dark => dark,
    };
    let on = used && app.theme_of(dark) == choice;
    let samples: Vec<_> = sample(app, choice, dark).into_iter().collect();
    let small = window(app, look, (wide - 2.0 * AROUND, HIGH), &samples);
    let key = match (choice, dark) {
        (Choice::Named(Named::Crucible), true) => "Dark".into(),
        (Choice::Named(Named::Crucible), false) => "Light".into(),
        (Choice::Named(it), _) => format!("{it:?}"),
        (Choice::Own(id), _) => id.to_string(),
    };
    let help = if dark { texts.theme_for_dark } else { texts.theme_for_light };
    let signs =
        on.then(|| badge(look, dark, 12.0)).into_iter().chain([copy(look, choice, dark, name)]).collect();
    let foot = foot(look, name, signs);
    let card = shell(look, key, texts.use_theme.replace("{}", name), help)
        .role("radio")
        .checked(on)
        .child(col().w_full().px(AROUND).pt(AROUND).child(small))
        .child(foot)
        .on_press(move |app: &mut App, tx: &mut Tx| app.pick_theme(choice, Some(dark), tx));
    if !on {
        return card;
    }
    let high = AROUND + HIGH + FOOT;
    let ring = el().absolute(0.0, 0.0).size(wide, high).radius(size::CARD_RADIUS).border(2.0, t.ring);
    card.child(ring.a11y_hidden())
}

/// One of the user's.
fn card(app: &App, look: &Look, own: &Own) -> El {
    let choice = Choice::Own(own.id);
    let (t, texts) = (&look.theme.t, look.texts);
    let name = app.themes.name(choice, texts);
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
            .on_press(move |app: &mut App, tx: &mut Tx| app.pick_theme(choice, Some(dark), tx));
        if !on {
            return round.hover_scale(1.05);
        }
        round.border(2.0, t.ring).child(badge(look, dark, 12.0).absolute(RING - 22.0, RING - 22.0))
    });
    let balls = row().key("balls").w_full().h(81.0).pt(13.0).gap(10.0).center().children(balls);
    let foot = foot(look, &name, acts(look, own, &name, None));
    shell(look, own.id.to_string(), texts.use_theme.replace("{}", &name), help)
        .child(balls)
        .child(foot)
        .on_press(move |app: &mut App, tx: &mut Tx| app.pick_theme(choice, None, tx))
}

/// A card without what is in it.
pub fn shell(look: &Look, key: String, said: String, help: &'static str) -> El {
    let t = &look.theme.t;
    let share = |it: Color, share: f32| it.alpha(it.a * share);
    col()
        .key(key)
        .radius(size::CARD_RADIUS)
        .fill(share(t.card, 0.6))
        .border(1.0, share(t.border, 0.7))
        .hover_fill(share(t.accent, 0.1))
        .role("button")
        .label(said)
        .help(help)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .cursor(Cursor::Pointer)
}

pub fn foot(look: &Look, name: &str, acts: Vec<El>) -> El {
    let words = text(name.to_owned()).key("name").font(font::UI_MEDIUM).color(look.theme.t.foreground);
    row()
        .key("foot")
        .w_full()
        .h(FOOT)
        .px(13.0)
        .pt(8.0)
        .pb(13.0)
        .gap(8.0)
        .center_y()
        .child(row().grow(1.0).min_w(0.0).child(words.truncate().shrink()))
        .child(row().key("acts").gap(4.0).center_y().children(acts))
}

fn act(look: &Look, glyph: &'static Icon, said: String, help: &'static str, kind: Kind) -> El {
    Button::sign(glyph, &said).help(help).kind(kind).size(Size::Xs).face(look)
}

/// Begins a theme of the user's with these colours.
fn copy(look: &Look, choice: Choice, dark: bool, name: &str) -> El {
    let texts = look.texts;
    act(look, &icons::COPY, texts.duplicate_named.replace("{}", name), texts.duplicate_theme, Kind::Ghost)
        .key("copy")
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.copy_theme(choice, dark, texts);
            tx.focus(NAME, false);
        })
}

/// What can be done with a theme of the user's. `whole` is what its collection is called, if there are others in it.
pub fn acts(look: &Look, own: &Own, name: &str, whole: Option<&str>) -> Vec<El> {
    let (texts, dark) = (look.texts, look.theme.dark);
    let act = |glyph, said, help, kind| act(look, glyph, said, help, kind);
    let named = |said: &str| said.replace("{}", name);
    let copy = copy(look, Choice::Own(own.id), dark, name);
    let (id, file_name) = (own.id, Some(own.file_name()));
    let edit = act(&icons::PEN_LINE, named(texts.edit_named), texts.edit_theme, Kind::Ghost)
        .key("edit")
        .on_press(move |app: &mut App, tx: &mut Tx| {
            app.edit_theme(id, dark);
            tx.focus(NAME, false);
        });
    let export = act(&icons::THEME_EXPORT, named(texts.export_named), texts.export_theme, Kind::Ghost)
        .key("export")
        .on_press(move |_: &mut App, tx: &mut Tx| {
            let options = FileDialogOptions { file_name: file_name.clone(), ..json() };
            tx.save_file(options, move |app: &mut App, chosen, _| match chosen {
                Ok(Some(path)) => app.export_theme(id, &path, texts),
                Ok(None) => {}
                Err(error) => app.problem = Some(crate::reason::own(&error)),
            });
        });
    let (said, help) = match whole {
        None => (named(texts.remove_named), texts.remove_theme),
        Some(whole) => (texts.remove_themes_of.replace("{}", whole), texts.remove_themes),
    };
    let remove = act(&icons::TRASH, said, help, Kind::GhostDestructive)
        .key("remove")
        .on_press(move |app: &mut App| app.ask_to_remove(id));
    vec![copy, edit, export, remove]
}

/// The sign on the ball of the version that is in use.
pub fn badge(look: &Look, dark: bool, sign: f32) -> El {
    let t = &look.theme.t;
    let side = if sign < 12.0 { 16.0 } else { 20.0 };
    lifted(row())
        .key("badge")
        .size(side, side)
        .radius(side / 2.0)
        .fill(t.background)
        .border(1.0, t.border.alpha(t.border.a * 0.7))
        .center()
        .child(icon(if dark { &icons::MOON } else { &icons::SUN }, sign).color(t.foreground))
        .a11y_hidden()
}
