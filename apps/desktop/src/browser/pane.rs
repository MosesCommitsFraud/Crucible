//! The browser beside the chat: its bar, its tabs, the page and the page's console.

use std::sync::PoisonError;

use crucible_kit::{Button, Kind, Look, Size as High, button, icon_button};
use crucible_proto::{BrowserInput, BrowserPage, BrowserSaid, PointerButton};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, KeyEvent, ScrollSpec, SurfaceFit, Tx, col, icon, row, spacer, text};

use super::{Browsing, PAGE, asks, bar, devices, find, lock, pointer, start};
use crate::app::App;

pub fn browser(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let browsing = &app.browser;
    let live = lock(&browsing.live);
    let page = &live.page;
    let shown = browsing.screening.lock().unwrap_or_else(PoisonError::into_inner).is_some();
    let head = bar::bar(app, page, &live.said, shown, look, layer);
    // A thread another agent started has a browser of its own, without the user's logins.
    let own = browsing.place.as_ref().is_some_and(|(_, whose)| whose.1.is_some()).then(|| {
        text(texts.browser_own_profile)
            .key("own")
            .font(font::SMALL)
            .color(theme.muted)
            .px(12.0)
            .py(4.0)
            .wrap()
    });
    let ended = instead(app, page, live.ended.as_ref(), look);
    let sized = browsing.view.size.filter(|_| ended.is_none());
    let sized = sized.map(|it| devices::devices(app, it, look, layer));
    let name = if page.title.is_empty() { texts.browser_page.to_owned() } else { page.title.clone() };
    let finding = find::bar(app, &live, look);
    let console = browsing.console.then(|| console(&live.said, look));
    drop(live);
    let body = place(app, ended, name, false, look, layer);
    col()
        .key("browser")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(head)
        .children(own)
        .children(control(app, look))
        .children(tabs(browsing, look))
        .children(sized)
        .children(finding)
        .child(body)
        .children(console)
}

/// What there is to say or to do where no page can be shown.
fn instead(app: &App, page: &BrowserPage, ended: Option<&String>, look: &Look) -> Option<El> {
    let (browsing, texts) = (&app.browser, look.texts);
    match (&browsing.failed, ended) {
        (Some(_), _) if browsing.missing => Some(missing(browsing, look)),
        (Some(failed), _) => Some(start::ended("failed", failed.clone(), look)),
        (None, Some(ended)) if ended.is_empty() => {
            Some(start::ended("ended", texts.browser_gone.to_owned(), look))
        }
        (None, Some(ended)) => Some(start::ended("ended", format!("{}: {ended}", texts.browser_gone), look)),
        (None, None) => start::instead(app, page, look),
    }
}

/// The page above the chat.
pub fn floating(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let live = lock(&app.browser.live);
    let ended = instead(app, &live.page, live.ended.as_ref(), look);
    let title = &live.page.title;
    let name = if title.is_empty() { look.texts.browser_page.to_owned() } else { title.clone() };
    drop(live);
    place(app, ended, name, true, look, layer).h_full()
}

/// What the page asks lies above it, also where it did not come yet.
fn place(app: &App, ended: Option<El>, name: String, floats: bool, look: &Look, layer: &mut Vec<El>) -> El {
    let browsing = &app.browser;
    let shown = ended.is_none();
    let live = lock(&browsing.live);
    let above = asks::above(browsing, live.ask.as_ref(), live.downloaded.first(), look);
    drop(live);
    let body = ended.unwrap_or_else(|| picture(browsing, name, floats, look));
    let choices = if shown { asks::choices(browsing, look, layer) } else { None };
    let pointer = if shown { pointer::pointer(browsing, look) } else { None };
    col()
        .key("page-place")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_rounded(0.0)
        .child(body)
        .children(choices)
        .children(pointer)
        .children(above)
}

/// Who has the browser. Only where agents may use it is there something to take over from them.
fn control(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let controlled = app.browser.controlled;
    let agents = app.agents_browse(app.thread().and_then(|it| it.project));
    if !agents && !controlled {
        return None;
    }
    let (said, act) = if controlled {
        (texts.browser_held, texts.browser_give_control)
    } else {
        (texts.browser_shared, texts.browser_take_control)
    };
    let act = Button::new(act).size(High::Xs).enabled(app.browser.place.is_some());
    let said = text(said).key("said").font(font::SMALL).color(t.muted_foreground).wrap().shrink();
    let bar = row()
        .key("browser-control")
        .w_full()
        .px(8.0)
        .gap(8.0)
        .center_y()
        .justify_between()
        .child(said.role("status"))
        .child(act.build(look, App::hold_browser).key("control"));
    Some(bar::lined(bar, 33.0, t.border).key("control-lined"))
}

fn tabs(browsing: &Browsing, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    if browsing.tabs.len() < 2 {
        return None;
    }
    let tabs = browsing.tabs.iter().enumerate().map(|(at, tab)| {
        let chosen = browsing.shown.as_ref() == Some(&tab.id);
        let name = if tab.title.is_empty() { tab.url.clone() } else { tab.title.clone() };
        let (id, closing) = (tab.id.clone(), tab.id.clone());
        let close = row()
            .key("close")
            .size(size::TARGET, size::TARGET)
            .center()
            .radius(4.0)
            .hover_fill(theme.line)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(format!("{}: {name}", texts.browser_close_tab))
            .help(texts.browser_close_tab)
            .child(icon(&icons::X, 12.0).color(theme.muted).a11y_hidden())
            .on_press(move |app: &mut App| app.close_browser_tab(closing.clone()));
        let tab = row()
            .key(format!("browser-tab-{at}"))
            .h(size::ROW)
            .pl(10.0)
            .pr(2.0)
            .gap(6.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .cursor(Cursor::Pointer)
            .role("tab")
            .label(name.clone())
            .a11y_selected(chosen)
            .focusable(true)
            .on_press(move |app: &mut App| app.show_browser_tab(id.clone()))
            .child(text(name).font(font::SMALL).color(theme.text).truncate().max_w(180.0))
            .child(close);
        if chosen { crucible_kit::raised(look, tab) } else { tab.hover_fill(theme.raised) }
    });
    let new = bar::sign(&icons::PLUS, texts.browser_new_tab).kind(Kind::GhostMuted);
    Some(
        row()
            .key("browser-tabs")
            .w_full()
            .px(8.0)
            .py(4.0)
            .gap(4.0)
            .center_y()
            .scroll_x()
            .role("tablist")
            .label(texts.browser_tabs)
            .children(tabs)
            .child(new.build(look, App::new_browser_tab).key("new-tab")),
    )
}

/// There is no Chromium, but one can be downloaded.
fn missing(browsing: &Browsing, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let install = if browsing.installing {
        text(texts.browser_installing).key("installing").font(font::UI).color(theme.muted)
    } else {
        button(look, texts.browser_install, true, true, App::install_browser).key("install")
    };
    col()
        .key("missing")
        .w_full()
        .grow(1.0)
        .center()
        .gap(12.0)
        .px(24.0)
        .py(16.0)
        .child(text(texts.browser_missing).font(font::UI).color(theme.muted).wrap().max_w(420.0))
        .child(install)
}

/// The page itself, which takes the pointer and the keys.
fn picture(browsing: &Browsing, name: String, floats: bool, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (wide, high) = browsing.pixels.size();
    let scale = browsing.size.2.max(0.5) / browsing.shown_at();
    // In the page's own size at the zoom, so that a place on it is a place in the page.
    let picture = rune::el()
        .key("picture")
        .size(wide as f32 / scale, high as f32 / scale)
        .pixels_fit(&browsing.pixels, SurfaceFit::Fit)
        .a11y_hidden();
    let pictured = row().key("pictured").w_full().child(spacer()).child(picture).child(spacer());
    let sized = browsing.view.size.is_some() && !floats;
    let pictured = if sized { pictured.h_full().center_y() } else { pictured };
    // Around a page of its own size, so that its edges show.
    let around = if sized { theme.raised } else { theme.card };
    let starting = (wide == 0).then(|| {
        text(texts.browser_starting).key("starting").font(font::UI).color(theme.muted).px(16.0).py(16.0)
    });
    col()
        .key(PAGE)
        .w_full()
        .grow(1.0)
        // The picture of the size before must not hold its place open.
        .min_h(0.0)
        .min_w(0.0)
        .clip_rounded(0.0)
        .fill(around)
        .role("image")
        .label(name)
        .focusable(true)
        .on_layout_tx(move |app: &mut App, [_, _, width, height], tx: &mut Tx| {
            if floats {
                app.browser_floated(width, tx.scale());
            } else {
                app.browser_laid_out(width, height, tx.scale());
            }
        })
        .on_pointer_move_local(|app: &mut App, at: rune::PointerEvent, _: &mut Tx| {
            app.point_in_page(at.x, at.y);
        })
        .on_pressing_change(|app: &mut App, down: bool, tx: &mut Tx| {
            if down {
                tx.focus(PAGE, false);
            }
            app.press_in_page(down, PointerButton::Left);
        })
        .on_secondary_press(|app: &mut App, _, _: &mut Tx| {
            app.press_in_page(true, PointerButton::Right);
            app.press_in_page(false, PointerButton::Right);
        })
        .on_wheel(|app: &mut App, wheel: rune::WheelEvent, _: &mut Tx| {
            let (x, y) = app.in_page(wheel.x, wheel.y);
            app.browser.send(&BrowserInput::Wheel { x, y, dx: -wheel.dx, dy: -wheel.dy });
            true
        })
        .on_key(|app: &mut App, key: &KeyEvent, tx: &mut Tx| app.type_in_page(key, tx))
        .children(starting)
        .child(pictured)
}

/// The page's warnings and errors, below it.
fn console(said: &[BrowserSaid], look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let close = icon_button(look, &icons::X, texts.browser_console_close)
        .key("close-console")
        .on_press(|app: &mut App| app.browser.console = false);
    let head = row()
        .key("head")
        .w_full()
        .pl(12.0)
        .pr(4.0)
        .center_y()
        .child(text(texts.browser_console).font(font::SMALL_MEDIUM).color(theme.text))
        .child(spacer())
        .child(close);
    let lines = said.iter().enumerate().map(|(at, it)| {
        let error = it.level == "error" || it.level == "assert";
        let (sign, ink) = if error {
            (&icons::ALERT_CIRCLE, theme.error)
        } else {
            (&icons::ALERT_TRIANGLE, theme.attention)
        };
        row()
            .key(format!("said-{at}"))
            .w_full()
            .px(12.0)
            .py(4.0)
            .gap(8.0)
            .child(icon(sign, 14.0).color(ink).a11y_hidden().mt(3.0))
            .child(text(it.text.clone()).font(font::CODE).color(theme.text).wrap().shrink())
    });
    let empty = said.is_empty().then(|| {
        text(texts.browser_console_empty).key("empty").font(font::SMALL).color(theme.muted).px(12.0).py(4.0)
    });
    col()
        .key("browser-console")
        .role("log")
        .label(texts.browser_console)
        .w_full()
        .h(180.0)
        .child(row().key("rule").w_full().h(1.0).fill(theme.line))
        .child(head)
        .child(
            col()
                .key("lines")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .pb(6.0)
                .children(empty)
                .children(lines),
        )
}
