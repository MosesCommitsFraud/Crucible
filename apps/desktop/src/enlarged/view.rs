//! How an image over the whole window is drawn.

use crucible_kit::{Button, Kind, Look, Size, file, framed, spinner};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, Drag, El, Icon, Image, Key, KeyEvent, MagnifyEvent, Phase, PointerPress, Tx, col, el, row,
    text,
};
use rune_kit::{Dialog, DialogMetrics};

use super::{Enlarged, draw};
use crate::afar::{Here, OPENED};
use crate::app::App;
use crate::point::{self, On};
use crate::previews::{is_film, large};

/// How much of the window stays visible around an image.
const AROUND: [f32; 2] = [0.92, 0.86];
const BESIDE: f32 = 96.0;
const ABOVE_AND_BELOW: f32 = 160.0;
const STEP: f32 = 40.0;
/// Further than this the pointer does not press, it moves something.
const STILL: f32 = 4.0;

pub fn dialog(app: &App, look: &Look, (wide, high): (f32, f32), layer: &mut Vec<El>) {
    let Some(it) = &app.enlarged else { return };
    let high = high - look.bar;
    let panel = [wide * AROUND[0], high * 0.92];
    let most = [panel[0] - BESIDE, (high * AROUND[1]).min(high - ABOVE_AND_BELOW)].map(|it| it.max(1.0));
    let film = is_film(&it.image().path);
    let image = if film { None } else { app.enlarged_picture(&it.image().path) };
    let ready = image.as_ref().filter(|it| it.error().is_none());
    let natural = ready.and_then(Image::intrinsic_size).map(|it| it.map(|it| it.max(1.0)));
    let fitted = natural.map(|[w, h]| {
        let fit = (most[0] / w).min(most[1] / h).min(1.0);
        [w * fit, h * fit]
    });
    let shown = match (ready, natural, fitted) {
        (Some(image), Some(natural), Some(fitted)) => picture(app, look, it, image, natural, fitted, most),
        (Some(_), ..) => el().size(most[0].min(320.0), 200.0),
        _ if matches!(app.here(&it.image().path, None, OPENED), Some(Here::Coming(..))) => {
            let turns = spinner(look, 20.0, Color::WHITE);
            el().key("coming").size(most[0].min(320.0), 200.0).center().role("status").child(turns)
        }
        _ => film
            .then(|| large(app, look, &it.image().path, most))
            .flatten()
            .unwrap_or_else(|| missing(look, it)),
    };
    let tools = natural.and_then(|it| draw::tools(app, look, it));
    let shown = col().key("shown").gap(8.0).items_center().children(tools).child(shown).child(below(
        app,
        look,
        it,
        natural.is_some(),
    ));
    let ground = el().key("ground").absolute(0.0, 0.0).size(panel[0], panel[1]).a11y_hidden();
    let ground = ground.on_press(|app: &mut App| {
        if app.enlarged.as_ref().is_some_and(|it| it.drawing.is_none()) {
            app.enlarged = None;
        }
    });
    let several = it.images.len() > 1;
    let step = |key: &str, glyph, said, x: f32, on: bool| {
        round(look, glyph, said)
            .key(key)
            .fill(Color::TRANSPARENT)
            .border(0.0, Color::TRANSPARENT)
            .hover_fill(Color::WHITE.alpha(0.1))
            .absolute(x, (panel[1] - SIDE) / 2.0)
            .on_press(move |app: &mut App| app.enlarged.iter_mut().for_each(|it| it.step(on)))
    };
    let away = if it.drawing.is_some() { look.texts.leave_drawing } else { look.texts.close_image };
    let body = el()
        .size(panel[0], panel[1])
        .child(ground)
        .children(several.then(|| step("before", &icons::CHEVRON_LEFT, look.texts.image_before, 0.0, false)))
        .child(col().key("middle").absolute(0.0, 0.0).size(panel[0], panel[1]).center().child(shown))
        .children(
            several
                .then(|| step("next", &icons::CHEVRON_RIGHT, look.texts.image_next, panel[0] - SIDE, true)),
        )
        .child(
            round(look, &icons::X, away)
                .key("away")
                .absolute(panel[0] - SIDE, 0.0)
                .on_press(|app: &mut App| app.close_enlarged()),
        )
        .children(natural.and_then(|it| draw::painted(app, it)));
    let mut kit = look.theme.kit.clone();
    kit.elevation.overlay = Vec::new();
    kit.c.scrim = Color::BLACK.alpha(0.75);
    kit.metrics.dialog = Some(DialogMetrics {
        radius: 0.0,
        fill: Some(Color::TRANSPARENT),
        border_width: 0.0,
        ..DialogMetrics::kit(&kit)
    });
    let theme = look.theme.clone();
    Dialog::new("enlarged", it.image().name.clone())
        .layer_margin(0.0)
        .open(true)
        .width(panel[0])
        .height(panel[1])
        .header(false)
        .on_close(App::close_enlarged)
        .on_key(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| {
            let drawn = natural.is_some_and(|it| draw::key(app, key, &theme, it, tx));
            let points = natural.is_some()
                && key.mods == rune::Mods::default()
                && matches!(&key.key, Key::Text(it) if it.eq_ignore_ascii_case("p"))
                && app.enlarged.as_ref().is_some_and(|it| it.drawing.is_none());
            if points && !drawn {
                app.toggle_pointing();
                return true;
            }
            drawn || app.enlarged.as_mut().is_some_and(|it| pressed(it, key, fitted, most))
        })
        .child(body)
        .build(&kit, layer);
}

const SIDE: f32 = 32.0;

fn round(look: &Look, glyph: &'static Icon, said: &str) -> El {
    Button::sign(glyph, said).kind(Kind::Glass).help(said).face(look)
}

fn pressed(it: &mut Enlarged, key: &KeyEvent, fitted: Option<[f32; 2]>, room: [f32; 2]) -> bool {
    if it.drawing.is_some() || key.mods != rune::Mods::default() {
        return false;
    }
    let several = it.images.len() > 1;
    let Some(fitted) = fitted else {
        // One that is missing or still comes can be left all the same.
        match &key.key {
            Key::Left if several => it.step(false),
            Key::Right if several => it.step(true),
            _ => return false,
        }
        return true;
    };
    let over = |side: usize| fitted[side] * it.zoom > room[side];
    match &key.key {
        Key::Left if over(0) => it.move_by([-STEP, 0.0], fitted, room),
        Key::Right if over(0) => it.move_by([STEP, 0.0], fitted, room),
        Key::Up if over(1) => it.move_by([0.0, -STEP], fitted, room),
        Key::Down if over(1) => it.move_by([0.0, STEP], fitted, room),
        Key::Left if several => it.step(false),
        Key::Right if several => it.step(true),
        Key::Text(said) => match said.as_str() {
            "+" | "=" => it.zoom_to(it.zoom * 1.5, None, fitted, room),
            "-" => it.zoom_to(it.zoom / 1.5, None, fitted, room),
            "0" => it.zoom_to(1.0, None, fitted, room),
            _ => return false,
        },
        _ => return false,
    }
    true
}

fn picture(
    app: &App,
    look: &Look,
    it: &Enlarged,
    image: &Image,
    natural: [f32; 2],
    fitted: [f32; 2],
    room: [f32; 2],
) -> El {
    let name = &it.image().name;
    if it.drawing.is_some() {
        let shown = framed(look, name, image, fitted);
        return el()
            .key("image")
            .size(fitted[0], fitted[1])
            .child(shown)
            .children(draw::over(app, look, natural, fitted));
    }
    // A box is drawn on all of it.
    if app.points() {
        let on = On::Picture(it.image().clone());
        return el()
            .key("image")
            .size(fitted[0], fitted[1])
            .child(framed(look, name, image, fitted))
            .children(point::over(app, look, on, Some(natural), fitted));
    }
    let whole = fitted.map(|side| side * it.zoom);
    let seen = [whole[0].min(room[0]), whole[1].min(room[1])];
    let cursor = if it.zoom > 1.0 { Cursor::Grab } else { Cursor::Pointer };
    el().key("image")
        .size(seen[0], seen[1])
        .radius(size::CONTROL_RADIUS)
        .clip_rounded(size::CONTROL_RADIUS)
        .cursor(cursor)
        .focusable(true)
        .role("img")
        .label(look.texts.zoomable_image.replacen("{}", name, 1))
        .child(framed(look, name, image, whole).absolute(-it.moved[0], -it.moved[1]).a11y_hidden())
        .on_drag(move |app: &mut App, drag: &mut Drag, _: &mut Tx| {
            let Some(it) = &mut app.enlarged else { return };
            let still = drag.dx.hypot(drag.dy) <= STILL;
            match drag.phase {
                Phase::Down => it.from = it.moved,
                Phase::Up if still && !drag.cancelled() => {
                    let next = if it.zoom > 1.0 { 1.0 } else { 2.0 };
                    it.zoom_to(next, Some([drag.x, drag.y]), fitted, room);
                }
                _ if still => {}
                _ => {
                    it.moved = [it.from[0] - drag.dx, it.from[1] - drag.dy];
                    it.keep_in(fitted, room);
                }
            }
        })
        .on_magnify(move |app: &mut App, pinch: MagnifyEvent, _: &mut Tx| {
            if let Some(it) = &mut app.enlarged {
                it.zoom_to(it.zoom * (1.0 + pinch.delta), Some([pinch.x, pinch.y]), fitted, room);
            }
            true
        })
        .on_secondary_press(|app: &mut App, at: PointerPress, _: &mut Tx| {
            if let Some(path) = app.enlarged.as_ref().map(|it| it.image().path.clone()) {
                app.offer_picture(&path, at);
            }
        })
}

fn missing(look: &Look, it: &Enlarged) -> El {
    col()
        .key("missing")
        .role("alert")
        .size(512.0, 192.0)
        .gap(12.0)
        .center()
        .radius(size::CONTROL_RADIUS)
        .fill(Color::BLACK)
        .border(1.0, look.theme.t.border)
        .child(text(look.texts.image_missing).font(font::UI).color(Color::WHITE).wrap())
        .child(file(look, &it.image().name))
}

fn small<'a>(glyph: &'static Icon, said: &'a str, on: bool) -> Button<'a> {
    Button::sign(glyph, said).kind(Kind::Glass).size(Size::Micro).sign_size(12.0).help(said).enabled(on)
}

/// Its name, and what can be done with it.
fn below(app: &App, look: &Look, it: &Enlarged, there: bool) -> El {
    let texts = look.texts;
    let mut said = it.image().name.clone();
    if it.images.len() > 1 {
        said += &format!(" ({}/{})", it.at + 1, it.images.len());
    }
    let saving = it.drawing.as_ref().is_some_and(|it| it.saving);
    let draws = (it.own && there).then(|| {
        small(&icons::PENCIL, texts.draw_on_image, !saving)
            .build(look, |app: &mut App| {
                if app.enlarged.as_ref().is_some_and(|it| it.drawing.is_some()) {
                    return app.close_enlarged();
                }
                app.enlarged.iter_mut().for_each(|it| it.drawing = Some(super::Drawing::default()));
            })
            .key("draw-on-it")
    });
    let adds = (!it.own && there && app.elsewhere().is_none()).then(|| {
        small(&icons::MESSAGE_SQUARE_PLUS, texts.add_to_chat, true)
            .build(look, |app: &mut App, tx: &mut Tx| app.attach_enlarged(tx))
            .key("add-it")
    });
    let points = (there && it.drawing.is_none()).then(|| {
        point::button(app, look, Kind::Glass)
            .size(Size::Micro)
            .sign_size(12.0)
            .build(look, App::toggle_pointing)
            .key("point-at-it")
    });
    row()
        .key("caption")
        .gap(6.0)
        .center_y()
        .child(text(said).key("name").font(font::SMALL).color(Color::WHITE.alpha(0.8)).truncate())
        .children(points)
        .children(draws)
        .children(adds)
}
