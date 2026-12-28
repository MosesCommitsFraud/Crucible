//! How a screen is drawn, in a dialog of the main window or in a window of its own.

use crucible_kit::{Button, Kind, Look, Size, working};
use crucible_rdp::Button as Pressed;
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, El, Icon, KeyEvent, PhysicalInput, PointerEvent, SurfaceFit, Tx, WheelEvent, col, el,
    icon, row, text,
};
use rune_kit::Dialog;

use super::fetched::part as files;
use super::remote::{hold_keys, is_way_out, offer};
use super::{Live, PICTURE, Screen, Shows, lock};
use crate::app::App;

const BAR: f32 = 36.0;
const AROUND: f32 = 8.0;
const SIGN: f32 = 24.0;
/// The first button above a desktop, which gets the keyboard from it.
const FIRST: &str = "ctrl-alt-del";

/// What both of them draw.
pub struct Part<'a> {
    pub screen: &'a Screen,
    pub live: &'a Live,
    pub label: &'a str,
    pub title: &'a str,
    pub agent_uses: bool,
    pub look: &'a Look,
}

/// How large a picture is shown: as it is, or smaller where there is no room for it.
fn fitting(image: (u32, u32), room: [f32; 2]) -> [f32; 2] {
    let (width, height) = (image.0 as f32, image.1 as f32);
    let scale = (room[0] / width.max(1.0)).min(room[1] / height.max(1.0)).clamp(0.0, 1.0);
    [(width * scale).round(), (height * scale).round()]
}

pub fn sign(sign: &'static Icon, name: &'static str) -> Button<'static> {
    Button::sign(sign, name).kind(Kind::GhostMuted).size(Size::Xs)
}

/// The row above the picture, with `last` at its end.
pub fn bar<S: Shows>(part: &Part<'_>, last: El) -> El {
    let (screen, look) = (part.screen, part.look);
    let (t, texts) = (&look.theme.t, look.texts);
    let word = if screen.control { texts.vm_give_control } else { texts.vm_take_control };
    let there = part.live.is_remote;
    let status = match screen.control {
        true => Some(texts.vm_control_taken),
        false => part.agent_uses.then_some(texts.screen_used_by_agent),
    };
    let name = text(part.label.to_owned()).key("name").w(0.0).grow(1.0);
    row()
        .key("bar")
        .w_full()
        .h(BAR)
        .pl(12.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border.alpha(t.border.a * 0.6))
        .child(icon(&icons::MONITOR, 14.0).key("sign").color(t.muted_foreground).a11y_hidden())
        .child(name.font(font::SMALL).color(t.foreground).truncate())
        .children(part.live.no_rdp.as_ref().filter(|_| !there).map(|why| {
            // So does Windows say that the name or the password is wrong.
            let why = if why.contains("LOGON_FAILURE") { texts.rdp_refused } else { why };
            let said = if why.is_empty() { texts.rdp_unanswered } else { why };
            let said = texts.rdp_failed.replacen("{}", said, 1);
            let said = text(said).key("no-rdp").font(font::SMALL).color(t.warning_foreground);
            row().key("without").w(0.0).grow(2.0).justify_end().child(said.truncate())
        }))
        .children(status.map(|it| text(it).key("taken").font(font::SMALL).color(t.muted_foreground)))
        .children(part.live.remote.files.map(|it| files::<S>(it, look)))
        .children((screen.control || there).then(|| {
            Button::new("Ctrl+Alt+Del")
                .kind(Kind::GhostMuted)
                .size(Size::Compact)
                .build(look, |it: &mut S| on(it, Screen::press_ctrl_alt_del))
                .key(FIRST)
        }))
        .children((!there).then(|| {
            Button::new(word)
                .kind(Kind::Outline)
                .size(Size::Compact)
                .enabled(screen.pixels.size().0 > 0 && part.live.ended.is_none())
                .build(look, |it: &mut S, tx: &mut Tx| on(it, |it| it.take_control(tx)))
                .key("control")
        }))
        .child(last)
}

fn on<S: Shows>(state: &mut S, act: impl FnOnce(&mut Screen)) {
    if let Some(screen) = state.screen() {
        act(screen);
    }
}

/// The picture on black, in a space of this size.
pub fn ground<S: Shows>(part: &Part<'_>, space: [f32; 2]) -> El {
    let (screen, look) = (part.screen, part.look);
    let (t, texts) = (&look.theme.t, look.texts);
    let image = screen.pixels.size();
    let is_loaded = image.0 > 0;
    let picture = is_loaded.then(|| {
        if part.live.is_remote {
            return desktop::<S>(part, space);
        }
        let [wide, high] = fitting(image, space.map(|it| it - 2.0 * AROUND));
        let shown = el()
            .key(PICTURE)
            .size(wide, high)
            .pixels_fit(&screen.pixels, SurfaceFit::Fit)
            .role("image")
            .label(part.title.to_owned());
        if !screen.control {
            return shown;
        }
        let shown = shown
            .focusable(true)
            .on_pointer_move_local(|it: &mut S, at: rune::PointerEvent, _: &mut Tx| {
                on(it, |it| it.point(at.x, at.y, [at.w, at.h], None));
            })
            .on_pressing_change(|it: &mut S, down: bool, _: &mut Tx| {
                on(it, |it| it.point(-1.0, -1.0, [0.0, 0.0], Some(u8::from(down))));
            })
            .on_secondary_press(|it: &mut S, _, _: &mut Tx| on(it, |it| it.click(4)))
            .on_wheel(|it: &mut S, wheel: WheelEvent, _: &mut Tx| {
                on(it, |it| it.click(if wheel.dy > 0.0 { 8 } else { 16 }));
                true
            })
            .on_key(|it: &mut S, key: &KeyEvent, _: &mut Tx| it.screen().is_some_and(|it| it.press(key)));
        col().key("held").padding(1.0).border(1.0, t.primary.alpha(t.primary.a * 0.6)).child(shown)
    });
    let trouble = part.live.ended.as_ref().map(|said| {
        let gone = texts.vm_screen_gone;
        let said = if said.is_empty() { gone.to_owned() } else { format!("{gone}: {said}") };
        let said = text(said).key("ended").w_full().font(font::SMALL).color(t.destructive_foreground).wrap();
        let ground = t.background.alpha(0.9);
        let said = said.wrap_anywhere().selectable(true).role("alert");
        let said = col().w_full().px(12.0).py(8.0).radius(size::CONTROL_RADIUS).fill(ground).child(said);
        let place = col().key("trouble").absolute(0.0, 0.0).w_full().h_full().justify_end();
        place.px(16.0).pb(16.0).child(said)
    });
    let waits = (!is_loaded && trouble.is_none()).then(|| {
        let white = Color::WHITE.alpha(0.7);
        row().key("connecting").role("status").label(texts.vm_screen_connecting).child(working(look, white))
    });
    // Also before there is a picture, so that the first one has the right size already.
    let room = |it: &mut S, [_, _, width, height]: [f32; 4], tx: &mut Tx| {
        let scale = tx.scale();
        on(it, |it| it.make_room(width, height, scale));
        tx.live_only();
    };
    col()
        .key("ground")
        .on_layout_tx(room)
        .w_full()
        .h(0.0)
        .grow(1.0)
        .center()
        .fill(Color::BLACK)
        .children(picture)
        .children(waits)
        .children(trouble)
}

/// The picture of a desktop that takes on the size of this space, with the pointer and the keys on it. It draws its own
/// pointer.
fn desktop<S: Shows>(part: &Part<'_>, space: [f32; 2]) -> El {
    let image = part.screen.pixels.size();
    let scale = part.live.remote.pixels();
    // Until it has the new size, the old one is made to fit.
    let [wide, high] = fitting(image, space.map(|it| it * scale)).map(|it| it / scale);
    el().key(PICTURE)
        .size(wide, high)
        .pixels_fit(&part.screen.pixels, SurfaceFit::Fit)
        .role("image")
        .label(part.title.to_owned())
        .cursor(Cursor::Hidden)
        .focusable(true)
        // The picture comes later than the window, which has given the keyboard to something else by then.
        .on_layout_tx(|it: &mut S, _: [f32; 4], tx: &mut Tx| {
            if it.screen().is_some_and(|it| !std::mem::replace(&mut it.had_keys, true)) {
                tx.focus(PICTURE, false);
            }
        })
        .on_focus_change(|it: &mut S, inside, tx: &mut Tx| {
            hold_keys(it, inside, tx);
            if inside {
                offer(it, tx);
            }
        })
        .on_pointer_move_local(|it: &mut S, at: PointerEvent, tx: &mut Tx| {
            on(it, |it| it.point_there(at.x, at.y, [at.w, at.h]));
            tx.live_only();
        })
        .on_pressing_change(|it: &mut S, down: bool, _: &mut Tx| on(it, |it| it.hold_there(down)))
        .on_secondary_press(|it: &mut S, _, _: &mut Tx| on(it, |it| it.click_there(Pressed::Right)))
        .on_middle_press(|it: &mut S, _: &mut Tx| on(it, |it| it.click_there(Pressed::Middle)))
        .on_wheel(|it: &mut S, wheel: WheelEvent, _: &mut Tx| {
            on(it, |it| it.scroll_there(wheel.dx, wheel.dy));
            true
        })
        .on_physical_input(|it: &mut S, input: &PhysicalInput, tx: &mut Tx| {
            if is_way_out(input) {
                tx.focus(FIRST, true);
                return true;
            }
            it.screen().is_some_and(|it| it.press_there(input))
        })
}

pub fn dialog(app: &App, look: &Look, window: (f32, f32), layer: &mut Vec<El>) {
    let Some(screen) = &app.screen else { return };
    let texts = look.texts;
    let live = lock(&screen.live);
    let title = texts.host_show_screen.replacen("{}", screen.shown.name(), 1);
    let (width, height) = ((window.0 * 0.95).min(1280.0).round(), (window.1 * 0.8).round());
    let part = Part {
        screen,
        live: &live,
        label: &app.name_of_screen(&screen.home, &screen.shown),
        title: &title,
        agent_uses: app.agent_uses(&screen.home, &screen.shown),
        look,
    };
    let out = sign(&icons::EXTERNAL_LINK, texts.screen_own_window);
    let out = out.build(look, App::pop_screen_out).key("own-window");
    let bar = bar::<App>(&part, out).pr(12.0 + SIGN + 4.0);
    let close = sign(&icons::X, texts.close);
    let close = close.build(look, App::close_screen).key("close").absolute(width - SIGN - 9.0, 7.0);
    // Within the edge of the dialog, which is drawn below what it holds.
    let ground = ground::<App>(&part, [width - 2.0, height - BAR - 2.0]);
    let content = col().w_full().h(height).padding(1.0).clip_rounded(size::DIALOG_RADIUS);
    let content = content.child(bar).child(ground).child(close);
    Dialog::new("screen", &title)
        .header(false)
        .layer_margin(0.0)
        .open(true)
        .width(width)
        .fit()
        .body_scrollable(false)
        .on_close(App::close_screen)
        .child(content)
        .build(&look.theme.kit, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_only_made_smaller() {
        assert_eq!(fitting((640, 400), [1200.0, 600.0]), [640.0, 400.0]);
        assert_eq!(fitting((1920, 1080), [960.0, 600.0]), [960.0, 540.0]);
        assert_eq!(fitting((1920, 1080), [1920.0, 540.0]), [960.0, 540.0]);
    }
}
