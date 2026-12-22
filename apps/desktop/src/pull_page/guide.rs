//! The guide through what a pull request changes: a list of stops beside the one that is read. It looks and works as in
//! DevBench, see THIRD_PARTY_NOTICES.md.

mod notes;
mod rail;
mod stop;

use crucible_kit::{Button, Kind, Look, Size, Tone, alert, alert_button, centered, spinner};
use crucible_proto::{Guide, GuideRun, Pull};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextStyle, col, icon, row, text};

use super::{ghosts, line, small};
use crate::app::App;
use crate::reason;

/// From here on the list of stops stands beside the stop, and from there on its notes do too.
const BESIDE: f32 = 896.0;
const ROOMY: f32 = 1440.0;
const WIDEST: f32 = 1600.0;
/// How wide words get.
const WORDS: f32 = 448.0;

pub fn guide(app: &App, pull: &Pull, look: &Look, wide: f32) -> El {
    let Some(now) = app.guide_now() else { return ghosts(look) };
    match &now.guide {
        Some(guide) => tour(app, pull, guide, now.run.as_ref(), look, wide),
        None => without(app, now.run.as_ref(), look),
    }
}

fn failure(run: Option<&GuideRun>) -> Option<&str> {
    match run? {
        GuideRun::Failed { said, .. } => Some(said),
        GuideRun::Running { .. } => None,
    }
}

/// Before there is one.
fn without(app: &App, run: Option<&GuideRun>, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (running, failed) = (app.is_guiding(), failure(run));
    let (title, said) = match failed {
        _ if running => (texts.guide_writing, texts.guide_writing_detail),
        Some(_) => (texts.guide_not_written, texts.guide_check_model),
        None => (texts.no_guide, texts.no_guide_detail),
    };
    let button = if running {
        let words = Button::new(texts.guide_reading).before(spinner(look, 14.0, t.muted_foreground));
        words.enabled(false)
    } else {
        Button::new(if failed.is_some() { texts.try_again } else { texts.write_guide })
            .glyph(&icons::SCROLL_TEXT)
            .sign_size(14.0)
    };
    let button = button.kind(Kind::Outline).size(Size::Sm).build(look, App::write_guide);
    let failed = failed.filter(|_| !running).map(|it| details(app, it, look));
    super::scrolls(
        "guide",
        [col()
            .key("without")
            .w_full()
            .px(16.0)
            .py(40.0)
            .gap(8.0)
            .items_center()
            .child(text(title).key("title").font(font::UI_MEDIUM).color(t.foreground))
            .child(centered(said, font::SMALL, t.muted_foreground, WORDS).key("said"))
            .child(button.key("write"))
            .children(failed)],
    )
}

/// What the agent itself said, for whoever wants to know.
fn details(app: &App, said: &str, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let open = app.guides.details;
    let arrow = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let turn = row()
        .key("turn")
        .h(size::TARGET)
        .gap(4.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(texts.technical_details)
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(icon(arrow, 14.0).color(t.muted_foreground).a11y_hidden())
        .child(small(texts.technical_details, t.muted_foreground))
        .on_press(|app: &mut App| app.guides.details = !app.guides.details);
    let mono = TextStyle { size: 12.0, line_height: 16.0, ..look.theme.fonts.code };
    let said = open.then(|| {
        let said =
            text(said.to_owned()).font(mono).color(t.foreground).wrap().wrap_anywhere().selectable(true);
        col()
            .key("words")
            .w_full()
            .max_h(160.0)
            .px(12.0)
            .py(12.0)
            .radius(8.0)
            .border(1.0, t.border)
            .fill(t.muted.alpha(t.muted.a * 0.4))
            .scroll(rune::ScrollSpec::default())
            .child(said)
    });
    col().key("details").w_full().max_w(512.0).gap(4.0).items_center().child(turn).children(said)
}

/// Says that another one is being written, or should be.
fn banner(app: &App, pull: &Pull, guide: &Guide, run: Option<&GuideRun>, look: &Look) -> Option<El> {
    let texts = look.texts;
    let again = || alert_button(texts.rewrite).build(look, App::write_guide).key("rewrite");
    let banner = if app.is_guiding() {
        alert(look, Tone::Info, &icons::LOADER_CIRCLE, "", texts.guide_rewriting, [])
    } else if let Some(said) = failure(run) {
        let failed = alert(look, Tone::Error, &icons::CIRCLE_ALERT, "", texts.guide_not_rewritten, [again()]);
        return Some(col().key("banner").w_full().gap(4.0).child(failed).child(details(app, said, look)));
    } else if guide.head != pull.head {
        alert(look, Tone::Warning, &icons::TRIANGLE_ALERT, "", texts.guide_is_old, [again()])
    } else {
        return None;
    };
    Some(banner.key("banner"))
}

fn tour(app: &App, pull: &Pull, guide: &Guide, run: Option<&GuideRun>, look: &Look, wide: f32) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let tour = app.tour();
    let (beside, roomy) = (wide >= BESIDE, wide >= ROOMY);
    let missing = app.pulls.files_failed.as_ref().map(|it| {
        let said = texts.guide_no_diff.replacen("{}", &reason::said(it, texts), 1);
        small(said, muted).key("missing").wrap()
    });
    let stop = match guide.stops.get(tour.at) {
        Some(stop) => stop::stop(app, guide, stop, &tour, look, wide),
        None => text(texts.guide_empty).key("nothing").font(font::UI).color(muted).wrap(),
    };
    let main = col()
        .key("main")
        .w(0.0)
        .grow(1.0)
        .gap(16.0)
        .children(banner(app, pull, guide, run, look))
        .children(missing)
        .child(stop);
    let list = beside.then(|| rail::rail(guide, &tour, true, look).w(256.0).sticky_top(16.0));
    let (gap, side) = if roomy { (32.0, 24.0) } else { (24.0, 16.0) };
    let all = row().key("tour").w_full().max_w(WIDEST).items_start().gap(gap).px(side).py(16.0);
    // Another stop begins at its top.
    let page = super::scrolls(&format!("guide-{}", tour.at), [all.children(list).child(main)]);
    page.items_center().label(texts.guide_tour)
}

/// Words of the agent, in which paths and names stand as code.
fn prose(key: &str, said: &str, font: TextStyle, color: rune::Color, look: &Look) -> El {
    let style = look.theme.markdown().body_font(font).text(color);
    crate::pulls::written(key, said.trim(), style, look).build(&look.theme.kit)
}

/// The edges of what stands in a box.
fn edged(el: El, look: &Look) -> El {
    el.radius(8.0).border(1.0, line(look))
}
