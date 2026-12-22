//! Which changes are shown, and the menu to choose others: the usual ones, those of any turn, or one commit.

use crucible_kit::{Button, Kind, Look, Size, Texts};
use crucible_proto::{Commit, TurnId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextDecoration, TextStyle, Tx, col, row, spacer, text};
use rune_kit::{Menu, MenuEntry, MenuItem};

use crate::view::Access;
use crate::{Review, Source};

const WIDEST_MENU: f32 = 384.0;
/// The room for the title of a commit in there, beside when it was made and its id.
const TITLE: f32 = 200.0;
/// As many letters of a commit's id as are shown.
const SHORT: usize = 7;
/// Spaces as wide as that.
const ROOM: &str = "\u{2007}\u{2007}\u{2007}\u{2007}\u{2007}\u{2007}\u{2007}\u{2007}";

/// A commit to choose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PastCommit {
    pub id: String,
    pub title: String,
    /// Such as "5m ago".
    pub when: String,
    /// Where it can be looked at on the server.
    pub page: Option<String>,
}

/// What there is to choose from besides the usual ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offers {
    /// The turns whose changes were kept, the newest first: the number of each and when it ended.
    pub turns: Vec<(TurnId, usize, String)>,
    /// The commits of the branch, the newest first. `None` until they are known.
    pub commits: Option<Vec<PastCommit>>,
    /// There are older ones.
    pub more: bool,
}

/// How the choice of what is shown finds its state.
pub struct Scopes<S> {
    pub offers: fn(&S, &'static Texts) -> Offers,
    /// What all changes are compared to, where they are shown.
    pub against: fn(&S, &Look, &mut Vec<El>) -> Option<El>,
}

impl<S> Clone for Scopes<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Scopes<S> {}

pub(crate) fn scope<S: 'static>(
    app: &S,
    look: &Look,
    access: Access<S>,
    scopes: Scopes<S>,
    layer: &mut Vec<El>,
) -> El {
    let (texts, review) = (look.texts, (access.read)(app));
    let name = |source: &Source| match source {
        Source::Thread => texts.changes.to_owned(),
        Source::LastTurn => texts.changes_turn.to_owned(),
        Source::Turn { number, .. } => texts.turn_number.replacen("{}", &number.to_string(), 1),
        Source::Uncommitted => texts.changes_uncommitted.to_owned(),
        Source::Commit(commit) => commit.title.clone(),
    };
    let trigger = Button::new(&name(&review.source))
        .kind(Kind::Secondary)
        .size(Size::Xs)
        .after(&icons::CHEVRON_DOWN)
        .face(look)
        .max_w(200.0);
    // Only what stands before a commit's ID may be cut: other choices are short.
    let narrows = matches!(review.source, Source::Commit(_));
    let trigger = if narrows { trigger.min_w(0.0).shrink() } else { trigger };
    let item = |source: Source, key: &str| {
        MenuItem::new(name(&source))
            .key(key)
            .radio(is(&review.source, &source))
            .on_select(move |state: &mut S| (access.choose)(state, source.clone()))
    };
    let menu = Menu::new("sources")
        .label(texts.changes_source)
        .trigger(trigger)
        .open_state(&review.sources, move |state: &mut S| &mut (access.write)(state).sources)
        .max_width(WIDEST_MENU)
        .item(item(Source::Thread, "thread"))
        .item(item(Source::Uncommitted, "uncommitted"))
        .item(item(Source::LastTurn, "turn"));
    let open = review.sources.is_open();
    let offers = if open { (scopes.offers)(app, texts) } else { Offers::default() };
    let turns: Vec<_> = offers
        .turns
        .iter()
        .map(|(turn, number, when)| {
            let source = Source::Turn { turn: *turn, number: *number };
            MenuEntry::item(item(source, &format!("turn-{number}")).shortcut(when.clone()))
        })
        .collect();
    let menu = if turns.is_empty() {
        menu
    } else {
        menu.item(MenuItem::new(texts.turn_menu).key("choose-turn").submenu_entries(turns))
    };
    let said = |words: String| MenuEntry::item(MenuItem::new(words).key("said").aria_disabled(true));
    let mut commits: Vec<_> = offers
        .commits
        .iter()
        .flatten()
        .map(|it| {
            let source =
                Source::Commit(Commit { id: it.id.clone(), title: it.title.clone(), credits_agent: false });
            // The link to its page is drawn into the room of its id.
            let id = if it.page.is_some() { ROOM } else { short(&it.id) };
            let after = format!("{}   {id}", it.when);
            let line = MenuItem::new(cut(&it.title, TITLE))
                .key(&it.id)
                .radio(is(&review.source, &source))
                .help(it.title.clone())
                .shortcut(after)
                .on_select(move |state: &mut S| (access.choose)(state, source.clone()));
            MenuEntry::item(line)
        })
        .collect();
    let count = commits.len();
    let links = offers.commits.iter().flatten().enumerate();
    let links = links.filter_map(|(at, it)| Some((at, it.id.clone(), it.page.clone()?)));
    let links: Vec<_> = links.map(|(at, id, page)| to_page(count - at, &id, page, look, access)).collect();
    if !links.is_empty() {
        // They take no room of their own, and do not come between the lines, which belong together.
        commits.push(MenuEntry::Custom(col().key("pages").w_full().h(0.0).children(links)));
    }
    match &offers.commits {
        None => commits.push(said(texts.commits_loading.to_owned())),
        Some(it) if it.is_empty() => commits.push(said(texts.commits_none.to_owned())),
        Some(it) if offers.more => commits.push(said((texts.commits_latest)(it.len()))),
        Some(_) => {}
    }
    let menu = menu.item(MenuItem::new(texts.commits).key("choose-commit").submenu_entries(commits));
    let menu = menu.build(&look.theme.kit, layer);
    let scope = row().key("scope").gap(8.0).center_y();
    let (menu, scope) =
        if narrows { (menu.min_w(0.0).shrink(), scope.min_w(0.0).shrink()) } else { (menu, scope) };
    scope.child(menu).children(commit(app, review, look, scopes))
}

/// The link to the page of a commit, at the end of its line. A menu has no room for a second thing to press in a line,
/// so it is drawn over it, `up` lines above the end of the list.
fn to_page<S: 'static>(up: usize, id: &str, page: String, look: &Look, access: Access<S>) -> El {
    let style = TextStyle { size: 12.0, line_height: 16.0, ..look.theme.fonts.code };
    let id = short(id);
    let line = look.theme.kit.metrics.popup_row.map_or(size::TARGET, |it| it.height);
    let words = text(id.to_owned()).key("id").font(style).color(look.theme.t.muted_foreground);
    row()
        .key(format!("page-{id}"))
        .absolute(0.0, up as f32 * -line)
        .w_full()
        .h(line)
        .center_y()
        .child(spacer())
        .child(
            row()
                .key("page")
                .h(size::TARGET)
                .px(8.0)
                .center_y()
                .cursor(Cursor::Pointer)
                .role("link")
                .label(look.texts.commit_open.replacen("{}", id, 1))
                .help(page.clone())
                .on_press(move |state: &mut S, tx: &mut Tx| {
                    (access.write)(state).sources.close();
                    let _ = tx.open_url(&page);
                })
                .child(words.text_decoration(TextDecoration::underline(0..SHORT)).a11y_hidden()),
        )
}

/// The id of the commit that is shown, which leads to its page.
fn commit<S: 'static>(app: &S, review: &Review, look: &Look, scopes: Scopes<S>) -> Option<El> {
    let Source::Commit(commit) = &review.source else { return None };
    let ink = look.theme.t.muted_foreground;
    let style =
        TextStyle { size: font::SMALL.size, line_height: font::SMALL.line_height, ..look.theme.fonts.code };
    let id = text(short(&commit.id).to_owned()).key("id").font(style).color(ink);
    let offers = (scopes.offers)(app, look.texts);
    let found = offers.commits.into_iter().flatten().find(|it| it.id == commit.id);
    let Some(page) = found.and_then(|it| it.page) else { return Some(id) };
    Some(
        row()
            .key("page")
            .h(size::TARGET)
            .center_y()
            .cursor(Cursor::Pointer)
            .role("link")
            .label(look.texts.commit_open.replacen("{}", short(&commit.id), 1))
            .help(page.clone())
            .on_press(move |_: &mut S, tx: &mut Tx| {
                let _ = tx.open_url(&page);
            })
            .child(id.text_decoration(TextDecoration::underline(0..SHORT)).a11y_hidden()),
    )
}

/// Whether both are the same changes. Not everybody who names a commit knows all of it.
fn is(one: &Source, other: &Source) -> bool {
    match (one, other) {
        (Source::Commit(one), Source::Commit(other)) => one.id == other.id,
        _ => one == other,
    }
}

/// As much of the words as fits. The menu would grow with them.
fn cut(words: &str, room: f32) -> String {
    let fits = |it: &str| rune::text::measure(it, &[], font::UI, None).0 <= room;
    if fits(words) {
        return words.to_owned();
    }
    let ends: Vec<usize> = words.char_indices().map(|it| it.0).collect();
    let most = ends.partition_point(|end| fits(&format!("{}…", &words[..*end])));
    format!("{}…", words[..ends[most.saturating_sub(1)]].trim_end())
}

fn short(id: &str) -> &str {
    id.get(..SHORT).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_title_ends_where_the_room_does() {
        assert_eq!(cut("Leert den Puffer", TITLE), "Leert den Puffer");
        let long = cut("Prüft, dass auch die letzte Zeile ankommt, wenn das Programm abbricht", TITLE);
        assert!(long.starts_with("Prüft, dass") && long.ends_with('…'), "{long}");
        assert!(rune::text::measure(&long, &[], font::UI, None).0 <= TITLE);
        assert_eq!(cut("Wort", 0.0), "…");
    }
}
