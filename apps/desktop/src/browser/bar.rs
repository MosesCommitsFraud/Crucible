//! The bar above a page: where it is, and what can be done with it. After DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size, Tone, badge, icon_button};
use crucible_proto::{BrowserInput, BrowserPage, BrowserSaid};
use crucible_theme::{font, icons, size};
use rune::{
    Color, Cursor, Curve, Easing, El, Icon, Key, KeyEvent, LoopSpec, Shadow, Tx, col, el, icon, row, text,
};
use rune_kit::{Menu, MenuEntry, MenuItem, Placement, TextInput};

use super::{ADDRESS, Live, View, taken};
use crate::app::App;

/// How high the bar is.
const HIGH: f32 = 40.0;

/// A bar with a line below it, both `high` together.
pub(super) fn lined(bar: El, high: f32, line: Color) -> El {
    let line = el().key("line").w_full().h(1.0).fill(line).a11y_hidden();
    col().key("lined").w_full().child(bar.h(high - 1.0)).child(line)
}

/// A button of the bar.
pub(super) fn sign<'a>(glyph: &'static Icon, said: &'a str) -> Button<'a> {
    Button::sign(glyph, said).size(Size::Xs)
}

fn send(input: BrowserInput) -> impl Fn(&mut App) + 'static {
    move |app: &mut App| app.browser.send(&input)
}

pub(super) fn bar(app: &App, live: &Live, shown: bool, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (page, said) = (&live.page, live.said.as_slice());
    let back = sign(&icons::ARROW_LEFT, texts.browser_back).enabled(page.back);
    let back = back.build(look, send(BrowserInput::Back)).key("back");
    let forward = sign(&icons::ARROW_RIGHT, texts.browser_forward).enabled(page.forward);
    let forward = forward.build(look, send(BrowserInput::Forward)).key("forward");
    let (name, input) = if page.loading {
        (texts.browser_stop, BrowserInput::Stop)
    } else {
        (texts.browser_reload, BrowserInput::Reload)
    };
    let reload = sign(&icons::REFRESH, name).enabled(shown);
    let reload = if page.loading {
        let turning = icon(&icons::REFRESH, 14.0).color(t.muted_foreground).looping(LoopSpec::rotation(1.0));
        Button::sign(&icons::REFRESH, name).size(Size::Xs).enabled(shown).before(turning.a11y_hidden())
    } else {
        reload
    };
    let reload = reload.build(look, send(input)).key("reload");
    let steps = row().key("steps").gap(2.0).center_y().child(back).child(forward).child(reload);
    let row = row()
        .key("browser-bar")
        .w_full()
        .px(8.0)
        .gap(4.0)
        .center_y()
        .child(steps)
        .children(profile_sign(app, look))
        .child(address(app, page, look))
        .children(said_button(said, look))
        .children(page.shows().then(|| taken::button(live.films, shown, look)))
        .children(page.shows().then(|| {
            let float = sign(&icons::PICTURE_IN_PICTURE_2, texts.browser_float);
            float.build(look, App::float_browser).key("float")
        }))
        .child(menu(app, page, shown, look, layer));
    col()
        .key("browser-head")
        .w_full()
        .child(lined(row, HIGH, t.border.alpha(t.border.a * 0.6)))
        .child(progress(page.loading, look))
}

/// The profile, if it is not the usual one.
fn profile_sign(app: &App, look: &Look) -> Option<El> {
    let profile = app.profile_beside();
    let name = app.profile_name(profile, look.texts);
    (profile != app.usual_profile())
        .then(|| badge(look, Tone::Outline, &name, false).key("profile").max_w(112.0).min_w(0.0).help(&name))
}

fn address(app: &App, page: &BrowserPage, look: &Look) -> El {
    let texts = look.texts;
    let field = TextInput::new(&app.browser.address)
        .plain()
        .label(texts.browser_address)
        .placeholder(texts.browser_address)
        .text_style(font::UI)
        .height(28.0)
        .width(None)
        .select_all_on_focus(true)
        .on_edit(|app: &mut App| {
            app.browser.editing = true;
            &mut app.browser.address
        })
        .on_focus_change(|app: &mut App, inside, _: &mut Tx| app.at_address(inside))
        .on_submit(|app: &mut App, tx: &mut Tx| app.go_to_address(tx))
        .build(&look.theme.kit)
        .key(ADDRESS)
        .shrink()
        .w_full();
    // A press takes the whole address, so that another one can be written at once.
    let cover = (!app.browser.editing).then(|| {
        el().key("cover")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .cursor(Cursor::Text)
            .a11y_hidden()
            .on_press(|_: &mut App, tx: &mut Tx| tx.focus(ADDRESS, false))
    });
    let web = page.url.starts_with("http://") || page.url.starts_with("https://");
    let url = page.url.clone();
    let outside = (web && !app.browser.editing).then(|| {
        sign(&icons::EXTERNAL_LINK, texts.browser_outside)
            .build(look, move |app: &mut App, tx: &mut Tx| app.open_outside(&url, tx))
            .key("outside")
            .group_opacity(0.0, 1.0)
    });
    row()
        .key("address")
        .grow(1.0)
        .min_w(0.0)
        .h(28.0)
        .center_y()
        .hover_group()
        .child(
            row()
                .key("written")
                .grow(1.0)
                .min_w(0.0)
                .on_key(|_: &mut App, key: &KeyEvent, tx: &mut Tx| {
                    // Left, it shows where the page is again.
                    let leaves = key.key == Key::Escape;
                    if leaves {
                        tx.blur();
                    }
                    leaves
                })
                .child(field)
                .children(cover),
        )
        .children(outside)
}

/// Grows along the bottom of the bar while the page loads. Nobody knows how much is still to come.
fn progress(loading: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let (slow, quick) = (Easing::cubic(0.1, 0.5, 0.2, 1.0), Easing::cubic(0.0, 0.0, 0.2, 1.0));
    let curve = if loading { Curve::tween(5.3, slow) } else { Curve::tween(0.15, quick) };
    let line = el()
        .key("progress")
        .absolute(0.0, -2.0)
        .w_full()
        .h(2.0)
        .radius(1.0)
        .fill(t.primary)
        .box_shadow(Shadow { blur: 6.0, spread: 1.0, color: t.ring, ..Shadow::default() })
        .origin(0.0, 0.5)
        .scale_xy(if loading { 0.9 } else { 0.04 }, 1.0)
        .scale_motion(curve)
        .opacity(if loading { 1.0 } else { 0.0 })
        .a11y_hidden();
    el().key("progress-place").w_full().h(0.0).child(line)
}

/// How many warnings and errors the page has, once it has any. Opens its console.
fn said_button(said: &[BrowserSaid], look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    if said.is_empty() {
        return None;
    }
    let errors = said.iter().any(|it| it.level == "error" || it.level == "assert");
    let ink = if errors { theme.error } else { theme.attention };
    let sign = if errors { &icons::ALERT_CIRCLE } else { &icons::ALERT_TRIANGLE };
    Some(
        row()
            .key("console")
            .h(size::TARGET)
            .px(6.0)
            .gap(4.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover(theme.t.accent)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(format!("{}: {}", texts.browser_console, said.len()))
            .help(texts.browser_console)
            .keeps_focus()
            .on_press(|app: &mut App| app.browser.console = !app.browser.console)
            .child(icon(sign, 14.0).color(ink).a11y_hidden())
            .child(text(said.len().to_string()).font(font::SMALL_MEDIUM).color(ink)),
    )
}

/// Everything else that can be done with the page.
fn menu(app: &App, page: &BrowserPage, shown: bool, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let view = app.browser.view;
    let trigger = icon_button(look, &icons::ELLIPSIS_VERTICAL, texts.browser_more);
    let trigger = trigger.size(size::TARGET, size::TARGET);
    let entry = |key: &str, name: &str, enabled: bool| {
        MenuItem::new(name.to_owned()).key(key.to_owned()).aria_disabled(!enabled)
    };
    let colors = [
        (None, texts.system, "system"),
        (Some(false), texts.light, "light"),
        (Some(true), texts.dark, "dark"),
    ]
    .map(|(dark, name, key)| {
        let item = MenuItem::new(name).key(format!("colors-{key}")).radio(view.dark == dark);
        MenuEntry::item(item.on_select(move |app: &mut App| {
            app.browser.menu.close();
            app.view_browser(View { dark, ..app.browser.view });
        }))
    });
    let colors = entry("colors", texts.appearance, true)
        .submenu(colors.into(), app.browser.colors)
        .on_submenu(|app: &mut App, open| app.browser.colors = open);
    let devices = if view.size.is_some() { texts.browser_devices_hide } else { texts.browser_devices };
    let console = if app.browser.console { texts.browser_console_close } else { texts.browser_console };
    Menu::new("browser-more")
        .label(texts.browser_more)
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .gutter(6.0)
        .boundary(crate::view::BELOW_BAR)
        .open_state(&app.browser.menu, |app: &mut App| &mut app.browser.menu)
        .item(entry("new-tab", texts.browser_new_tab, true).on_select(App::new_browser_tab))
        .item(
            entry("reload-all", texts.browser_reload_all, shown && !page.url.is_empty())
                .on_select(send(BrowserInput::ReloadAll)),
        )
        .item(entry("find", texts.find_in_page, shown).on_select_tx(App::find_in_page))
        .item(entry("devices", devices, true).on_select(App::toggle_devices))
        .item(
            entry("log", console, true).on_select(|app: &mut App| app.browser.console = !app.browser.console),
        )
        .item(colors)
        .separator()
        .custom(zoom(view, look))
        .separator()
        .item(profiles(app, look))
        .item(
            entry("cookies", texts.browser_clear_cookies, shown)
                .on_select(send(BrowserInput::Forget { cookies: true })),
        )
        .item(
            entry("cache", texts.browser_clear_cache, shown)
                .on_select(send(BrowserInput::Forget { cookies: false })),
        )
        .build(&theme.kit, layer)
}

/// Which logins the page is seen with.
fn profiles(app: &App, look: &Look) -> MenuItem {
    let texts = look.texts;
    let now = app.profile_beside();
    let own = app.browser.place.as_ref().is_some_and(|(_, whose)| whose.1.is_some());
    let all = app.profiles_offered().into_iter().enumerate().map(|(at, profile)| {
        let item = MenuItem::new(app.profile_name(profile, texts)).key(format!("profile-{at}"));
        MenuEntry::item(item.radio(profile == now).on_select(move |app: &mut App| {
            app.browser.menu.close();
            app.browse_as(profile);
        }))
    });
    // A thread's own browser has no logins, and none can be given to it.
    MenuItem::new(texts.browser_profile.replace("{name}", &app.profile_name(now, texts)))
        .key("profiles")
        .aria_disabled(own)
        .submenu(all.collect(), app.browser.profiles)
        .on_submenu(|app: &mut App, open| app.browser.profiles = open)
}

/// Changes the zoom without closing the menu.
fn zoom(view: View, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let to = |glyph, said, key: &str, kind, next: View| {
        let button = Button::sign(glyph, said).kind(kind).size(Size::Xs);
        button.build(look, move |app: &mut App| app.view_browser(next)).key(key.to_owned())
    };
    let percent = text(format!("{} %", view.zoom)).key("percent").font(font::SMALL).color(t.muted_foreground);
    let changes = row()
        .key("changes")
        .gap(4.0)
        .center_y()
        .child(to(&icons::MINUS, texts.browser_zoom_out, "smaller", Kind::Outline, view.zoomed(false)))
        .child(row().key("now").min_w(48.0).center().child(percent))
        .child(to(&icons::PLUS, texts.browser_zoom_in, "larger", Kind::Outline, view.zoomed(true)))
        .child(to(
            &icons::ROTATE_CCW,
            texts.browser_zoom_reset,
            "usual",
            Kind::Ghost,
            View { zoom: 100, ..view },
        ));
    row()
        .key("zoom")
        .w_full()
        .min_h(28.0)
        .pl(12.0)
        .pr(8.0)
        .py(4.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(text(texts.browser_zoom).key("name").font(font::UI).color(t.foreground))
        .child(changes)
}
