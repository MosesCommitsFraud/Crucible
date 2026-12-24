//! What this program is, which version of it runs, and whose work it contains.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, icon, row, text};

use crate::app::App;
use crate::licenses;
use crate::machine::system;
use crate::settings::{Page, Pick, group, line};
use crate::updates::sign::said;
use crate::updates::{Stage, Track};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What a report about a problem has to say first.
fn written(app: &App) -> String {
    let own = format!("Crucible {VERSION}, {} {}", system(), std::env::consts::ARCH);
    match &app.daemon.version {
        Some(daemon) if daemon != VERSION => format!("{own}, daemon {daemon}"),
        _ => own,
    }
}

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let value = |it: String| text(it).key("value").font(font::UI).color(theme.muted).selectable(true);
    let daemon = app.daemon.version.clone().unwrap_or_else(|| texts.version_unknown.to_owned());
    let around = format!("{} {}", system(), std::env::consts::ARCH);
    let open = Button::new(texts.open_page).kind(Kind::Outline).size(Size::Sm).said(texts.welcome_page);
    let open = open.build(look, |app: &mut App| app.start_again_with(false)).key("open");
    let view =
        Button::new(texts.open_licenses_view).kind(Kind::Outline).size(Size::Sm).said(texts.open_licenses);
    let view = view.build(look, |app: &mut App| app.show_page(Page::Licenses)).key("view");
    let updates = app.updates.on().then(|| [newer(app, look), track(app, look, layer)]);
    let own = updates.into_iter().flatten().chain([
        line(look, texts.daemon, None).key("daemon").child(value(daemon)),
        line(look, texts.system, None).key("system").child(value(around)),
        line(look, texts.license, None).key("license").child(value("MIT".into())),
        line(look, texts.open_licenses, Some(texts.open_licenses_detail)).key("licenses").child(view),
        line(look, texts.welcome_page, Some(texts.welcome_page_detail)).key("welcome").child(open),
    ]);
    let own = group(look, "app", None, own.collect());
    // All others are on a page of their own.
    let notices = licenses::all().works.iter().filter(|it| it.credit).enumerate().map(|(at, work)| {
        let open = app.notice == Some(at);
        let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        let head = line(look, &work.name, None)
            .key("head")
            .cursor(Cursor::Pointer)
            .role("button")
            .label(work.name.clone())
            .expanded(open)
            .focusable(true)
            .child(icon(chevron, 14.0).color(theme.muted).a11y_hidden())
            .on_press(move |app: &mut App| app.notice = (app.notice != Some(at)).then_some(at));
        let body = open.then(|| licenses::body(work, look).px(14.0));
        col().key(format!("notice-{at}")).w_full().child(head).children(body)
    });
    vec![head(app, look), own, group(look, "notices", Some(texts.work_of_others), notices.collect())]
}

/// The sign and the name of the program, and which version runs. A press on that copies what a report has to say
/// first.
fn head(app: &App, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let all = written(app);
    let version = row()
        .key("version")
        .h(size::ROW)
        .px(10.0)
        .gap(6.0)
        .center()
        .radius(size::CONTROL_RADIUS)
        .border(1.0, theme.line)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(texts.version_copy.replace("{version}", VERSION))
        .help(all.clone())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(text(format!("{} {VERSION}", texts.version)).font(font::SMALL_MEDIUM).color(theme.muted))
        .child(icon(&icons::COPY, 13.0).color(theme.muted).a11y_hidden())
        .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(all.clone()));
    col()
        .key("about")
        .w_full()
        .pt(24.0)
        .pb(40.0)
        .gap(8.0)
        .items_center()
        .child(icon(&icons::CRUCIBLE, 72.0).color(theme.text).a11y_hidden())
        .child(text("Crucible").key("crucible").font(font::QUESTION).color(theme.text))
        .child(text(texts.about_detail).key("what").font(font::UI).color(theme.muted).wrap())
        .child(row().key("which").pt(8.0).child(version))
}

/// Whether there is a newer version, and what there is to do about it.
fn newer(app: &App, look: &Look) -> El {
    let (texts, updates) = (look.texts, &app.updates);
    let detail = if updates.offer().is_some() { texts.newer_there } else { texts.version_now };
    let words = match &updates.stage {
        Stage::Idle => texts.newer_look_button,
        Stage::Looking => texts.newer_looking_button,
        Stage::Current => texts.newer_none_button,
        Stage::Offered(_) => texts.newer_load_button,
        Stage::Loading(..) => texts.newer_loading_button,
        Stage::Loaded(..) => texts.install,
    };
    let said = said(updates, texts);
    let go = Button::new(words).size(Size::Sm).help(&said).enabled(!updates.busy());
    let go = go.build(look, App::go_on_updating).key("go");
    line(look, texts.updates, Some(detail)).key("updates").child(go)
}

fn track(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let choices = [texts.track_stable, texts.track_preview];
    let chosen = Track::ALL.iter().position(|it| *it == app.settings.track);
    let about = (texts.track, Some(texts.track_detail));
    let choose = |app: &mut App, at: usize, _: &mut Tx| {
        if let Some(track) = Track::ALL.get(at) {
            app.follow_track(*track);
        }
    };
    let (name, detail) = about;
    Pick { key: "track", name, detail, choices: &choices, chosen, usual: 0, wide: 160.0, picture: None }
        .build(app, look, layer, choose)
}
