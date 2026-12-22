//! Sound and film, with what they are played by.

use std::path::Path;

use crucible_kit::{Button, Kind, Look, Size, split_path};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, El, Icon, Key, KeyEvent, Player, PlayerState, SurfaceFit, TextStyle, Tx, Waker, col, el,
    icon, row, spacer, text,
};
use rune_kit::headless::Slider;

use crate::app::App;

/// The widest a film and a player of sound are.
const FILM: f32 = 1024.0;
const SOUND: f32 = 576.0;
/// How high the player of sound is.
const PLAYER: f32 = 54.0;
/// The rail of the volume, and how much room there has to be for it.
const VOLUME: f32 = 56.0;
const ROOMY: f32 = 360.0;
const KNOB: f32 = 12.0;
const RAIL: f32 = 4.0;

pub struct Clip {
    player: Player,
    /// Where the knob is held, until it is let go.
    held: Option<f64>,
    /// What was drawn last: the time in tenths, and whether it could be played.
    drawn: (u64, PlayerState),
    /// How wide the rail for the time is, which only shows once it is laid out.
    wide: f32,
    path: std::path::PathBuf,
    waker: Option<Waker>,
}

impl Clip {
    pub fn open(path: &Path, sound: bool, waker: Option<&Waker>) -> Self {
        let player = if sound { Player::audio(path.to_owned()) } else { Player::file(path) };
        player.set_muted(false);
        if let Some(waker) = waker {
            player.set_waker(waker.clone());
        }
        player.preload();
        let (path, waker) = (path.to_owned(), waker.cloned());
        Self { player, held: None, drawn: (0, PlayerState::Loading), wide: 0.0, path, waker }
    }

    pub fn plays(&self) -> bool {
        self.player.is_playing() && self.player.state() != PlayerState::Ended
    }

    /// Whether it is at another place than when this was asked before.
    pub fn moved(&mut self) -> bool {
        let now = ((self.player.time() * 10.0) as u64, self.player.state());
        std::mem::replace(&mut self.drawn, now.clone()) != now
    }

    fn turn(&mut self) {
        if self.plays() { self.player.pause() } else { self.player.play() }
    }

    fn go_to(&mut self, seconds: f64, done: bool) {
        self.held = (!done).then_some(seconds);
        if done { self.player.seek(seconds) } else { self.player.seek_fast(seconds) }
    }

    fn try_again(&mut self) {
        *self = Self::open(&self.path, self.player.is_audio(), self.waker.as_ref());
    }
}

/// What a control does to the open clip.
fn on(act: impl Fn(&mut Clip) + 'static) -> impl Fn(&mut App) + 'static {
    move |app: &mut App| {
        if let Some(clip) = app.previews.clip() {
            act(clip);
        }
    }
}

pub fn view(clip: &Clip, path: &str, look: &Look, room: f32) -> El {
    let name = split_path(path).1;
    if matches!(clip.player.state(), PlayerState::Failed(_)) {
        return failed(clip, name, look);
    }
    if clip.player.is_audio() { sound(clip, name, look, room) } else { film(clip, name, look, room) }
}

fn sound(clip: &Clip, name: &str, look: &Look, room: f32) -> El {
    const AROUND: f32 = 24.0;
    let t = &look.theme.t;
    let wide = (room - 2.0 * AROUND).clamp(size::TARGET, SOUND);
    let inks = Inks { ink: t.foreground, rail: t.muted_foreground.alpha(0.35), over: t.accent };
    let player = row()
        .key("player")
        .size(wide, PLAYER)
        .px(10.0)
        .gap(4.0)
        .center_y()
        .radius(PLAYER / 2.0)
        .fill(t.foreground.alpha(0.06))
        .role("group")
        .label(name.to_owned())
        .child(turn(clip, look, &inks))
        .child(time(clip, &inks))
        .child(rail(clip, look, &inks).grow(1.0))
        .children(volume(clip, look, &inks, wide));
    col().key("sound").w_full().grow(1.0).min_h(0.0).padding(AROUND).center().child(player)
}

/// The controls lie over the lower end of the picture, and go away while it plays and nobody points at it.
fn film(clip: &Clip, name: &str, look: &Look, room: f32) -> El {
    const AROUND: f32 = 16.0;
    let (wide, high) = clip.player.natural_size().map_or((16.0, 9.0), |(x, y)| (x as f32, y as f32));
    let known = clip.player.natural_size().is_some();
    let most = (room - 2.0 * AROUND).clamp(size::TARGET, FILM);
    // No larger than it is, but large enough for its controls.
    let wide_most = if known { wide.max(320.0).min(most) } else { most };
    let inks = Inks { ink: Color::WHITE, rail: Color::WHITE.alpha(0.3), over: Color::WHITE.alpha(0.15) };
    let first = row()
        .key("first")
        .w_full()
        .gap(4.0)
        .center_y()
        .child(turn(clip, look, &inks))
        .child(time(clip, &inks))
        .child(spacer())
        .children(volume(clip, look, &inks, most));
    let measure = clip.held.is_some() || !clip.plays();
    let controls = col()
        .key("controls")
        .w_full()
        .px(12.0)
        .pt(24.0)
        .pb(8.0)
        .gradient(Color::BLACK.alpha(0.0), Color::BLACK.alpha(0.7))
        .child(first)
        .child(rail(clip, look, &inks).w_full());
    let controls = if measure { controls } else { controls.group_opacity(0.0, 1.0) };
    let picture = el()
        .key("picture")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .video(&clip.player, SurfaceFit::Fit)
        .cursor(Cursor::Pointer)
        .label(turning(clip, look).1)
        .on_press(on(Clip::turn));
    let frame = col()
        .key("film")
        .aspect_fit(wide / high)
        .max_w(wide_most)
        .fill(Color::BLACK)
        .hover_group()
        .role("group")
        .label(name.to_owned())
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| by_key(app, key))
        .child(picture)
        .child(spacer())
        .child(controls);
    col().key("films").w_full().grow(1.0).min_h(0.0).padding(AROUND).center().child(frame)
}

/// The arrows lead on and back wherever the keyboard is in a film.
fn by_key(app: &mut App, key: &KeyEvent) -> bool {
    let by = match key.key {
        Key::Left => -5.0,
        Key::Right => 5.0,
        _ => return false,
    };
    let Some(clip) = app.previews.clip() else { return false };
    let end = clip.player.duration().unwrap_or(f64::INFINITY);
    clip.go_to((clip.player.time() + by).clamp(0.0, end), true);
    true
}

struct Inks {
    ink: Color,
    rail: Color,
    over: Color,
}

fn press(key: &'static str, glyph: &'static Icon, said: &str, look: &Look, inks: &Inks) -> El {
    row()
        .key(key)
        .size(32.0, 32.0)
        .center()
        .radius(16.0)
        .cursor(Cursor::Pointer)
        .hover_fill(inks.over)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .role("button")
        .label(said.to_owned())
        .help(said.to_owned())
        .child(icon(glyph, 18.0).color(inks.ink).a11y_hidden())
}

/// What a press does, with its sign.
fn turning(clip: &Clip, look: &Look) -> (&'static Icon, &'static str) {
    if clip.plays() { (&icons::PAUSE, look.texts.clip_pause) } else { (&icons::PLAY, look.texts.action_play) }
}

fn turn(clip: &Clip, look: &Look, inks: &Inks) -> El {
    let (glyph, said) = turning(clip, look);
    press("turn", glyph, said, look, inks).on_press(on(Clip::turn))
}

/// Minutes and seconds, and hours only where there are some.
fn clock(seconds: f64) -> String {
    let all = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes}:{seconds:02}") }
}

fn at(clip: &Clip) -> f64 {
    clip.held.unwrap_or_else(|| clip.player.time())
}

fn time(clip: &Clip, inks: &Inks) -> El {
    let said = format!("{} / {}", clock(at(clip)), clock(clip.player.duration().unwrap_or(0.0)));
    let style = font::even(TextStyle::new(12.0, 400.0).lh(16.0));
    row().key("time").px(4.0).child(text(said).font(style).color(inks.ink))
}

/// Where the clip is, over all of the room.
fn rail(clip: &Clip, look: &Look, inks: &Inks) -> El {
    let end = clip.player.duration().filter(|it| *it > 0.0);
    let now = at(clip).min(end.unwrap_or(0.0));
    let slider = Slider::new_f64("rail", now)
        .range_f64(0.0..=end.unwrap_or(1.0))
        .keyboard_step_f64(5.0)
        .knob_size(KNOB)
        .label(look.texts.clip_time)
        .value_text(clock(now))
        .content(face((now / end.unwrap_or(1.0)) as f32, clip.wide.max(size::TARGET), inks, look))
        .on_change_f64(|app: &mut App, seconds, done| {
            if let Some(clip) = app.previews.clip() {
                clip.go_to(seconds, done);
            }
        })
        .build();
    row().key("whole").min_w(0.0).shrink().h(size::TARGET).child(slider).on_layout(
        |app: &mut App, [_, _, wide, _]| {
            if let Some(clip) = app.previews.clip() {
                clip.wide = wide;
            }
        },
    )
}

fn face(way: f32, wide: f32, inks: &Inks, look: &Look) -> El {
    let high = size::TARGET;
    let knob = way.clamp(0.0, 1.0) * (wide - KNOB);
    let bar = |wide: f32| el().absolute(0.0, (high - RAIL) / 2.0).size(wide, RAIL).radius(RAIL / 2.0);
    el().size(wide, high)
        .cursor(Cursor::Pointer)
        .radius(6.0)
        .focus_ring(2.0, 0.0, look.focus)
        .child(bar(wide).key("all").fill(inks.rail))
        .child(bar(knob + KNOB / 2.0).key("way").fill(inks.ink))
        .child(
            el().key("knob")
                .absolute(knob, (high - KNOB) / 2.0)
                .size(KNOB, KNOB)
                .radius(KNOB / 2.0)
                .fill(inks.ink),
        )
}

/// Nothing for a film without sound.
fn volume(clip: &Clip, look: &Look, inks: &Inks, wide: f32) -> Option<El> {
    if clip.player.has_sound() == Some(false) {
        return None;
    }
    let muted = clip.player.muted();
    let (glyph, said) = if muted {
        (&icons::VOLUME_X, look.texts.clip_unmute)
    } else {
        (&icons::VOLUME_2, look.texts.clip_mute)
    };
    let mute = press("mute", glyph, said, look, inks)
        .on_press(on(move |clip: &mut Clip| clip.player.set_muted(!muted)));
    let loud = if muted { 0.0 } else { clip.player.volume() };
    let slider = (wide >= ROOMY).then(|| {
        Slider::new("volume", loud)
            .range(0.0..=1.0)
            .keyboard_step(0.1)
            .knob_size(KNOB)
            .label(look.texts.clip_volume)
            .value_text(format!("{} %", (loud * 100.0).round()))
            .content(face(loud, VOLUME, inks, look))
            .on_change(|app: &mut App, loud, _| {
                if let Some(clip) = app.previews.clip() {
                    clip.player.set_volume(loud);
                    clip.player.set_muted(loud == 0.0);
                }
            })
            .build()
    });
    Some(row().key("loud").gap(4.0).center_y().child(mute).children(slider))
}

fn failed(clip: &Clip, name: &str, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let again = |said: &str, kind: Kind, size: Size| {
        Button::new(said).kind(kind).size(size).build(look, on(Clip::try_again)).key("again")
    };
    let page = col().key("failed").w_full().grow(1.0).min_h(0.0).padding(16.0).center().gap(12.0);
    if clip.player.is_audio() {
        let style = TextStyle::new(12.0, 400.0).lh(20.0);
        let said = text(texts.clip_no_sound).font(style).color(t.destructive).wrap();
        return page.role("alert").child(said).child(again(texts.try_again, Kind::Outline, Size::Xs));
    }
    let said = row()
        .w_full()
        .justify_center()
        .gap(6.0)
        .center_y()
        .child(icon(&icons::ALERT_TRIANGLE, 14.0).color(t.muted_foreground).a11y_hidden())
        .child(
            text(format!("{} · {name}", texts.clip_no_film))
                .font(font::UI)
                .color(t.muted_foreground)
                .wrap()
                .min_w(0.0)
                .shrink(),
        );
    let card = col()
        .key("card")
        .aspect_fit(16.0 / 9.0)
        .max_w(FILM)
        .center()
        .gap(12.0)
        .padding(16.0)
        .radius(size::CARD_RADIUS)
        .border(1.0, t.border.alpha(t.border.a * 0.4))
        .fill(t.muted.alpha(t.muted.a * 0.4))
        .role("alert")
        .child(said)
        .child(again(texts.clip_film_again, Kind::Secondary, Size::Sm));
    page.child(card)
}
