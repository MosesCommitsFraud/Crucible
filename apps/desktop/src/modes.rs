//! What the agent may do without asking: the button that says it, and what opens above it to change it.

use crucible_kit::{Look, Texts};
use crucible_proto::Mode;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, FocusGroupAxis, FocusGroupMove, Icon, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};

use crate::app::{App, Setup};
use crate::composer::control;
use crate::strip::quiet;

const ALL: [Mode; 5] = [Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full];

impl App {
    pub fn open_modes(&mut self, tx: &mut Tx) {
        let mode = self.setup().mode;
        self.modes = Some(mode);
        tx.focus_when_shown(key_of(mode), true);
    }

    fn toggle_modes(&mut self, tx: &mut Tx) {
        if self.modes.take().is_none() {
            self.open_modes(tx);
        }
    }

    /// Those the agent has, and the one that is set in any case.
    fn offered_modes(&self) -> Vec<Mode> {
        let offers = self.account().map(|it| &it.capabilities.modes);
        let current = self.setup().mode;
        ALL.into_iter().filter(|it| *it == current || offers.is_some_and(|all| all.contains(it))).collect()
    }

    fn choose_mode(&mut self, mode: Mode) {
        self.modes = None;
        if mode != self.setup().mode {
            self.configure(Setup { mode, ..self.setup() });
        }
    }
}

fn key_of(mode: Mode) -> String {
    format!("mode-{mode:?}").to_lowercase()
}

pub fn modes(app: &App, look: &Look, worded: bool, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let current = app.setup().mode;
    let said = mode(current, texts).0;
    // Beside the model it is a button like that one, below the field a line among others.
    let trigger = if app.open.is_some() {
        control(look)
            .pl(7.0)
            .child(icon(sign(current), size::ICON).key("sign").color(t.muted_foreground).a11y_hidden())
            .children(worded.then(|| {
                text(said)
                    .key("word")
                    .font(font::UI_MEDIUM)
                    .color(t.foreground.alpha(0.8))
                    .truncate()
                    .shrink()
            }))
    } else {
        quiet(sign(current), said, !worded, look)
    };
    let label = format!("{}: {said}", texts.mode);
    let trigger = trigger
        .label(label.clone())
        .help(format!("{label}. {}", mode(current, texts).1))
        .expanded(app.modes.is_some())
        .on_press(|app: &mut App, tx: &mut Tx| app.toggle_modes(tx));
    let mut popover = Popover::new("modes")
        .trigger(trigger)
        .label(texts.mode)
        .open(app.modes.is_some())
        .placement(Placement::TopEnd)
        .boundary(crate::view::BELOW_BAR)
        .padding(0.0)
        .width(WIDTH)
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            // The group of modes keeps the key to itself otherwise.
            key.key == Key::Escape && app.modes.take().is_some()
        })
        .on_close(|app: &mut App| app.modes = None);
    if let Some(shown) = app.modes {
        popover = popover.child(body(app, shown, look));
    }
    popover.build(&look.theme.kit, layer)
}

const WIDTH: f32 = 298.0;

/// All modes side by side, and below them what the one that is `shown` means.
fn body(app: &App, shown: Mode, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let current = app.setup().mode;
    let offered = app.offered_modes();
    let last = offered.len().saturating_sub(1);
    let segments = offered.iter().enumerate().map(|(at, it)| {
        let it = *it;
        let (name, detail) = mode(it, texts);
        let on = it == current;
        let ink = if on || it == shown { t.foreground } else { t.muted_foreground };
        let round = |here: bool| if here { 6.0 } else { 0.0 };
        row()
            .key(key_of(it))
            .h(size::TARGET)
            .grow(1.0)
            .w(0.0)
            .center()
            .clip_corners([round(at == 0), round(at == last), round(at == last), round(at == 0)])
            .fill(if on { t.foreground.alpha(0.08) } else { rune::Color::TRANSPARENT })
            .role("menuitemradio")
            .checked(on)
            .label(name)
            .description(detail)
            .focusable(true)
            .focus_ring(2.0, -2.0, t.ring)
            .cursor(Cursor::Pointer)
            .child(icon(sign(it), 14.0).color(ink).a11y_hidden())
            .on_hover_change(move |app: &mut App, inside: bool, _: &mut Tx| {
                let current = app.setup().mode;
                if let Some(shown) = &mut app.modes {
                    *shown = if inside { it } else { current };
                }
            })
            .on_press(move |app: &mut App| app.choose_mode(it))
    });
    let segments = row()
        .key("all")
        .w_full()
        .padding(2.0)
        .radius(size::CONTROL_RADIUS)
        .fill(t.input.alpha(t.input.a * 0.4))
        .role("menu")
        .label(texts.mode)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Both)
        .on_focus_group_move(|app: &mut App, to: FocusGroupMove, _: &mut Tx| {
            app.modes = app.offered_modes().get(to.index).copied().or(app.modes);
        })
        .children(segments);
    let (name, detail) = mode(shown, texts);
    let ink = if shown == current { t.foreground } else { t.muted_foreground };
    col()
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(6.0)
        .child(text(texts.mode).key("title").font(font::SMALL_MEDIUM).color(t.muted_foreground))
        .child(segments)
        .child(
            col()
                .key("shown")
                .w_full()
                .gap(2.0)
                .child(text(name).key("name").font(font::UI).color(ink))
                // Room for two lines, so that nothing moves from one mode to the next.
                .child(row().w_full().min_h(32.0).items_start().child(
                    text(detail).key("detail").font(font::SMALL).color(t.muted_foreground).wrap().shrink(),
                )),
        )
}

/// Stands for the mode where its name has no room.
fn sign(mode: Mode) -> &'static Icon {
    match mode {
        Mode::ReadOnly => &icons::EYE,
        Mode::Supervised => &icons::LOCK,
        Mode::AcceptEdits => &icons::PEN_LINE,
        Mode::Automatic => &icons::SHIELD_CHECK,
        Mode::Full => &icons::SHIELD_OFF,
    }
}

/// What a mode is called and what it means.
pub fn mode(mode: Mode, texts: &Texts) -> (&'static str, &'static str) {
    match mode {
        Mode::ReadOnly => (texts.read_only, texts.read_only_detail),
        Mode::Supervised => (texts.supervised, texts.supervised_detail),
        Mode::AcceptEdits => (texts.accept_edits, texts.accept_edits_detail),
        Mode::Automatic => (texts.automatic, texts.automatic_detail),
        Mode::Full => (texts.full_access, texts.full_access_detail),
    }
}
