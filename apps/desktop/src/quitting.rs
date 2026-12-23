//! The keys that quit the program, and what keeps a slip from doing so. The rules and times are those of T3 Code,
//! see THIRD_PARTY_NOTICES.md.

use std::time::Duration;

use crucible_kit::{Look, Texts};
use crucible_proto::Time;
use rune::{
    Chord, ChordKey, ChordMod, Color, El, Key, KeyEvent, KeyPlatform, LiveRegion, Modifier, QuitKeyEvent,
    QuitKeyResponse, Shadow, TextStyle, Transition, Tx, row, text,
};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::shortcuts::caps;

/// How long the keys are held until that quits.
const HOLD: Time = 1200;
/// Two presses this close to each other quit however it is set.
const TWICE: Time = 500;
/// How long nothing may come from held keys until they count as let go. Repeats must not reach the next program.
const QUIET: Time = 600;
/// How long the hint stays once the keys are let go too early.
const LINGERS: Time = 1200;

/// What the keys take to quit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quits {
    Directly,
    #[default]
    Held,
    Twice,
}

pub const QUITS: [Quits; 3] = [Quits::Directly, Quits::Held, Quits::Twice];

/// How far the user is with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Quitting {
    /// When the keys were pressed last, until another key comes in between.
    pressed: Option<Time>,
    /// Since when they are held.
    held: Option<Time>,
    /// When the last repeat came, and how long after the one before.
    repeat: Option<Time>,
    pace: Time,
    /// Held long enough: it quits as soon as they are let go.
    due: bool,
    /// The system says for certain when they are let go, but not that they repeat.
    certain: bool,
    /// What the hint says, and until when it stays.
    hint: Option<(Quits, Time)>,
}

impl Quitting {
    /// Whether that quits.
    fn press(&mut self, now: Time, quits: Quits) -> bool {
        let before = self.pressed;
        *self = Self { pressed: Some(now), held: Some(now), ..Self::default() };
        if quits == Quits::Directly || before.is_some_and(|it| now.saturating_sub(it) <= TWICE) {
            return true;
        }
        let stays = if quits == Quits::Held { HOLD + QUIET } else { TWICE };
        self.hint = Some((quits, now + stays));
        false
    }

    fn again(&mut self, now: Time, quits: Quits) {
        let Some(since) = self.held else { return };
        self.pace = now.saturating_sub(self.repeat.unwrap_or(since));
        self.repeat = Some(now);
        if quits == Quits::Held && now.saturating_sub(since) >= HOLD {
            self.due = true;
            self.hint = Some((quits, now + self.quiet()));
        }
    }

    /// Whether that quits.
    fn let_go(&mut self, now: Time) -> bool {
        if self.held.take().is_none() {
            return false;
        }
        if self.due {
            return true;
        }
        if let Some((Quits::Held, until)) = &mut self.hint {
            *until = now + LINGERS;
        }
        false
    }

    /// From the clock: whether held keys have fallen silent. Else how long until there is something to do.
    fn wait(&mut self, now: Time) -> Result<(), Option<Time>> {
        if let (true, false, Some(since), Some((Quits::Held, _))) =
            (self.certain, self.due, self.held, self.hint)
        {
            let rest = (since + HOLD).saturating_sub(now);
            if rest > 0 {
                return Err(Some(rest));
            }
            self.due = true;
        }
        if self.due {
            return match self.repeat.map(|it| (it + self.quiet()).saturating_sub(now)) {
                Some(0) => Ok(()),
                rest => Err(rest),
            };
        }
        if self.hint.is_some_and(|it| it.1 <= now) {
            (self.hint, self.held) = (None, None);
        }
        Err(self.hint.map(|it| it.1 - now))
    }

    fn quiet(&self) -> Time {
        QUIET.max(self.pace * 2)
    }
}

const KEYS: Chord = Chord::new(ChordKey::Char('q')).with(ChordMod::Primary);

/// The keys as they stand in a sentence.
pub fn keys(texts: &Texts) -> String {
    let caps = caps(&KEYS.into(), texts).unwrap_or_default();
    caps.join(if KeyPlatform::current() == KeyPlatform::Mac { "" } else { "+" })
}

impl App {
    /// Hears every key first.
    pub fn first_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if !matches!(key.key, Key::Text(_) | Key::Modifier { .. }) {
            self.note_act();
        }
        // The framework has its own way through the window with this one.
        let steps = key.key == Key::Function(6) && !self.binding.is_waiting();
        self.recent_key(key, tx)
            || self.quit_key(key, tx)
            || self.rename_pressed(key, tx)
            || self.undo_key(key, tx)
            || steps && self.shortcut_key(key, tx)
            || self.terminal_key(key, tx)
    }

    fn quit_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if matches!(key.key, Key::Modifier { .. }) {
            return false;
        }
        let now = (self.clock)();
        if !KEYS.matches(key) {
            if !self.quitting.due {
                self.quitting = Quitting::default();
            }
            return self.quitting.due;
        }
        if tx.key_repeat() {
            self.quitting.again(now, self.settings.quits);
        } else if self.quitting.press(now, self.settings.quits) {
            tx.quit();
        }
        true
    }

    pub fn key_let_go(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let q = match &key.key {
            Key::Command(it) => it.eq_ignore_ascii_case(&'q'),
            Key::Text(it) => it.eq_ignore_ascii_case("q"),
            _ => false,
        };
        if q && self.quitting.let_go((self.clock)()) {
            tx.quit();
        }
        if matches!(key.key, Key::Modifier { modifier: Modifier::ControlLeft | Modifier::ControlRight, .. }) {
            self.take_recent(tx);
        }
        false
    }

    /// On macOS the keys belong to the menu of the program, and the system says what becomes of them.
    pub fn quit_menu_key(&mut self, event: QuitKeyEvent, tx: &mut Tx) -> QuitKeyResponse {
        let now = (self.clock)();
        let quits = match event {
            QuitKeyEvent::Pressed => {
                let quits = self.quitting.press(now, self.settings.quits);
                self.quitting.certain = true;
                quits
            }
            _ => self.quitting.let_go(now),
        };
        if quits {
            tx.quit();
        }
        QuitKeyResponse::Consume
    }

    /// Says whether the hint is gone now.
    pub fn keep_quitting(&mut self, tx: &mut Tx) -> bool {
        let before = self.quitting.hint;
        match self.quitting.wait((self.clock)()) {
            Ok(()) => tx.quit(),
            Err(Some(rest)) => tx.wake_after(Duration::from_millis(rest)),
            Err(None) => {}
        }
        before != self.quitting.hint
    }

    /// Another window has the keys now, and so nobody says when they are let go.
    pub fn stop_quitting(&mut self) {
        if !self.quitting.due {
            self.quitting = Quitting::default();
        }
    }

    #[cfg(debug_assertions)]
    pub fn hint_at_quitting(&mut self) {
        self.quitting.hint = Some((self.settings.quits, Time::MAX));
    }
}

/// `room` is how wide and high the window is.
pub fn hint(app: &App, look: &Look, room: (f32, f32), layer: &mut Vec<El>) {
    const WORDS: TextStyle = TextStyle::new(24.0, 700.0).lh(32.0);
    let Some((quits, _)) = app.quitting.hint else { return };
    let (texts, t) = (look.texts, &look.theme.t);
    let said = if quits == Quits::Held { texts.quit_held } else { texts.quit_again };
    let said = said.replace("{}", &keys(texts));
    let below = |y: f32, blur: f32, spread: f32| Shadow {
        y,
        blur,
        spread,
        color: Color::BLACK.alpha(0.10),
        ..Shadow::default()
    };
    let pill = row()
        .key("pill")
        .role("status")
        .live_region(LiveRegion::Polite)
        .max_w(room.0 - 32.0)
        .px(32.0)
        .py(16.0)
        .radius(32.0)
        .fill(t.foreground.alpha(0.95))
        .box_shadow(below(20.0, 25.0, -5.0))
        .box_shadow(below(8.0, 10.0, -6.0))
        .child(text(said).font(WORDS).color(t.background).wrap().shrink());
    let place = row().key("quit-hint").absolute(0.0, room.1 * 0.22).w(room.0).justify_center().child(pill);
    layer.push(place.transition(Transition::opacity()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_quick_presses_always_quit() {
        for quits in [Quits::Held, Quits::Twice] {
            let mut keys = Quitting::default();
            assert!(!keys.press(1000, quits));
            assert!(!keys.let_go(1080));
            assert!(!keys.press(1600, quits), "too late");
            assert!(!keys.let_go(1650));
            assert!(keys.press(2100, quits));
        }
        assert!(Quitting::default().press(1000, Quits::Directly));
    }

    #[test]
    fn held_keys_quit_once_they_are_let_go() {
        let hold = |until: Time| {
            let mut keys = Quitting::default();
            assert!(!keys.press(1000, Quits::Held));
            (1500..=until).step_by(30).for_each(|now| keys.again(now, Quits::Held));
            keys
        };
        let mut early = hold(2100);
        assert!(!early.let_go(2110));
        assert_eq!(early.wait(2110), Err(Some(LINGERS)), "the hint stays to be read");
        assert_eq!(early.wait(2110 + LINGERS), Err(None));

        assert!(hold(2300).let_go(2310));
        // No system says that they were let go if another window has them.
        let mut silent = hold(2300);
        let last = silent.repeat.unwrap();
        assert_eq!(silent.wait(last + 1), Err(Some(QUIET - 1)));
        assert_eq!(silent.wait(last + QUIET), Ok(()));

        // Held twice as long means nothing where they are to be pressed twice.
        let mut twice = Quitting::default();
        twice.press(1000, Quits::Twice);
        twice.again(2500, Quits::Twice);
        assert!(!twice.let_go(2600));
        assert_eq!(twice.wait(2600), Err(None));

        // macOS says nothing of repeats, but always when they are let go.
        let mut mac = Quitting::default();
        mac.press(1000, Quits::Held);
        mac.certain = true;
        assert_eq!(mac.wait(1100), Err(Some(HOLD - 100)));
        assert_eq!(mac.wait(1000 + HOLD), Err(None));
        assert!(mac.let_go(9000));
    }
}
