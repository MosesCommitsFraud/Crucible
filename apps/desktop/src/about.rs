//! What this program is, which version of it runs, and whose work it contains.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, icon, row, text};

use crate::app::App;
use crate::machine::system;
use crate::settings::{group, line};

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

pub fn page(app: &App, look: &Look) -> Vec<El> {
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
        .label(format!("{}: {all}", texts.copy))
        .help(texts.copy)
        .focusable(true)
        .child(text(format!("{} {VERSION}", texts.version)).font(font::SMALL_MEDIUM).color(theme.muted))
        .child(icon(&icons::COPY, 13.0).color(theme.muted).a11y_hidden())
        .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(all.clone()));
    let head = col()
        .key("head")
        .w_full()
        .pt(24.0)
        .pb(40.0)
        .gap(8.0)
        .items_center()
        .child(icon(&icons::CRUCIBLE, 72.0).color(theme.text).a11y_hidden())
        .child(text("Crucible").key("crucible").font(font::QUESTION).color(theme.text))
        .child(text(texts.about_detail).key("what").font(font::UI).color(theme.muted).wrap())
        .child(row().key("which").pt(8.0).child(version));
    let value = |it: String| text(it).key("value").font(font::UI).color(theme.muted).selectable(true);
    let daemon = app.daemon.version.clone().unwrap_or_else(|| texts.version_unknown.to_owned());
    let about = vec![
        line(look, "Daemon", None).key("daemon").child(value(daemon)),
        line(look, texts.system, None).key("system").child(value(format!(
            "{} {}",
            system(),
            std::env::consts::ARCH
        ))),
        line(look, texts.license, None).key("license").child(value("MIT".into())),
    ];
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
    vec![
        head,
        group(look, "about", None, about),
        group(look, "notices", Some(texts.work_of_others), notices.collect()),
    ]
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
