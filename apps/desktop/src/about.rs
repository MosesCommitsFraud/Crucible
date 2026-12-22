//! What this program is, which version of it runs, and whose work it contains.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextStyle, Tx, col, icon, row, text};

use crate::app::App;
use crate::machine::system;
use crate::settings::{Pick, group, line, line_with};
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
    let open = Button::new(texts.open_page).kind(Kind::Outline).size(Size::Sm).said(texts.welcome_page);
    let open = open.build(look, |app: &mut App| app.start_again_with(false)).key("open");
    let welcome = line(look, texts.welcome_page, Some(texts.welcome_page_detail)).key("welcome").child(open);
    let track = app.updates.on().then(|| track(app, look, layer));
    let own = [version(app, look)].into_iter().chain(track).chain([welcome]);
    let words = if app.licenses { texts.licenses_hide } else { texts.licenses_show };
    let show = Button::new(words).size(Size::Sm).build(look, |app: &mut App| app.licenses = !app.licenses);
    let work = line(look, texts.work_of_others, Some(texts.work_of_others_detail));
    let own = group(look, "app", Some(texts.about_app), own.collect());
    let legal = group(look, "legal", Some(texts.legal), vec![work.key("licenses").child(show.key("show"))]);
    if !app.licenses {
        return vec![own, legal];
    }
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
    vec![own, legal, group(look, "notices", None, notices.collect())]
}

/// Which version runs and what there is to do about it. A press on the number copies what a report has to say first.
fn version(app: &App, look: &Look) -> El {
    /// Code beside the name of a row.
    const NUMBER: TextStyle = TextStyle::new(11.0, 500.0).mono().lh(16.0);
    let (t, texts, updates) = (&look.theme.t, look.texts, &app.updates);
    let all = written(app);
    let copy = texts.version_copy.replace("{version}", VERSION);
    let number = row()
        .key("number")
        .ml(2.0)
        .min_h(size::TARGET)
        .my(-4.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(copy.clone())
        .help(all.clone())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .hover_group()
        .child(text(VERSION).font(NUMBER).color(t.muted_foreground).group_color(t.foreground))
        .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(all.clone()));
    let detail = match (updates.offer(), updates.on()) {
        (Some(_), _) => texts.newer_there,
        (None, true) => texts.version_now,
        (None, false) => texts.newer_off,
    };
    let line = line_with(look, texts.version, Some(detail), Some(number)).key("version");
    if !updates.on() {
        return line;
    }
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
    line.child(go.build(look, App::go_on_updating).key("go"))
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

/// The name of each work and what is written below it.
fn sections() -> impl Iterator<Item = (&'static str, &'static str)> {
    NOTICES.split("\n## ").skip(1).filter_map(|it| it.split_once('\n'))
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
        assert!(names.contains(&"OpenCode") && names.contains(&"Fonts"));
        assert_eq!(names.len(), NOTICES.lines().filter(|it| it.starts_with("## ")).count());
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
