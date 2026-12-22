//! The files of the open thread, found by letters of their names and folders.

use super::items::{Group, Item, Marks, Sign};
use crate::app::App;

const MOST: usize = 200;
/// So many letters say enough that one of them may be wrong.
const SURE: usize = 4;

/// Where the letters of `word` stand in `text`: in one piece, or else one after the other. Both are in small letters
/// that take as much room as the large ones.
fn marks(text: &str, word: &str) -> Option<Vec<(usize, usize)>> {
    if let Some(at) = text.find(word) {
        return Some(vec![(at, at + word.len())]);
    }
    let mut marks: Vec<(usize, usize)> = Vec::new();
    let mut from = 0;
    for letter in word.chars() {
        let at = from + text[from..].find(letter)?;
        from = at + letter.len_utf8();
        match marks.last_mut() {
            Some(last) if last.1 == at => last.1 = from,
            _ => marks.push((at, from)),
        }
    }
    Some(marks)
}

/// The word without any one of its letters, for those that were typed wrong.
fn misspelled(word: &str) -> impl Iterator<Item = String> {
    let letters = word.char_indices().filter(|_| word.chars().count() >= SURE);
    letters.map(|(at, it)| [&word[..at], &word[at + it.len_utf8()..]].concat())
}

pub(super) fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Whole pieces of a name first, then of the path, then single letters. Short paths come before long ones. Only if
/// there is nothing, one letter may be wrong.
pub(super) fn found<'a>(paths: &'a [String], word: &str) -> Vec<(&'a str, Marks)> {
    let word: String = word.split_whitespace().collect::<String>().replace('\\', "/").to_ascii_lowercase();
    if word.is_empty() {
        let mut all: Vec<&str> = paths.iter().map(String::as_str).collect();
        all.sort_by_key(|it| (it.matches('/').count(), *it));
        all.truncate(MOST);
        return all.into_iter().map(|it| (it, [Vec::new(), Vec::new()])).collect();
    }
    let fits = fitting(paths, &word);
    if !fits.is_empty() {
        return fits;
    }
    misspelled(&word).map(|it| fitting(paths, &it)).find(|it| !it.is_empty()).unwrap_or_default()
}

fn fitting<'a>(paths: &'a [String], word: &str) -> Vec<(&'a str, Marks)> {
    let fit = |path: &'a String| {
        let small = path.to_ascii_lowercase();
        let short = name(&small);
        let whole = |it: &[(usize, usize)]| it.len() == 1;
        let (of_name, of_path) = (marks(short, word), marks(&small, word)?);
        let rank = match &of_name {
            Some(_) if short.starts_with(word) => 0,
            Some(it) if whole(it) => 1,
            _ if whole(&of_path) => 2,
            Some(_) => 3,
            None => 4,
        };
        Some(((rank, path.len(), path.as_str()), [of_name.unwrap_or_default(), of_path]))
    };
    let mut fits: Vec<_> = paths.iter().filter_map(fit).collect();
    fits.sort_by_key(|it| it.0);
    fits.into_iter().take(MOST).map(|((_, _, path), marks)| (path, marks)).collect()
}

pub fn group(app: &App) -> Group {
    let word = app.palette.as_ref().map_or("", |it| it.search.text.as_str());
    let written = !word.trim().is_empty();
    let item = |(path, marks): (&str, Marks)| {
        let of = path.to_owned();
        let open = move |app: &mut App, tx: &mut rune::Tx| app.open_file(&of, None, tx);
        let mut item =
            Item::act(path, &crucible_theme::icons::FILE, name(path), move |app, _, tx| open(app, tx));
        item.sign = Sign::File(crucible_theme::file_icon(path));
        item.marks = written.then_some(marks);
        item.about(path)
    };
    let items = found(app.namable_files().unwrap_or_default(), word).into_iter().map(item).collect();
    let project = app.project().and_then(|it| app.state.projects.get(&it));
    Group { name: project.map_or_else(String::new, |it| it.name.clone()).into(), items }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_pieces_come_before_single_letters() {
        let paths = ["docs/architecture.md", "src/checkout/checkout.ts", "src/sync.ts", "lib/src.rs"];
        let paths = paths.map(str::to_owned);
        let found = found(&paths, "src");
        let names: Vec<_> = found.iter().map(|it| it.0).collect();
        assert_eq!(names, ["lib/src.rs", "src/sync.ts", "src/checkout/checkout.ts", "docs/architecture.md"]);
        assert_eq!(found[1].1, [Vec::new(), vec![(0, 3)]]);
        assert_eq!(found[3].1, [Vec::new(), vec![(3, 4), (6, 8)]]);
    }

    #[test]
    fn everything_is_there_before_a_letter_what_lies_on_top_first() {
        let paths = ["a/b.rs", "z.md"].map(str::to_owned);
        assert_eq!(found(&paths, " ").iter().map(|it| it.0).collect::<Vec<_>>(), ["z.md", "a/b.rs"]);
        assert!(found(&paths, "xyz").is_empty());
    }

    #[test]
    fn one_wrong_letter_is_overlooked_where_nothing_else_fits() {
        let paths = ["src/checkout.ts", "src/sync.ts"].map(str::to_owned);
        assert_eq!(found(&paths, "chekcout").iter().map(|it| it.0).collect::<Vec<_>>(), ["src/checkout.ts"]);
        assert!(found(&paths, "zzync").is_empty());
    }
}
