//! What the agent may do without asking: the button that says it, and what opens above it to change it.

use crucible_kit::{Look, Texts};
use crucible_proto::Mode;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, FocusGroupAxis, FocusGroupMove, Icon, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Placement, Popover};

use crate::app::{App, Setup};
use crate::composer::control;
use crate::strip::quiet;

pub const ALL: [Mode; 5] = [Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full];

impl App {
    pub fn open_modes(&mut self, tx: &mut Tx) {
        // In a thread they are at the bottom of the window with the models, unless they have a button of their own.
        if self.open.is_some() && self.picker.is_none() && !self.unusual_mode() {
            self.pick(tx);
        }
        let mode = self.setup().mode;
        self.modes = Some(mode);
        tx.focus_when_shown(key_of(mode), true);
    }

    pub fn toggle_modes(&mut self, tx: &mut Tx) {
        if self.modes.take().is_none() {
            self.open_modes(tx);
        }
    }

    /// Whether the thread may do more or less than a new one could.
    fn unusual_mode(&self) -> bool {
        self.thread().is_some_and(|it| it.mode != self.usual_mode(it.project))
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

/// The button below the field of a new thread.
pub fn modes(app: &App, look: &Look, worded: bool, layer: &mut Vec<El>) -> El {
    let current = app.setup().mode;
    let trigger = quiet(sign(current), mode(current, look.texts).0, !worded, look);
    // At the bottom of the window with the models there is a second one.
    menu("modes", trigger, app.picker.is_none(), app, look, layer)
}

/// The button beside the model in a thread whose mode is not the usual one.
pub fn in_thread(app: &App, look: &Look, worded: bool, layer: &mut Vec<El>) -> Option<El> {
    if !app.unusual_mode() {
        return None;
    }
    let ink = look.theme.t.foreground.alpha(0.8);
    let current = app.setup().mode;
    let said = text(mode(current, look.texts).0).key("word").font(font::UI_MEDIUM).color(ink);
    let trigger = control(look)
        .child(icon(sign(current), size::ICON).key("sign").color(ink).a11y_hidden())
        .children(worded.then(|| said.truncate().shrink()));
    let open = app.modes.is_some() && app.picker.is_none();
    let trigger = if open { trigger.fill(look.theme.t.accent) } else { trigger };
    Some(menu("modes", trigger, app.picker.is_none(), app, look, layer))
}

/// The button at the bottom of the window with the models.
pub fn in_picker(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let t = &look.theme.t;
    let current = app.setup().mode;
    let small = |glyph: &'static Icon, side: f32| {
        icon(glyph, side).color(t.muted_foreground).group_color(t.foreground).a11y_hidden()
    };
    let said = text(mode(current, look.texts).0).key("word").font(font::SMALL).color(t.muted_foreground);
    let trigger = row()
        .h(size::STEP)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .hover_group()
        .hover(t.foreground.alpha(0.09))
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .child(small(sign(current), 14.0))
        .child(said.group_color(t.foreground))
        .child(small(&icons::CHEVRON_UP, 12.0));
    let trigger = if app.modes.is_some() { trigger.fill(t.foreground.alpha(0.09)) } else { trigger };
    menu("rights", trigger, true, app, look, layer)
}

fn menu(key: &'static str, trigger: El, here: bool, app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let (said, detail) = mode(app.setup().mode, texts);
    let label = format!("{}: {said}", texts.mode);
    let shown = app.modes.filter(|_| here);
    let trigger = trigger
        .label(label.clone())
        .help(format!("{label}. {detail}"))
        .expanded(shown.is_some())
        .on_press(|app: &mut App, tx: &mut Tx| app.toggle_modes(tx));
    let mut popover = Popover::new(key)
        .trigger(trigger)
        .label(texts.mode)
        .open(shown.is_some())
        .placement(Placement::TopEnd)
        .boundary(crate::view::BELOW_BAR)
        .padding(0.0)
        .width(WIDTH)
        .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            // The group of modes keeps the key to itself otherwise.
            key.key == Key::Escape && app.modes.take().is_some()
        })
        .on_close(|app: &mut App| app.modes = None);
    if let Some(shown) = shown {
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
pub fn sign(mode: Mode) -> &'static Icon {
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
