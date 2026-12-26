//! Sound and film, with what they are played by: among the files, in the conversation and over the whole window.

use std::path::Path;
use std::rc::Rc;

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
/// How wide and high a film gets in the conversation, and how wide a player of sound.
const TALK: f32 = 480.0;
const HEARD: f32 = 400.0;
const KNOB: f32 = 12.0;
const RAIL: f32 = 4.0;
/// How fast a clip can play, in the order in which presses go through them.
const SPEEDS: [f32; 6] = [1.0, 1.25, 1.5, 2.0, 0.5, 0.75];

/// Where a clip is shown, which is how its controls find it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Whose {
    File,
    /// In the conversation, by its path.
    Talk(Rc<str>),
}

pub struct Clip {
    whose: Whose,
    player: Player,
    /// Where the knob is held, until it is let go.
    held: Option<f64>,
    /// How loud it was last, before it was silent.
    loud: f32,
    /// What was drawn last: the time in tenths, and whether it could be played.
    drawn: (u64, PlayerState),
    /// How wide the rail for the time is, which only shows once it is laid out.
    wide: f32,
    /// It is drawn over the whole screen, so its other place has no controls.
    pub full: bool,
    path: std::path::PathBuf,
    waker: Option<Waker>,
}

impl Clip {
    pub fn open(whose: Whose, path: &Path, sound: bool, waker: Option<&Waker>) -> Self {
        let player = if sound { Player::audio(path.to_owned()) } else { Player::file(path) };
        player.set_muted(false);
        if let Some(waker) = waker {
            player.set_waker(waker.clone());
        }
        player.preload();
        let (path, waker) = (path.to_owned(), waker.cloned());
        let drawn = (0, PlayerState::Loading);
        Self { whose, player, held: None, loud: 1.0, drawn, wide: 0.0, full: false, path, waker }
    }

    pub fn plays(&self) -> bool {
        self.player.is_playing() && self.player.state() != PlayerState::Ended
    }

    /// Whether it is at another place than when this was asked before.
    pub fn moved(&mut self) -> bool {
        let now = ((self.player.time() * 10.0) as u64, self.player.state());
        std::mem::replace(&mut self.drawn, now.clone()) != now
    }

    /// Whether it is known how large it is, or that it cannot be played.
    #[cfg(debug_assertions)]
    pub fn is_known(&self) -> bool {
        self.player.natural_size().is_some() || matches!(self.player.state(), PlayerState::Failed(_))
    }

    pub fn play(&self) {
        self.player.play();
    }

    pub fn pause(&self) {
        self.player.pause();
    }

    fn turn(&mut self) {
        if self.plays() { self.player.pause() } else { self.player.play() }
    }

    fn go_to(&mut self, seconds: f64, done: bool) {
        self.held = (!done).then_some(seconds);
        if done { self.player.seek(seconds) } else { self.player.seek_fast(seconds) }
    }

    fn try_again(&mut self) {
        let (full, speed) = (self.full, self.player.rate());
        *self = Self::open(self.whose.clone(), &self.path, self.player.is_audio(), self.waker.as_ref());
        self.full = full;
        self.player.set_rate(speed);
    }

    fn next_speed(&mut self) {
        let now = SPEEDS.iter().position(|it| *it == self.player.rate()).unwrap_or_default();
        self.player.set_rate(SPEEDS[(now + 1) % SPEEDS.len()]);
    }
}

/// What a control does to its clip.
fn on(clip: &Clip, act: impl Fn(&mut Clip) + 'static) -> impl Fn(&mut App) + 'static {
    let whose = clip.whose.clone();
    move |app: &mut App| {
        if let Some(clip) = app.previews.clip(&whose) {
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
    let wide = (room - 2.0 * AROUND).clamp(size::TARGET, SOUND);
    let player = player(clip, name, look, wide).w(wide);
    col().key("sound").w_full().grow(1.0).min_h(0.0).padding(AROUND).center().child(player)
}

fn player(clip: &Clip, name: &str, look: &Look, wide: f32) -> El {
    let t = &look.theme.t;
    let inks = Inks { ink: t.foreground, rail: t.muted_foreground.alpha(0.35), over: t.accent };
    row()
        .key("player")
        .h(PLAYER)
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
        .children((wide >= ROOMY).then(|| speed(clip, look, &inks)))
        .children(volume(clip, look, &inks, wide))
}

fn film(clip: &Clip, name: &str, look: &Look, room: f32) -> El {
    const AROUND: f32 = 16.0;
    let most = (room - 2.0 * AROUND).clamp(size::TARGET, FILM);
    let frame = screen(clip, name, look, fitted(clip, [most, f32::INFINITY]), false);
    col().key("films").w_full().grow(1.0).min_h(0.0).padding(AROUND).center().child(frame)
}

/// The controls lie over the lower end of the picture, and go away while it plays and nobody points at it.
fn screen(clip: &Clip, name: &str, look: &Look, (wide_most, ratio): (f32, f32), full: bool) -> El {
    let inks = Inks { ink: Color::WHITE, rail: Color::WHITE.alpha(0.3), over: Color::WHITE.alpha(0.15) };
    let first = row()
        .key("first")
        .w_full()
        .gap(4.0)
        .center_y()
        .child(turn(clip, look, &inks))
        .child(time(clip, &inks))
        .child(spacer())
        .children(volume(clip, look, &inks, wide_most))
        .child(speed(clip, look, &inks))
        .child(filling(clip, look, &inks));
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
        .on_press(on(clip, Clip::turn));
    let whose = clip.whose.clone();
    let frame = col()
        .key("film")
        .aspect_fit(ratio)
        .max_w(wide_most)
        .fill(Color::BLACK)
        .hover_group()
        .role("group")
        .label(name.to_owned())
        .on_key(move |app: &mut App, key: &KeyEvent, _: &mut Tx| by_key(app, &whose, key))
        .child(picture)
        .child(spacer())
        .children((full || !clip.full).then_some(controls));
    // Where there is no end to the room below, this says how high it is.
    if full || matches!(clip.whose, Whose::Talk(_)) { frame.max_h(wide_most / ratio) } else { frame }
}

/// The ratio of its sides, as far as it is known.
fn ratio(clip: &Clip) -> f32 {
    clip.player.natural_size().map_or(16.0 / 9.0, |(wide, high)| wide as f32 / high as f32)
}

/// How wide a film may be there, and the ratio of its sides.
fn fitted(clip: &Clip, most: [f32; 2]) -> (f32, f32) {
    let ratio = ratio(clip);
    let Some((wide, _)) = clip.player.natural_size() else { return (most[0].min(most[1] * ratio), ratio) };
    // No larger than it is, but large enough for its controls.
    ((wide as f32).max(320.0).min(most[0]).min(most[1] * ratio), ratio)
}

/// A clip among the words of an answer, or a sound the user sent.
pub fn in_talk(clip: &Clip, name: &str, look: &Look) -> El {
    if matches!(clip.player.state(), PlayerState::Failed(_)) {
        return col().key("clip").w_full().child(broken(clip, name, look, TALK));
    }
    if clip.player.is_audio() {
        return col().key("clip").w_full().child(player(clip, name, look, HEARD).w_full().max_w(HEARD));
    }
    let frame = screen(clip, name, look, fitted(clip, [TALK, TALK]), false);
    let edge = look.theme.t.border;
    let frame = frame.radius(size::CARD_RADIUS).clip_rounded(size::CARD_RADIUS);
    col().key("clip").w_full().child(frame.border(1.0, edge.alpha(edge.a * 0.4)))
}

/// The first picture of a film the user sent, with the sign to play it.
pub fn tile(clip: &Clip, name: &str, look: &Look, [wide, high]: [f32; 2]) -> El {
    let small = wide < 100.0;
    let sign = icon(&icons::PLAY, 16.0).color(Color::WHITE).a11y_hidden();
    let sign = if small {
        sign
    } else {
        row().size(32.0, 32.0).center().radius(16.0).fill(Color::BLACK.alpha(0.5)).child(sign)
    };
    let fit = if small { SurfaceFit::Fill } else { SurfaceFit::Fit };
    let picture = el().key("picture").absolute(0.0, 0.0).size(wide, high).video(&clip.player, fit);
    row()
        .key("film")
        .size(wide, high)
        .center()
        .fill(Color::BLACK)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(look.texts.play_named.replacen("{}", name, 1))
        .help(name.to_owned())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(picture.a11y_hidden())
        .child(sign)
}

/// A film over the whole window.
pub fn large(clip: &Clip, name: &str, look: &Look, most: [f32; 2]) -> El {
    if matches!(clip.player.state(), PlayerState::Failed(_)) {
        return col().key("clip").w(TALK.min(most[0])).child(broken(clip, name, look, TALK));
    }
    let fitted = fitted(clip, most);
    let frame = screen(clip, name, look, fitted, false).radius(size::CONTROL_RADIUS);
    col().key("clip").w(fitted.0).child(frame.clip_rounded(size::CONTROL_RADIUS))
}

/// A film over the whole screen, as large as that lets it be.
pub fn full(clip: &Clip, name: &str, look: &Look, [wide, high]: [f32; 2]) -> El {
    let shown = if matches!(clip.player.state(), PlayerState::Failed(_)) {
        broken(clip, name, look, TALK)
    } else {
        let ratio = ratio(clip);
        screen(clip, name, look, (wide.min(high * ratio), ratio), true)
    };
    col().key("all").size(wide, high).center().child(shown)
}

/// The arrows lead on and back wherever the keyboard is in a film.
fn by_key(app: &mut App, whose: &Whose, key: &KeyEvent) -> bool {
    let by = match key.key {
        Key::Left => -5.0,
        Key::Right => 5.0,
        _ => return false,
    };
    let Some(clip) = app.previews.clip(whose) else { return false };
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
    press("turn", glyph, said, look, inks).on_press(on(clip, Clip::turn))
}

/// Shows how fast it plays, and the next one with a press.
fn speed(clip: &Clip, look: &Look, inks: &Inks) -> El {
    let named = clip.player.rate().to_string().replace('.', look.texts.decimal_point) + "×";
    let words = text(named.clone()).font(font::even(TextStyle::new(12.0, 500.0).lh(16.0))).color(inks.ink);
    row()
        .key("speed")
        .h(32.0)
        .min_w(40.0)
        .px(6.0)
        .center()
        .radius(16.0)
        .cursor(Cursor::Pointer)
        .hover_fill(inks.over)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .role("button")
        .label(format!("{}: {named}", look.texts.clip_speed))
        .help(look.texts.clip_speed)
        .child(words)
        .on_press(on(clip, Clip::next_speed))
}

/// Lets it fill the whole screen, or no longer.
fn filling(clip: &Clip, look: &Look, inks: &Inks) -> El {
    let (glyph, said) = if clip.full {
        (&icons::MINIMIZE_2, look.texts.leave_full_screen)
    } else {
        (&icons::MAXIMIZE_2, look.texts.full_screen)
    };
    let whose = clip.whose.clone();
    press("full", glyph, said, look, inks)
        .on_press(move |app: &mut App, tx: &mut Tx| app.turn_full(&whose, tx))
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
    let (whose, laid) = (clip.whose.clone(), clip.whose.clone());
    let slider = Slider::new_f64("rail", now)
        .range_f64(0.0..=end.unwrap_or(1.0))
        .keyboard_step_f64(5.0)
        .knob_size(KNOB)
        .label(look.texts.clip_time)
        .value_text(clock(now))
        .content(face((now / end.unwrap_or(1.0)) as f32, clip.wide.max(size::TARGET), inks, look))
        .on_change_f64(move |app: &mut App, seconds, done| {
            if let Some(clip) = app.previews.clip(&whose) {
                clip.go_to(seconds, done);
            }
        })
        .build();
    row().key("whole").min_w(0.0).shrink().h(size::TARGET).child(slider).on_layout(
        move |app: &mut App, [_, _, wide, _]| {
            if let Some(clip) = app.previews.clip(&laid) {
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
    let mute = press("mute", glyph, said, look, inks).on_press(on(clip, move |clip: &mut Clip| {
        clip.player.set_muted(!muted);
        // Pulled down to nothing, it would stay silent.
        if muted && clip.player.volume() == 0.0 {
            clip.player.set_volume(clip.loud);
        }
    }));
    let loud = if muted { 0.0 } else { clip.player.volume() };
    let whose = clip.whose.clone();
    let slider = (wide >= ROOMY).then(|| {
        Slider::new("volume", loud)
            .range(0.0..=1.0)
            .keyboard_step(0.1)
            .knob_size(KNOB)
            .label(look.texts.clip_volume)
            .value_text(format!("{} %", (loud * 100.0).round()))
            .content(face(loud, VOLUME, inks, look))
            .on_change(move |app: &mut App, loud, _| {
                if let Some(clip) = app.previews.clip(&whose) {
                    if loud > 0.0 {
                        clip.loud = loud;
                    }
                    clip.player.set_volume(loud);
                    clip.player.set_muted(loud == 0.0);
                }
            })
            .build()
    });
    Some(row().key("loud").gap(4.0).center_y().child(mute).children(slider))
}

fn failed(clip: &Clip, name: &str, look: &Look) -> El {
    let page = col().key("failed").w_full().grow(1.0).min_h(0.0).padding(16.0).center();
    page.child(broken(clip, name, look, FILM))
}

fn broken(clip: &Clip, name: &str, look: &Look, most: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let again = |said: &str, kind: Kind, size: Size| {
        Button::new(said).kind(kind).size(size).build(look, on(clip, Clip::try_again)).key("again")
    };
    if clip.player.is_audio() {
        let style = TextStyle::new(12.0, 400.0).lh(20.0);
        let said = text(texts.clip_no_sound).font(style).color(t.destructive).wrap();
        let page = col().key("card").items_center().gap(12.0).role("alert");
        return page.child(said).child(again(texts.try_again, Kind::Outline, Size::Xs));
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
    col()
        .key("card")
        .aspect_fit(16.0 / 9.0)
        .max_w(most)
        .max_h(most * 9.0 / 16.0)
        .center()
        .gap(12.0)
        .padding(16.0)
        .radius(size::CARD_RADIUS)
        .border(1.0, t.border.alpha(t.border.a * 0.4))
        .fill(t.muted.alpha(t.muted.a * 0.4))
        .role("alert")
        .child(said)
        .child(again(texts.clip_film_again, Kind::Secondary, Size::Sm))
}
