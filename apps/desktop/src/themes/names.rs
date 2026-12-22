//! What themes from files are called: names a person can read, one of its own for each, and one for a light and a dark
//! theme that belong together. The rules are those of DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_theme::Both;

use super::file::{NAME, Theme, is_taken, key};

/// `quiet-dark_soft` as `Quiet Dark Soft`. A name with a space in it was written for people.
pub fn readable(name: &str) -> String {
    let name = name.trim();
    if name.contains(char::is_whitespace) || !name.contains(['-', '_', '.']) {
        return name.to_owned();
    }
    let words = name.split(['-', '_', '.']).filter(|it| !it.is_empty()).map(|word| {
        let mut letters = word.chars();
        letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect::<String>()
    });
    words.collect::<Vec<_>>().join(" ")
}

/// Not longer than a name may be.
pub fn cut(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    letters[..whole(&letters, NAME)].iter().collect()
}

/// How many of the first `most` letters are whole signs. One may be made of several, such as a flag.
fn whole(letters: &[char], most: usize) -> usize {
    let joins = |it: char| {
        matches!(it, '\u{300}'..='\u{36f}' | '\u{200d}' | '\u{20d0}'..='\u{20ff}' | '\u{fe00}'..='\u{fe0f}')
            || matches!(it, '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}')
    };
    let flag = |it: &char| matches!(it, '\u{1f1e6}'..='\u{1f1ff}');
    let mut end = most.min(letters.len());
    while end > 0 && end < letters.len() {
        let (before, next) = (&letters[..end], letters[end]);
        let half_flag = flag(&next) && before.iter().rev().take_while(|it| flag(it)).count() % 2 == 1;
        if !joins(next) && before[end - 1] != '\u{200d}' && !half_flag {
            break;
        }
        end -= 1;
    }
    end
}

/// `label` with `suffix`, shortened until it fits and its key tells it from the one without.
fn numbered(label: &str, suffix: &str) -> String {
    let letters: Vec<char> = label.chars().collect();
    let last = key(suffix);
    let mut most = letters.len();
    while most > 0 {
        let stem: String = letters[..most].iter().collect();
        let stem = stem.trim_end();
        let name = format!("{stem}{suffix}");
        let made = key(&name);
        let told = made.rsplit('-').next() == Some(&last) && made != key(stem);
        if told && name.chars().count() <= NAME {
            return name;
        }
        most = whole(&letters, most - 1);
    }
    suffix.trim_start().to_owned()
}

/// A copy of a theme whose key is taken: called as its file, if that is another name, or numbered.
pub fn copy(theme: &Theme, file: Option<&str>, is_there: impl Fn(&str) -> bool) -> Option<Theme> {
    let of_file = file.map(|it| cut(&readable(stem(it)))).filter(|it| !same(it, &theme.name));
    let numbers = (1..100).map(|it| numbered(&theme.name, &format!(" ({it})")));
    let free = |name: String| theme.renamed(&name).filter(|it| !is_there(&it.key));
    of_file.into_iter().chain(numbers).find_map(free)
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn stem(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |it| it.0)
}

/// Gives those with the same key names of their own: that of their file, or a number.
pub fn told_apart(themes: Vec<(Theme, String)>) -> Vec<Theme> {
    let twins = |theme: &Theme| themes.iter().filter(|it| it.0.key == theme.key).count() > 1;
    let named: Vec<Theme> = themes
        .iter()
        .map(|(theme, file)| {
            let of_file = readable(stem(file));
            let other = twins(theme) && !same(&of_file, &theme.name);
            other.then(|| theme.renamed(&cut(&of_file))).flatten().unwrap_or_else(|| theme.clone())
        })
        .collect();
    let mut kept: Vec<Theme> = Vec::with_capacity(named.len());
    for theme in &named {
        let there = |it: &Theme| kept.iter().any(|kept| kept.key == it.key);
        let free = |it: &Theme| !there(it) && named.iter().all(|named| named.key != it.key);
        let other = there(theme).then(|| {
            let numbers = (2..100).map(|it| numbered(&theme.name, &format!(" {it}")));
            numbers.filter_map(|it| theme.renamed(&it)).find(free)
        });
        let theme = other.flatten().unwrap_or_else(|| theme.clone());
        kept.push(theme);
    }
    kept
}

/// What tells the themes of a collection apart: their names without the words all begin with.
pub fn variants(names: &[String]) -> Vec<String> {
    let words: Vec<Vec<&str>> = names.iter().map(|it| it.split_whitespace().collect()).collect();
    let Some(first) = words.first() else { return Vec::new() };
    let shared = |at: &usize| words.iter().all(|it| it.get(*at).is_some_and(|it| same(it, first[*at])));
    let shared = (0..first.len()).take_while(shared).count();
    // Where one name is all of what they share, its last word is still said.
    let shared = if shared == first.len() { shared.saturating_sub(1) } else { shared };
    let short = |(words, name): (&Vec<&str>, &String)| match words.get(shared..) {
        Some([]) | None => name.clone(),
        Some(rest) => rest.join(" "),
    };
    words.iter().zip(names).map(short).collect()
}

/// Makes one theme of a light and a dark one that are called the same but for that. `key` gives its key from the two
/// and its name.
pub fn paired(themes: Vec<Theme>, key: impl Fn(&Theme, &Theme, &str) -> String) -> Vec<Theme> {
    let mut groups: Vec<(Option<String>, Vec<Theme>)> = Vec::new();
    for theme in themes {
        let name = family(&theme.name);
        let alone = theme.halves.dark.is_some() && theme.halves.light.is_some();
        let says = name != theme.name && name.contains(|it: char| it.is_ascii_alphanumeric());
        let name = (!alone && says).then_some(name);
        match groups.iter_mut().find(|it| it.0.is_some() && it.0 == name) {
            Some((_, group)) => group.push(theme),
            None => groups.push((name, vec![theme])),
        }
    }
    let pair = |(name, mut group): (Option<String>, Vec<Theme>)| {
        group.sort_by_key(|it| it.dark);
        if let (Some(name), [light, dark]) = (name, group.as_slice())
            && !light.dark
            && dark.dark
        {
            let (halves, key) =
                (Both { dark: dark.halves.dark, light: light.halves.light }, key(light, dark, &name));
            if !is_taken(&key) {
                return vec![Theme { key, name, dark: false, halves, collection: None, managed: false }];
            }
        }
        group
    };
    groups.into_iter().flat_map(pair).collect()
}

/// A name without the words that say which version it is.
fn family(name: &str) -> String {
    let is_word = |it: char| it.is_ascii_alphanumeric() || it == '_';
    let (mut kept, mut rest) = (String::new(), name);
    while let Some(first) = rest.chars().next() {
        let end = rest.find(|it| is_word(it) != is_word(first)).unwrap_or(rest.len());
        let (part, after) = rest.split_at(end);
        let version = ["light", "dark"].iter().any(|it| part.eq_ignore_ascii_case(it));
        kept.push_str(if version { " " } else { part });
        rest = after;
    }
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use crucible_theme::Named;

    use super::*;

    fn theme(name: &str, dark: bool) -> Theme {
        let mut halves = Both { dark: None, light: None };
        *halves.of_mut(dark) = Some(*Named::Crucible.colors(dark));
        Theme { key: key(name), name: name.into(), dark, halves, collection: None, managed: false }
    }

    fn names(themes: &[Theme]) -> Vec<&str> {
        themes.iter().map(|it| it.name.as_str()).collect()
    }

    #[test]
    fn a_name_is_made_for_people_and_not_too_long() {
        assert_eq!(readable("quiet-dark_soft.v2"), "Quiet Dark Soft V2");
        assert_eq!(readable(" Quiet-dark soft "), "Quiet-dark soft");
        for (last, left) in [("🌙", 48), ("🌙🌙", 48), ("🇺🇸", 47), ("👨\u{200d}👩", 47), ("e\u{301}", 47)]
        {
            let before = 49 - last.chars().count();
            let name = cut(&format!("{}{last}", "a".repeat(before)));
            assert_eq!(name.chars().count(), if left == 48 { 48 } else { before }, "{last}");
        }
    }

    #[test]
    fn themes_with_one_name_are_told_apart() {
        let dracula = |file: &str| (theme("Dracula", true), file.to_owned());
        let apart = told_apart(vec![dracula("dracula.json"), dracula("dracula-soft.json")]);
        assert_eq!(names(&apart), ["Dracula", "Dracula Soft"]);
        let long = "GitHub Dark High Contrast Deuteranopia Preview";
        let many = told_apart(vec![(theme(long, true), String::new()); 10]);
        assert_eq!((many[0].name.as_str(), many[8].name.as_str()), (long, format!("{long} 9").as_str()));
        assert_eq!(many[9].name, "GitHub Dark High Contrast Deuteranopia Previe 10");
        // One that has the number already keeps it.
        let apart = told_apart(vec![dracula(""), dracula(""), (theme("Dracula 2", true), String::new())]);
        assert_eq!(names(&apart), ["Dracula", "Dracula 3", "Dracula 2"]);
        // The number has to be seen in the key too.
        let cities = "İzmir İzmit İznik İğdır İdil İspir İncir";
        assert_eq!(numbered(&format!("{cities} 2 Ö"), " 2"), format!("{cities} 2"));
    }

    #[test]
    fn a_copy_is_called_as_its_file_or_numbered() {
        let dracula = theme("Dracula", true);
        let copy = |file, there: &[&str]| copy(&dracula, file, |it| there.contains(&it)).map(|it| it.name);
        assert_eq!(copy(Some("my-own.json"), &["dracula"]).as_deref(), Some("My Own"));
        assert_eq!(copy(Some("dracula.json"), &["dracula"]).as_deref(), Some("Dracula (1)"));
        assert_eq!(copy(Some("ocean.json"), &["dracula", "dracula-1"]).as_deref(), Some("Dracula (2)"));
        assert_eq!(super::copy(&dracula, None, |_| true), None);
    }

    #[test]
    fn variants_are_called_by_what_differs() {
        let short = |names: &[&str]| variants(&names.iter().map(|it| it.to_string()).collect::<Vec<_>>());
        assert_eq!(short(&["Quiet Day", "quiet Night Soft"]), ["Day", "Night Soft"]);
        assert_eq!(short(&["Quiet", "Quiet Night"]), ["Quiet", "Quiet Night"]);
        assert_eq!(short(&["Quiet Day", "Quiet Day Soft"]), ["Day", "Day Soft"]);
        assert_eq!(short(&["Day", "Night"]), ["Day", "Night"]);
        assert_eq!(short(&["Quiet Day", "Quiet Day"]), ["Day", "Day"]);
    }

    fn by_name(themes: Vec<Theme>) -> Vec<Theme> {
        paired(themes, |_, _, name| key(name))
    }

    #[test]
    fn a_light_and_a_dark_theme_become_one() {
        let pairs = by_name(vec![
            theme("Github Dark", true),
            theme("Solar Dark", true),
            theme("Github Light", false),
            theme("Github Dark Dimmed", true),
            theme("Dark+", true),
            theme("Light+", false),
            theme("Ocean Light", false),
            theme("Ocean Dark", true),
            theme("Darkness", true),
        ]);
        let want =
            ["Github", "Solar Dark", "Github Dark Dimmed", "Dark+", "Light+", "Ocean Light", "Ocean Dark"];
        assert_eq!(names(&pairs)[..7], want);
        assert_eq!((pairs[0].key.as_str(), pairs[0].dark), ("github", false));
        assert!(pairs[0].half(true).is_some() && pairs[0].half(false).is_some());
        // With two that are dark nobody knows which one is meant.
        let many = vec![theme("A dark", true), theme("A light", false), theme("Dark A", true)];
        assert_eq!(by_name(many).len(), 3);
    }
}
