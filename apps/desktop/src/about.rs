//! What this program is, which version of it runs, and whose work it contains.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, icon, row, text};

use crate::app::App;
use crate::machine::system;
use crate::settings::{Pick, group, line};
use crate::updates::sign::said;
use crate::updates::{Stage, Track};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NOTICES: &str = include_str!("../../../THIRD_PARTY_NOTICES.md");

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
    let updates = app.updates.on().then(|| [newer(app, look), track(app, look, layer)]);
    let own = updates.into_iter().flatten().chain([
        line(look, texts.daemon, None).key("daemon").child(value(daemon)),
        line(look, texts.system, None).key("system").child(value(around)),
        line(look, texts.license, None).key("license").child(value("MIT".into())),
        line(look, texts.welcome_page, Some(texts.welcome_page_detail)).key("welcome").child(open),
    ]);
    let own = group(look, "app", None, own.collect());
    let notices = sections().enumerate().map(|(at, (name, body))| {
        let open = app.notice == Some(at);
        let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        let head = line(look, name, None)
            .key("head")
            .cursor(Cursor::Pointer)
            .role("button")
            .label(name.to_owned())
            .expanded(open)
            .focusable(true)
            .child(icon(chevron, 14.0).color(theme.muted).a11y_hidden())
            .on_press(move |app: &mut App| app.notice = (app.notice != Some(at)).then_some(at));
        let body = open.then(|| {
            let parts = parts(body).into_iter().enumerate().map(|(at, (code, said))| {
                let style = if code { font::CODE } else { font::UI };
                text(said).key(format!("part-{at}")).font(style).color(theme.muted).wrap().wrap_anywhere()
            });
            let parts = parts.map(|it| it.selectable(true));
            col().key("body").w_full().px(14.0).pb(14.0).gap(10.0).children(parts)
        });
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

/// The name of each work the code is based on and what is written below it. The second part of the file, about
/// fonts, signs and pictures, only comes with the packages.
fn sections() -> impl Iterator<Item = (&'static str, &'static str)> {
    let code = NOTICES.split_once("\n# ").map_or(NOTICES, |it| it.0);
    code.split("\n## ").skip(1).filter_map(|it| it.split_once('\n'))
}

/// Paragraphs as they are read, and licenses as they are written, which is said first.
fn parts(body: &str) -> Vec<(bool, String)> {
    let mut parts = Vec::new();
    for (at, block) in body.split("```").enumerate() {
        if at % 2 == 1 {
            parts.push((true, block.strip_prefix("text").unwrap_or(block).trim().to_owned()));
            continue;
        }
        for paragraph in block.split("\n\n").map(str::trim).filter(|it| !it.is_empty()) {
            let lines = paragraph.lines().filter(|it| !it.starts_with("|---")).map(|it| {
                let cells = it.trim_matches('|').split('|').map(str::trim).collect::<Vec<_>>();
                plain(cells.join(" · ").trim_start_matches("> "))
            });
            parts.push((false, lines.collect::<Vec<_>>().join("\n")));
        }
    }
    parts
}

/// Without the signs of Markdown. A link keeps its address, unless it leads to a file of the source.
fn plain(line: &str) -> String {
    let mut said = String::new();
    let mut rest = line;
    while let Some((before, (name, address, after))) = rest.split_once('[').and_then(|(before, it)| {
        let (name, it) = it.split_once("](")?;
        let (address, after) = it.split_once(')')?;
        Some((before, (name, address, after)))
    }) {
        said += before;
        said += name;
        if address.starts_with("https://") {
            said += &format!(" ({address})");
        }
        rest = after;
    }
    (said + rest).replace('`', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_notice_is_read_without_the_signs_of_markdown() {
        let names: Vec<_> = sections().map(|it| it.0).collect();
        assert_eq!(names, ["Lucide", "T3 Code", "OpenCode", "Blood"]);
        for (name, body) in sections() {
            let parts = parts(body);
            assert!(!parts.is_empty(), "{name}");
            for (code, said) in parts {
                assert!(!said.is_empty() && !said.contains("```"), "{name}: {said}");
                assert!(
                    code || !(said.contains("](") || said.contains('`') || said.contains("|-")),
                    "{name}: {said}"
                );
            }
        }
        assert_eq!(plain("see [x](https://x.org), `a` and [b](c.txt)"), "see x (https://x.org), a and b");
        assert_eq!(plain("a [b] c"), "a [b] c");
    }
}
