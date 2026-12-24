//! The page that says whose work is in Crucible and under which licenses, after `OpenSourceLicenses.tsx` of T3 Code,
//! see tools/licenses.toml. The build puts together what is in it.

use std::sync::LazyLock;

use crucible_kit::{Button, Kind, Look, Size, empty_page, well};
use crucible_theme::{font, icons, size};
use rune::{El, TextEdit, Tx, col, icon, row, text};
use rune_kit::TextInput;
use serde::Deserialize;

use crate::app::App;
use crate::settings::card;

/// What `crucible_licenses::Notices` writes.
#[derive(Default, Deserialize)]
pub struct Notices {
    texts: Vec<String>,
    pub works: Vec<Work>,
}

#[derive(Deserialize)]
pub struct Work {
    pub name: String,
    version: Option<String>,
    license: String,
    source: Option<String>,
    about: Vec<String>,
    texts: Vec<usize>,
    pub credit: bool,
}

/// In the order they were gathered: first what the code is based on.
pub fn all() -> &'static Notices {
    static ALL: LazyLock<Notices> = LazyLock::new(|| {
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/licenses.json"))).unwrap_or_default()
    });
    &ALL
}

/// What the page keeps while it is open.
#[derive(Default)]
pub struct Licenses {
    search: TextEdit,
    /// The work whose licenses are unfolded, by its place among all.
    open: Option<usize>,
}

impl Licenses {
    #[cfg(any(test, debug_assertions))]
    pub fn searching(words: &str, open: &str) -> Self {
        Self { search: TextEdit::new(words), open: all().works.iter().position(|it| it.name == open) }
    }
}

impl Work {
    /// Whether all words are in what its row says.
    fn has(&self, words: &str) -> bool {
        let version = self.version.as_deref().unwrap_or_default();
        let said = format!("{} {version} {}", self.name, self.license).to_lowercase();
        words.to_lowercase().split_whitespace().all(|it| said.contains(it))
    }
}

/// By name, with the place of each among all.
fn found(words: &str) -> Vec<(usize, &'static Work)> {
    let mut found: Vec<_> = all().works.iter().enumerate().filter(|it| it.1.has(words)).collect();
    found.sort_by_key(|it| it.1.name.to_lowercase());
    found
}

pub fn page(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let found = found(&app.licenses.search.text);
    let search = col().key("searched").w_full().pb(16.0).child(search(app, look));
    if found.is_empty() {
        let none = empty_page(look, &icons::SEARCH, texts.licenses_none, texts.licenses_none_detail, None);
        return vec![search, none.key("no-match").py(48.0)];
    }
    let rows = found.into_iter().map(|(at, work)| entry(app, at, work, look)).collect();
    vec![search, col().key("licenses").w_full().pb(36.0).child(card(look, rows))]
}

fn entry(app: &App, at: usize, work: &'static Work, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let open = app.licenses.open == Some(at);
    let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let small = |it: &'static str| text(it).font(font::SMALL).color(t.muted_foreground).truncate();
    let named = row()
        .key("named")
        .w(0.0)
        .grow(1.0)
        .gap(8.0)
        .items_baseline()
        .child(
            text(work.name.as_str())
                .key("name")
                .font(font::UI_MEDIUM)
                .color(t.foreground)
                .truncate()
                .shrink(),
        )
        .children(work.version.as_deref().map(|it| small(it).key("version")));
    let head = row()
        .key("head")
        .w(0.0)
        .grow(1.0)
        .h(size::ROW)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(t.foreground.alpha(0.05))
        .role("button")
        .label(format!("{}, {}", work.name, work.license))
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(icon(chevron, 14.0).color(t.muted_foreground).a11y_hidden())
        .child(named)
        .child(small(&work.license).key("license").max_w(260.0))
        .on_press(move |app: &mut App| {
            app.licenses.open = (app.licenses.open != Some(at)).then_some(at);
        });
    let source = work.source.as_deref().map(|url| {
        Button::sign(&icons::EXTERNAL_LINK, &texts.license_source.replacen("{}", &work.name, 1))
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .sign_size(12.0)
            .build(look, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(url)))
            .key("source")
    });
    let head = row().w_full().px(8.0).py(2.0).gap(4.0).center_y().child(head).children(source);
    let body = open.then(|| body(work, look).pl(40.0).pr(16.0).pt(4.0));
    col().key(format!("work-{at}")).w_full().child(head.key("line")).children(body)
}

/// What was taken over from it, and its licenses as they are written.
pub fn body(work: &'static Work, look: &Look) -> El {
    let ink = look.theme.muted;
    let about = work.about.iter().map(|it| (font::UI, it));
    let texts = work.texts.iter().filter_map(|it| all().texts.get(*it)).map(|it| (font::CODE, it));
    let parts = about.chain(texts).enumerate().map(|(at, (style, said))| {
        let part = text(said.as_str()).key(format!("part-{at}")).font(style).color(ink);
        part.wrap().wrap_anywhere().selectable(true)
    });
    col().key("body").w_full().pb(14.0).gap(10.0).children(parts)
}

fn search(app: &App, look: &Look) -> El {
    let (t, texts, typed) = (&look.theme.t, look.texts, &app.licenses.search);
    let clear = |app: &mut App, tx: &mut Tx| {
        app.licenses.search = TextEdit::new("");
        tx.focus("licenses-search", false);
    };
    let field = TextInput::new(typed)
        .plain()
        .label(texts.licenses_search)
        .placeholder(texts.licenses_search)
        .text_style(font::UI)
        .width(None)
        .on_edit(|app: &mut App| {
            app.licenses.open = None;
            &mut app.licenses.search
        })
        .build(&look.theme.kit)
        .key("licenses-search");
    let glass =
        icon(&icons::SEARCH, size::ICON).color(t.foreground.alpha(t.foreground.a * 0.8)).a11y_hidden();
    let well = well(look)
        .key("search")
        .w_full()
        .h(28.0)
        .pl(9.0)
        .pr(4.0)
        .child(glass)
        .child(row().key("text").ml(-3.0).grow(1.0).min_w(0.0).child(field));
    if typed.text.is_empty() {
        return well;
    }
    let button =
        Button::sign(&icons::X, texts.clear_search).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0);
    well.child(button.build(look, clear).key("clear")).on_escape(clear)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_work_has_what_its_license_asks_for() {
        let all = all();
        let credited: Vec<_> = all.works.iter().filter(|it| it.credit).map(|it| it.name.as_str()).collect();
        assert_eq!(credited, ["Lucide", "T3 Code", "OpenCode", "Blood"]);
        assert!(
            all.works.iter().any(|it| it.name == "serde") && all.works.iter().any(|it| it.name == "rune")
        );
        for it in &all.works {
            let name = &it.name;
            assert!(it.texts.iter().all(|it| *it < all.texts.len()), "{name}");
            // The other ones ask for nothing.
            let free = it.license.starts_with("CC0") || it.license.starts_with("Trademarks");
            assert!(!it.texts.is_empty() || (free && !it.about.is_empty()), "{name}");
            assert!(!it.about.iter().any(|it| it.contains("](") || it.contains('`')), "{name}");
        }
        assert!(!all.texts.iter().any(|it| it.contains("{copyright}") || it.trim().is_empty()));
    }

    #[test]
    fn works_are_found_by_name_version_and_license() {
        let names = |words: &str| found(words).into_iter().map(|it| it.1.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("LUCIDE isc"), ["Lucide"]);
        assert_eq!(names("ofl openmono 1.002"), ["OpenMono"]);
        assert!(names("no such thing").is_empty());
        assert_eq!(names("").len(), all().works.len());
        assert!(names("").is_sorted_by_key(|it| it.to_lowercase()));
    }
}
