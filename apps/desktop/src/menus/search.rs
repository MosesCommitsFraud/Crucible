//! Which files, commands and skills fit a word, and in which order.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use crucible_proto::{Account, Model, ThreadId};

use super::Offer;

/// How well `value` fits: the whole of it, its start, the start of a word in it or anything else in it. A longer one
/// fits less.
fn fit(value: &str, word: &str) -> Option<(u8, usize)> {
    let how = if value == word {
        0
    } else if value.starts_with(word) {
        1
    } else if value.match_indices(word).any(|(at, _)| value[..at].ends_with(['-', '_', '/', ':', ' '])) {
        2
    } else if value.contains(word) {
        3
    } else {
        return None;
    };
    Some((how, value.len()))
}

/// Whether the letters of `word` come in this order.
fn has_letters(value: &str, word: &str) -> bool {
    let mut letters = value.chars();
    word.chars().all(|it| letters.any(|letter| letter == it))
}

/// By their names, then by what they do, then by their letters.
pub fn ranked<'a>(all: impl Iterator<Item = (Offer, &'a str, &'a str)>, word: &str) -> Vec<Offer> {
    let mut found: Vec<_> = all
        .filter_map(|(offer, name, detail)| {
            let (name, detail) = (name.to_lowercase(), detail.to_lowercase());
            let by_name = fit(&name, word).map(|it| (0, it));
            let by_detail = || fit(&detail, word).map(|it| (1, it));
            let by_letters = || has_letters(&name, word).then_some((2, (0, name.len())));
            Some((by_name.or_else(by_detail).or_else(by_letters)?, offer))
        })
        .collect();
    if !word.is_empty() {
        found.sort_by_key(|it| it.0);
    }
    found.into_iter().map(|it| it.1).collect()
}

/// The best `most` by their titles. Those that fit as well keep their order.
pub fn threads<'a>(all: impl Iterator<Item = (ThreadId, &'a str)>, word: &str, most: usize) -> Vec<Offer> {
    let mut found: Vec<_> =
        all.filter_map(|(id, title)| Some((fit(&title.to_lowercase(), word)?.0, id))).collect();
    found.sort_by_key(|it| it.0);
    found.into_iter().take(most).map(|it| Offer::Thread(it.1)).collect()
}

/// The best `most`. A word holds no spaces, so `:`, `/` and `-` part it, as in `opus:work`. Each part has to begin a
/// word of the names, for otherwise models would push files out of the list.
pub fn models<'a>(
    all: impl Iterator<Item = (&'a Account, &'a Model)>,
    word: &str,
    most: usize,
) -> Vec<Offer> {
    let spaced = word.replace([':', '/'], " ");
    let parted = spaced.replace('-', " ");
    if parted.chars().filter(|it| !it.is_whitespace()).count() < 2 {
        return Vec::new();
    }
    let all: Vec<_> = all.map(|it| (it, format!("{} {} {}", it.1.name, it.0.provider, it.0.name))).collect();
    let begins = |names: &str, part: &str| {
        names.match_indices(part).any(|(at, _)| !names[..at].ends_with(char::is_alphanumeric))
    };
    let find = |words: &str| {
        let mut found: Vec<_> = all
            .iter()
            .filter(|(_, names)| {
                let names = names.to_lowercase();
                words.split_whitespace().all(|it| begins(&names, it))
            })
            .map(|(it, _)| (fit(&it.1.name.to_lowercase(), words.trim()).map_or(4, |it| it.0), it))
            .collect();
        found.sort_by_key(|it| it.0);
        found.into_iter().take(most).map(|(_, it)| Offer::Model(it.0.id.clone(), it.1.id.clone())).collect()
    };
    let found: Vec<Offer> = find(&spaced);
    if found.is_empty() && parted != spaced { find(&parted) } else { found }
}

/// Without a word, those that lie the least deep. With one, names before folders, and starts before what is in between.
pub fn files(paths: &[String], word: &str, most: usize) -> Vec<Offer> {
    let depth = |path: &str| path.matches('/').count();
    if word.is_empty() {
        let mut all: Vec<&String> = paths.iter().collect();
        all.sort_by_key(|it| (depth(it), *it));
        return all.into_iter().take(most).map(|it| Offer::File(it.clone())).collect();
    }
    let folders: BTreeSet<&str> =
        paths.iter().flat_map(|path| path.match_indices('/').map(|(at, _)| &path[..=at])).collect();
    let rank = |path: &str| {
        let path = path.to_lowercase();
        let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or(&path);
        let rank = if name.starts_with(word) {
            3
        } else if name.contains(word) {
            2
        } else if path.contains(word) {
            1
        } else {
            return None;
        };
        Some((Reverse(rank), path.len()))
    };
    let all = paths.iter().map(|it| (false, it.as_str())).chain(folders.into_iter().map(|it| (true, it)));
    let mut found: Vec<_> = all.filter_map(|(folder, path)| Some((rank(path)?, folder, path))).collect();
    found.sort();
    let found = found.into_iter().take(most);
    let offer =
        |folder, path: &str| if folder { Offer::Folder(path.into()) } else { Offer::File(path.into()) };
    found.map(|(_, folder, path)| offer(folder, path)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_files_come_before_their_folders_and_starts_before_the_rest() {
        let paths = ["log/a.rs", "src/syslog.rs", "src/log.rs", "src/logger.rs"].map(str::to_owned);
        let said = |word: &str| {
            let found = files(&paths, word, 10).into_iter();
            found.map(|it| match it {
                Offer::File(path) | Offer::Folder(path) => path,
                _ => String::new(),
            })
        };
        let found: Vec<_> = said("log").collect();
        assert_eq!(found, ["log/", "src/log.rs", "src/logger.rs", "src/syslog.rs", "log/a.rs"]);
        assert_eq!(said("g/a").collect::<Vec<_>>(), ["log/a.rs"]);
        // Nothing asked for: no folders, and what lies on top first.
        assert_eq!(said("").next().as_deref(), Some("log/a.rs"));
        assert_eq!(files(&paths, "", 2).len(), 2);
    }

    #[test]
    fn commands_are_found_by_name_then_by_what_they_do_then_by_letters() {
        let all = [
            (Offer::Command(0), "permissions", "Choose when the agent asks"),
            (Offer::Command(1), "code-review", "Looks at the changes"),
            (Offer::Command(2), "review", "Looks at a pull request"),
            (Offer::Command(3), "notes", "What a review found"),
        ];
        let found = |word: &str| ranked(all.iter().cloned(), word);
        let expected = [2, 1, 3].map(Offer::Command);
        assert_eq!(found("review"), expected);
        assert_eq!(found("pms"), [Offer::Command(0)]);
        assert_eq!(found("").len(), 4);
        assert!(found("xyz").is_empty());
    }
}
