//! What stands in place of a page: where one can go from an empty tab, and why a page did not come. After DevBench,
//! see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look, Size, Texts, empty as nothing};
use crucible_proto::{BrowserInput, BrowserPage};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, ScrollSpec, SurfaceFit, TextStyle, col, el, icon, row, spacer, text};

use super::visits::{Visit, host, short};
use crate::app::App;
use crate::overview::ago;

/// As wide as the lists get.
const ROOM: f32 = 576.0;
/// So many of the last pages are offered.
const MOST: usize = 8;
/// A tab nobody went anywhere with yet.
const BLANK: &str = "about:blank";

/// A page that could not be shown.
static BROKEN: Icon = Icon {
    name: "page-broken",
    view: 64.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="2.5"><path d="M16 12 48 12 48 52 16 52Z"/><path stroke-linecap="round" d="M22 22 42 22M22 30 36 30M22 38 40 38"/><path stroke-linecap="round" d="M52 8 12 56"/></g>"#,
};

/// What is shown instead of the page's picture, if anything.
pub(super) fn instead(app: &App, page: &BrowserPage, look: &Look) -> Option<El> {
    if let Some(failed) = &page.failed {
        return Some(unreachable(app, &page.url, failed, look));
    }
    // One that just starts has no address at all.
    let blank = page.url == BLANK || app.browser.tabs.is_empty() && app.browser.listed;
    (blank && !page.loading).then(|| empty(app, look))
}

/// The last pages, and what listens on the computer of the thread.
fn empty(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let recent = app.visits.of(app.thread().and_then(|it| it.project)).iter().take(MOST);
    let recent: Vec<_> = recent.enumerate().map(|(at, it)| visited(app, at, it, look)).collect();
    let servers = app.servers.iter().flat_map(|it| it.ports.iter().map(move |port| (it, *port)));
    let servers: Vec<_> = servers
        .map(|(program, port)| {
            let name = if program.name.is_empty() { texts.browser_listening } else { &program.name };
            let url = format!("http://localhost:{port}/");
            place(app, format!("server-{port}"), name, format!("localhost:{port}"), url, look)
        })
        .collect();
    if recent.is_empty() && servers.is_empty() {
        return nothing(look, &icons::WORLD, texts.browser_empty, texts.browser_empty_why, None);
    }
    let t = &look.theme.t;
    let part = |key: &str, glyph: &'static Icon, title: &str, rows: Vec<El>, why: Option<&str>| {
        (!rows.is_empty()).then(|| {
            let head = row()
                .key("head")
                .gap(8.0)
                .center_y()
                .child(icon(glyph, 16.0).color(t.muted_foreground).a11y_hidden())
                .child(
                    text(title.to_owned()).font(font::UI_MEDIUM).color(t.muted_foreground).role("heading"),
                );
            let line = |at: usize| {
                el().key(format!("line-{at}")).w_full().h(1.0).fill(t.border.alpha(0.6 * t.border.a))
            };
            let rows = rows.into_iter().enumerate();
            let rows = rows.flat_map(|(at, it)| [(at > 0).then(|| line(at)), Some(it)]).flatten();
            let list = col()
                .key("list")
                .w_full()
                .radius(12.0)
                .clip_rounded(12.0)
                .border(1.0, t.border.alpha(0.7 * t.border.a))
                .fill(t.background)
                .children(rows);
            let why = why.map(|it| {
                let said = text(it.to_owned()).font(font::SMALL).color(t.muted_foreground).wrap();
                row().key("why").px(4.0).child(said.shrink())
            });
            col().key(key.to_owned()).w_full().gap(12.0).child(head).child(list).children(why)
        })
    };
    let all = col()
        .key("places")
        .w_full()
        .max_w(ROOM)
        .gap(24.0)
        .children(part("recent", &icons::HISTORY, texts.browser_recent, recent, None))
        .children(part(
            "servers",
            &icons::RADIO_TOWER,
            texts.browser_servers,
            servers,
            Some(texts.browser_servers_why),
        ));
    scrolled("start", 20.0, 32.0, all, look)
}

/// `inside` in the middle, scrolled where it is higher than there is room.
fn scrolled(key: &str, side: f32, above: f32, inside: El, look: &Look) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(look.theme.t.background)
        .scroll(ScrollSpec::default())
        .items_center()
        .px(side)
        .py(above)
        .child(inside)
}

fn visited(app: &App, at: usize, visit: &Visit, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (label, since) = (short(&visit.url), ago(visit.at, app.now, texts));
    let (title, said) = if visit.title.is_empty() {
        (label, since)
    } else {
        (visit.title.as_str(), format!("{label} · {since}"))
    };
    let key = format!("visit-{at}");
    let url = visit.url.clone();
    let forget = row()
        .key("forget")
        .size(size::TARGET, size::TARGET)
        .center()
        .radius(4.0)
        .hover_fill(t.accent)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(texts.browser_forget.replace("{url}", label))
        .focusable(true)
        .group_opacity(0.0, 1.0)
        .child(icon(&icons::X, 14.0).color(t.muted_foreground).a11y_hidden())
        .on_press(move |app: &mut App| {
            let project = app.thread().and_then(|it| it.project);
            app.visits.forget(project, &url);
        });
    let open = place(app, "open".into(), title, said, visit.url.clone(), look).min_w(0.0).grow(1.0);
    row().key(key).w_full().pr(11.0).center_y().hover_group().child(open).child(forget)
}

/// A line that opens `url`.
fn place(app: &App, key: String, title: &str, said: String, url: String, look: &Look) -> El {
    let t = &look.theme.t;
    let line = |key: &str, words: String, font: TextStyle, ink| {
        text(words).key(key.to_owned()).font(font).color(ink).truncate().w_full()
    };
    let label = format!("{title}, {said}");
    let sign = match app.page_icon(&url) {
        Some(it) => {
            el().key("icon").size(28.0, 28.0).clip_rounded(4.0).pixels_fit(it, SurfaceFit::Fit).a11y_hidden()
        }
        None => small_page(look),
    };
    row()
        .key(key)
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .hover_fill(t.accent.alpha(0.4 * t.accent.a))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label)
        .focusable(true)
        .child(sign)
        .child(
            col()
                .key("words")
                .grow(1.0)
                .min_w(0.0)
                .child(line("title", title.to_owned(), font::UI_MEDIUM, t.foreground))
                .child(line("said", said, font::SMALL, t.muted_foreground)),
        )
        .on_press(move |app: &mut App| app.go_in_browser(url.clone()))
}

/// A small drawing of a window with a page.
fn small_page(look: &Look) -> El {
    let t = &look.theme.t;
    let ball = |key: &str, ink: rune::Color| {
        el().key(key.to_owned()).size(3.0, 3.0).radius(1.5).fill(ink.alpha(0.8))
    };
    let line = |key: &str, wide: f32, ink: f32| {
        el().key(key.to_owned()).size(wide, 2.0).radius(1.0).fill(t.muted_foreground.alpha(ink))
    };
    let balls = row()
        .key("balls")
        .gap(2.0)
        .child(ball("red", t.destructive))
        .child(ball("yellow", t.warning))
        .child(ball("green", t.success));
    col()
        .key("page")
        .size(28.0, 28.0)
        .radius(4.0)
        .padding(4.0)
        .gap(2.0)
        .fill(t.card)
        .border(1.0, t.border.alpha(0.6 * t.border.a))
        .a11y_hidden()
        .child(balls)
        .child(
            col().key("lines").pt(1.0).gap(2.0).child(line("one", 18.0, 0.3)).child(line("two", 11.0, 0.2)),
        )
}

/// The page did not come, and why.
fn unreachable(app: &App, url: &str, failed: &str, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let code = failed.trim_start_matches("net::");
    let quiet = |words: &str| text(words.to_owned()).font(font::UI).color(t.muted_foreground).wrap().shrink();
    let why = row()
        .w_full()
        .child(text(host(url).to_owned()).key("host").font(font::HEADING).color(t.foreground).truncate())
        .child(quiet(&format!(": {}.", reason(code, texts))).key("said"));
    let tries = app.browser.details.then(|| {
        let point = |(at, it): (usize, &'static str)| {
            row()
                .key(format!("try-{at}"))
                .w_full()
                .gap(10.0)
                .pl(6.0)
                .child(
                    el().key("dot").size(4.0, 4.0).radius(2.0).mt(8.0).fill(t.muted_foreground).a11y_hidden(),
                )
                .child(quiet(it))
        };
        let tries = [texts.browser_try_connection, texts.browser_try_server, texts.browser_try_proxy];
        col()
            .key("tries")
            .w_full()
            .mt(24.0)
            .padding(16.0)
            .gap(4.0)
            .radius(8.0)
            .fill(t.muted.alpha(0.4 * t.muted.a))
            .border(1.0, t.border)
            .child(text(texts.browser_try).font(font::UI_MEDIUM).color(t.foreground).pb(4.0))
            .children(tries.into_iter().enumerate().map(point))
    });
    let more = if app.browser.details { texts.browser_details_hide } else { texts.browser_details };
    let more = Button::new(more).size(Size::Sm).build(look, |app: &mut App| {
        app.browser.details = !app.browser.details;
    });
    let again = Button::new(texts.browser_retry).kind(Kind::Main).size(Size::Sm);
    let again = again.build(look, |app: &mut App| app.browser.send(&BrowserInput::Reload));
    let inside = col()
        .key("why")
        .role("alert")
        .w_full()
        .max_w(ROOM)
        .grow(1.0)
        .child(icon(&BROKEN, 48.0).color(t.muted_foreground.alpha(0.7 * t.muted_foreground.a)).a11y_hidden())
        .child(
            text(texts.browser_unreachable)
                .key("title")
                .font(TextStyle::new(24.0, 600.0).lh(30.0))
                .color(t.foreground)
                .wrap()
                .mt(24.0)
                .role("heading"),
        )
        .child(why.key("reason").mt(12.0))
        .children(tries)
        .child(
            text(if code.is_empty() { "ERR_FAILED".to_owned() } else { code.to_owned() })
                .key("code")
                .font(font::SMALL)
                .color(t.muted_foreground.alpha(0.7 * t.muted_foreground.a))
                .mt(32.0),
        )
        .child(spacer())
        .child(
            row()
                .key("acts")
                .w_full()
                .pt(32.0)
                .center_y()
                .child(more.key("details"))
                .child(spacer())
                .child(again.key("again")),
        );
    scrolled("unreachable", 32.0, 64.0, inside, look)
}

/// Chromium's name of an error in the words of a person.
fn reason<'a>(code: &'a str, texts: &'a Texts) -> &'a str {
    match code {
        "" => texts.browser_error,
        "ERR_NAME_NOT_RESOLVED" | "ERR_NAME_RESOLUTION_FAILED" => texts.browser_error_name,
        "ERR_CONNECTION_REFUSED" => texts.browser_error_refused,
        "ERR_CONNECTION_RESET" => texts.browser_error_reset,
        "ERR_CONNECTION_CLOSED" => texts.browser_error_closed,
        "ERR_CONNECTION_TIMED_OUT" | "ERR_TIMED_OUT" => texts.browser_error_late,
        "ERR_INTERNET_DISCONNECTED" => texts.browser_error_offline,
        "ERR_CERT_AUTHORITY_INVALID" => texts.browser_error_authority,
        "ERR_CERT_COMMON_NAME_INVALID" => texts.browser_error_common_name,
        "ERR_CERT_DATE_INVALID" => texts.browser_error_date,
        "ERR_TOO_MANY_REDIRECTS" => texts.browser_error_redirects,
        code => code,
    }
}

/// The tab or its browser ended.
pub(super) fn ended(key: &str, said: String, look: &Look) -> El {
    let t = &look.theme.t;
    let again =
        Button::new(look.texts.browser_again).size(Size::Sm).build(look, App::browse_anew).key("again");
    col()
        .key(key.to_owned())
        .w_full()
        .grow(1.0)
        .center()
        .gap(8.0)
        .padding(12.0)
        .child(text(said).font(font::SMALL).color(t.muted_foreground).wrap().role("alert"))
        .child(again)
}
