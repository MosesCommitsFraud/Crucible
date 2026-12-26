//! What is to know before the next message: one line of it on the pill above the field, or among the others in it.

use crucible_kit::{KeepsFocus, Look};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Tx, col, icon, row, text};

use crate::app::App;
use crate::{bringing_back, clear, drifted, goal, handing, held, hero, limited, rewind, used_up};

/// Which of several is on the pill. What the agent does at the moment stands between the last two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    /// Something the user wanted did not work.
    Fails,
    /// The thread cannot go on.
    Stops,
    /// The message is on its way.
    Held,
    /// To know before the next message.
    Warns,
    /// Good to know.
    Informs,
}

/// One line: a sign, what is said, something about it and what can be done.
pub struct Note {
    pub key: &'static str,
    pub rank: Rank,
    pub sign: El,
    pub said: String,
    pub detail: Option<String>,
    /// In place of words about it.
    pub about: Option<El>,
    pub acts: Vec<El>,
    /// What a press on it does.
    pub leads: Option<fn(&mut App, &mut Tx)>,
}

/// The most of what is said about it on the pill.
const DETAIL: f32 = 250.0;

impl Note {
    pub fn new(key: &'static str, sign: (&'static Icon, Color), said: impl Into<String>) -> Self {
        let sign = icon(sign.0, 14.0).color(sign.1).a11y_hidden();
        Self {
            key,
            rank: Rank::Informs,
            sign,
            said: said.into(),
            detail: None,
            about: None,
            acts: Vec::new(),
            leads: None,
        }
    }

    pub fn rank(self, rank: Rank) -> Self {
        Self { rank, ..self }
    }

    pub fn detail(self, detail: impl Into<String>) -> Self {
        Self { detail: Some(detail.into()), ..self }
    }

    pub fn about(self, about: El) -> Self {
        Self { about: Some(about), ..self }
    }

    pub fn acts(self, acts: Vec<El>) -> Self {
        Self { acts, ..self }
    }

    pub fn leads(self, leads: fn(&mut App, &mut Tx)) -> Self {
        Self { leads: Some(leads), ..self }
    }

    fn role(&self) -> &'static str {
        if self.rank == Rank::Informs { "status" } else { "alert" }
    }

    fn buttons(&mut self) -> Option<El> {
        let acts = std::mem::take(&mut self.acts);
        (!acts.is_empty()).then(|| row().key("acts").gap(3.0).center_y().children(acts))
    }

    fn words(&self, look: &Look) -> Option<El> {
        let words = text(self.detail.clone()?).key("detail");
        Some(words.font(font::even(font::SMALL)).color(look.theme.t.muted_foreground))
    }

    fn title(&self, look: &Look) -> El {
        text(self.said.clone()).key("said").font(font::SMALL_MEDIUM).color(look.theme.t.foreground)
    }

    /// As the only thing on the pill. The label gives way before what can be done.
    pub fn face(self, look: &Look) -> El {
        self.on_pill(look, false)
    }

    /// The same below a list: from edge to edge, with what can be done at the right.
    pub fn foot(self, look: &Look) -> El {
        self.on_pill(look, true)
    }

    fn on_pill(mut self, look: &Look, below: bool) -> El {
        let role = self.role();
        let acts = self.buttons();
        let acts_there = acts.is_some();
        let said = self.title(look);
        // What it is about loses its end first.
        let alone = self.detail.is_none() && self.about.is_none();
        let said = match self.rank {
            // All of it matters.
            Rank::Fails => said.wrap().wrap_anywhere().max_lines(6).selectable(true).shrink(),
            _ if alone => said.truncate().shrink().help(self.said.clone()),
            _ => said,
        };
        let full = self.detail.clone().unwrap_or_default();
        let detail = self.words(look).map(|it| it.truncate().max_w(DETAIL).shrink().help(full));
        let (leads, says) = (self.leads, self.said.clone());
        let what = row()
            .key("what")
            .min_w(0.0)
            .shrink()
            .min_h(size::TARGET)
            .gap(if below { 9.0 } else { 8.0 })
            .center_y();
        let acts = acts.map(|it| if below { it.grow(1.0).justify_end() } else { it });
        let face = row()
            .key(self.key)
            .role(role)
            .min_w(0.0)
            .shrink()
            .min_h(crate::pill::HIGH)
            .py((crate::pill::HIGH - size::TARGET) / 2.0)
            .pl(if below { 14.0 } else { 13.0 })
            .pr(if acts_there { 4.0 } else { 13.0 })
            .gap(8.0)
            .center_y()
            .child(what.child(self.sign.key("sign")).child(said))
            .children(detail)
            .children(self.about.map(|it| it.min_w(0.0).shrink()))
            .children(acts);
        // What can be done goes below what is said where both have no room beside each other. Words alone stay on one
        // line: the pill is just as wide as they are, and rounding would be enough to break it.
        let face = if acts_there { face.flex_wrap() } else { face };
        let face = if below { face.grow(1.0) } else { face };
        match leads {
            Some(leads) => face
                .role("button")
                .label(says)
                .radius(crate::pill::HIGH / 2.0)
                .hover(look.theme.t.foreground.alpha(0.05))
                .cursor(Cursor::Pointer)
                .focusable(true)
                .focus_ring(2.0, -2.0, look.focus)
                .keeps_focus()
                .on_press(leads),
            None => face,
        }
    }

    /// Among the others, with all that is to say.
    pub fn line(mut self, look: &Look) -> El {
        let role = self.role();
        let acts = self.buttons();
        let said = self.title(look).wrap();
        let detail = self.words(look).map(|it| it.wrap().max_lines(2));
        let words = col().key("words").w(0.0).grow(1.0).gap(1.0).child(said);
        row()
            .key(self.key)
            .role(role)
            .w_full()
            .min_h(30.0)
            .px(4.0)
            .py(5.0)
            .gap(9.0)
            .center_y()
            .child(self.sign.key("sign"))
            .child(words.children(detail).children(self.about))
            .children(acts)
    }
}

/// All there are, the most urgent first.
pub fn notes(app: &App, look: &Look) -> Vec<Note> {
    let notes = [
        crate::trouble::note(app, look),
        crate::attach::too_long(app, look),
        crate::agents::note::note(app, look),
        limited::note(app, look),
        held::note(app, look),
        crate::attach::became_file(app, look),
        hero::missing(app, look),
        // The limit that stopped the thread says it already.
        if app.is_stopped() { None } else { used_up::note(app, look) },
        drifted::note(app, look),
        rewind::note(app, look),
        handing::note(app, look),
        clear::note(app, look),
        bringing_back::note(app, look),
        goal::note(app, look),
    ];
    let mut notes: Vec<_> = notes.into_iter().flatten().collect();
    notes.sort_by_key(|it| it.rank);
    notes
}

/// What can be done about it, as a quiet button of the pill.
pub fn act(look: &Look, key: &'static str, said: &str) -> El {
    named(look, key, said)
}

/// The same with a key made up at the time.
pub fn named(look: &Look, key: impl Into<String>, said: &str) -> El {
    let t = &look.theme.t;
    row()
        .key(key.into())
        .h(size::TARGET)
        .px(8.0)
        .center()
        .radius(size::CONTROL_RADIUS)
        .fill(t.foreground.alpha(0.06))
        .hover(t.foreground.alpha(0.08))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .keeps_focus()
        .child(text(said.to_owned()).font(font::TINY_MEDIUM).color(t.foreground.alpha(0.85)))
}

/// One of two ways to go on: the `main` one stands out, the other is quiet. `whole` says more than fits on it.
pub fn choice(look: &Look, key: &'static str, said: &str, whole: &str, main: bool) -> El {
    let t = &look.theme.t;
    let (ink, wide) = if main { (t.primary_foreground, 10.0) } else { (t.muted_foreground, 8.0) };
    let face = row()
        .key(key)
        .h(26.0)
        .px(wide)
        .center()
        .radius(13.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(whole)
        .help(whole.to_owned())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .keeps_focus()
        .child(text(said.to_owned()).font(font::TINY_MEDIUM).color(ink));
    if main {
        look.theme.strong(face.fill(t.primary)).hover(Color::WHITE.alpha(0.1))
    } else {
        face.hover(t.foreground.alpha(0.06))
    }
}

/// The one that takes the note away.
pub fn close(look: &Look, key: &'static str, says: &str) -> El {
    let t = &look.theme.t;
    row()
        .key(key)
        .size(size::TARGET, size::TARGET)
        .center()
        .radius(size::TARGET / 2.0)
        .hover(t.foreground.alpha(0.08))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(says)
        .help(says.to_owned())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .keeps_focus()
        .child(icon(&icons::X, 12.0).color(t.muted_foreground).a11y_hidden())
}

/// What only informs.
pub fn plain(look: &Look, glyph: &'static Icon) -> (&'static Icon, Color) {
    (glyph, look.theme.t.muted_foreground)
}

pub fn warning(look: &Look) -> (&'static Icon, Color) {
    (&icons::TRIANGLE_ALERT, look.theme.t.warning_foreground)
}
