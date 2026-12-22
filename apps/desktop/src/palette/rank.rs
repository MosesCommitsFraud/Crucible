//! How well something fits the words that are looked for. The rules and their weights follow the search of the
//! command palette of T3 Code, see THIRD_PARTY_NOTICES.md.

/// A word that is a whole name of its own, or the beginning of one.
const PREFIX: f32 = 0.7;
/// What a longer beginning adds, up to nearly the whole word.
const PREFIX_MORE: f32 = 0.2;
/// Written in one piece what are several words, such as `offlinesync`.
const JOINED: f32 = 0.6;
const TYPO: f32 = 0.45;
const INSIDE: f32 = 0.3;
/// Shorter pieces are in too many words.
const INSIDE_LETTERS: usize = 4;
/// All that was typed stands there as it was typed.
const PHRASE: f32 = 0.25;
const WHOLE_NAME: f32 = 1.5;

/// They may be missing, as nobody finds anything by them.
const FILLERS: [&str; 16] = [
    "a", "an", "the", "in", "to", "of", "on", "for", "der", "die", "das", "im", "den", "zu", "von", "ein",
];

/// Something that is looked through, and how much a hit there counts.
#[derive(Clone, Copy)]
pub struct Field<'a> {
    pub text: &'a str,
    pub weight: f32,
    /// Whether the middle of a word counts too.
    pub inside: bool,
}

impl<'a> Field<'a> {
    pub const fn new(text: &'a str, weight: f32) -> Self {
        Self { text, weight, inside: false }
    }
}

/// How well something fits. Of two classes the higher one comes first, whatever the scores are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub score: f32,
    pub class: Class,
    /// The field that has more of the words than any other.
    pub field: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Typo,
    Loose,
    Words,
    Name,
}

struct Word {
    letters: Vec<char>,
    /// In quotes, so it has to be there as it is.
    exact: bool,
    filler: bool,
}

/// What was typed, taken apart once.
pub struct Query {
    words: Vec<Word>,
    whole: Vec<char>,
    /// Whether mistakes in writing are overlooked.
    typos: bool,
}

impl Query {
    pub fn new(typed: &str) -> Self {
        let mut words = Vec::new();
        for (at, part) in typed.split('"').enumerate() {
            // Without an end the quote is only a sign that was typed.
            let exact = at % 2 == 1 && typed.matches('"').count() > at;
            let mut add = |it: &str| {
                let letters = folded(it);
                if !letters.is_empty() {
                    let filler = !exact && FILLERS.contains(&letters.iter().collect::<String>().as_str());
                    words.push(Word { letters, exact, filler });
                }
            };
            if exact { add(part.trim()) } else { part.split_whitespace().for_each(add) }
        }
        if words.iter().all(|it| it.filler) {
            words.iter_mut().for_each(|it| it.filler = false);
        }
        Self { words, whole: folded(typed.trim()), typos: false }
    }

    pub fn overlooking_typos(self) -> Self {
        Self { typos: true, ..self }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// `None` unless every word is somewhere in the fields.
    pub fn fit(&self, fields: &[Field]) -> Option<Fit> {
        let read: Vec<_> = fields.iter().map(|it| (Read::new(it.text), it)).collect();
        let mut of_field = vec![0.0_f32; fields.len()];
        let (mut sum, mut count, mut lowest) = (0.0, 0.0, f32::MAX);
        for word in &self.words {
            let hits = read.iter().enumerate().map(|(at, (read, field))| {
                let found = read.has(word, field.inside, self.typos);
                (at, found, found * field.weight)
            });
            let best = hits.max_by(|a, b| a.2.total_cmp(&b.2)).filter(|it| it.2 > 0.0);
            let Some((at, found, score)) = best else {
                if word.filler {
                    continue;
                }
                return None;
            };
            of_field[at] += score;
            (sum, count, lowest) = (sum + score, count + 1.0, f32::min(lowest, found));
        }
        if count == 0.0 {
            return None;
        }
        let (field, _) = of_field.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(&a.0)))?;
        let mut score = sum / count;
        let mut class = match lowest {
            it if it >= PREFIX => Class::Words,
            it if it == TYPO => Class::Typo,
            _ => Class::Loose,
        };
        let phrase = read.iter().filter(|_| self.words.len() > 1).any(|it| it.0.has_phrase(&self.whole));
        if phrase {
            score += PHRASE;
        }
        if read.first().is_some_and(|it| it.0.letters == self.whole) {
            (score, class) = (WHOLE_NAME, Class::Name);
        }
        Some(Fit { score, class, field })
    }
}

/// A text as it is compared: small letters without accents, and where its words begin.
struct Read {
    letters: Vec<char>,
    starts: Vec<usize>,
}

impl Read {
    fn new(text: &str) -> Self {
        let (mut letters, mut starts) = (Vec::new(), Vec::new());
        let mut before: Option<char> = None;
        for it in text.chars() {
            let begins = it.is_alphanumeric()
                && before.is_none_or(|before| {
                    let grows = before.is_lowercase() && it.is_uppercase();
                    !before.is_alphanumeric() || grows || before.is_numeric() != it.is_numeric()
                });
            if begins {
                starts.push(letters.len());
            }
            letters.push(fold(it));
            before = Some(it);
        }
        Self { letters, starts }
    }

    fn has_phrase(&self, phrase: &[char]) -> bool {
        self.starts.iter().any(|it| self.letters[*it..].starts_with(phrase))
    }

    /// Where the word that begins at `start` ends.
    fn end(&self, start: usize) -> usize {
        let rest = self.letters[start..].iter().position(|it| !it.is_alphanumeric());
        rest.map_or(self.letters.len(), |it| start + it)
    }

    fn has(&self, word: &Word, inside: bool, typos: bool) -> f32 {
        if word.exact {
            return if self.has_phrase(&word.letters) { 1.0 } else { 0.0 };
        }
        let only: Vec<char> = word.letters.iter().copied().filter(|it| it.is_alphanumeric()).collect();
        if only.is_empty() {
            // Nothing but signs.
            let there = self.letters.windows(word.letters.len()).any(|it| it == word.letters);
            return if there { 1.0 } else { 0.0 };
        }
        // Whoever types the signs between two words means both.
        let parted = word.letters.iter().any(|it| !it.is_alphanumeric());
        let begun = self.starts.iter().map(|start| self.from(*start, &only, parted));
        let best = begun.fold(0.0, f32::max);
        if best > 0.0 {
            return best;
        }
        let within = || self.letters.windows(only.len()).any(|it| it == only);
        if inside && only.len() >= INSIDE_LETTERS && within() {
            return INSIDE;
        }
        let meant = || self.starts.iter().any(|it| nearly(&only, &self.letters[*it..self.end(*it)]));
        if typos && meant() { TYPO } else { 0.0 }
    }

    /// How well the letters fit from the beginning of a word on, over the signs between it and the next ones.
    fn from(&self, start: usize, letters: &[char], parted: bool) -> f32 {
        let (mut at, mut crossed) = (start, false);
        for it in letters {
            while self.letters.get(at).is_some_and(|it| !it.is_alphanumeric()) {
                at += 1;
                crossed = true;
            }
            if self.letters.get(at) != Some(it) {
                return 0.0;
            }
            at += 1;
        }
        let end = self.end(at - 1);
        if crossed && !parted {
            JOINED
        } else if at == end || self.starts.contains(&at) {
            1.0
        } else {
            PREFIX + PREFIX_MORE * letters.len() as f32 / (end - start) as f32
        }
    }
}

/// Whether one was meant to be the other: one or two letters more, less or swapped, but never the first one.
fn nearly(typed: &[char], word: &[char]) -> bool {
    let most = match typed.len() {
        0..4 => return false,
        4..8 => 1,
        _ => 2,
    };
    if typed.first() != word.first() || typed.len().abs_diff(word.len()) > most {
        return false;
    }
    let wide = word.len() + 1;
    let mut rows: Vec<Vec<usize>> = vec![(0..wide).collect()];
    for (i, a) in typed.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, b) in word.iter().enumerate() {
            let mut cost = (rows[i][j + 1] + 1).min(row[j] + 1).min(rows[i][j] + usize::from(a != b));
            if i > 0 && j > 0 && *a == word[j - 1] && typed[i - 1] == *b {
                cost = cost.min(rows[i - 1][j - 1] + 1);
            }
            row.push(cost);
        }
        rows.push(row);
    }
    rows[typed.len()][word.len()] <= most
}

fn folded(text: &str) -> Vec<char> {
    text.chars().map(fold).collect()
}

/// One letter for one, so that the places stay the same.
fn fold(letter: char) -> char {
    let small = letter.to_lowercase().next().unwrap_or(letter);
    match small {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' | 'đ' | 'ð' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' | 'ħ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => 'i',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' | 'ŧ' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        '’' | '‘' => '\'',
        it => it,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(typed: &str, name: &str) -> Option<Fit> {
        Query::new(typed).fit(&[Field::new(name, 1.0)])
    }

    fn score(typed: &str, name: &str) -> f32 {
        fit(typed, name).map_or(0.0, |it| it.score)
    }

    #[test]
    fn whole_words_come_before_beginnings_and_beginnings_before_joined_words() {
        assert_eq!(fit("settings", "Settings").map(|it| it.class), Some(Class::Name));
        assert!(score("sync", "offline sync") > score("syn", "offline sync"));
        assert!(score("syn", "offline sync") > score("offlinesync", "feat/offline-sync"));
        assert!(score("offlinesync", "feat/offline-sync") > 0.0);
        assert_eq!(score("ync", "offline sync"), 0.0);
        assert!(score("sync", "offlineSync") > 0.0, "a capital begins a word");
        assert_eq!(score("offline/sync", "offline-sync"), 1.0);
    }

    #[test]
    fn every_word_has_to_be_there_but_fillers() {
        assert!(score("thread new", "New thread") > 0.0);
        assert!(score("new thread", "New thread") > score("thread new", "New thread"));
        assert_eq!(score("new window", "New thread"), 0.0);
        assert!(score("copy the thread", "Copy thread") > 0.0);
        assert_eq!(score("the", "Copy thread"), 0.0);
        assert_eq!(score("\"thread copy\"", "Copy thread"), 0.0);
        assert!(score("\"copy thr\"", "Copy thread") > 0.0);
        assert!(score("\"copy", "\"copy") > 0.0);
    }

    #[test]
    fn accents_and_mistakes_are_overlooked() {
        assert!(score("loschen", "Thread löschen") > 0.0);
        assert!(score("LÖSCHEN", "Thread löschen") > 0.0);
        let typo = |typed: &str| Query::new(typed).overlooking_typos().fit(&[Field::new("Settings", 1.0)]);
        assert_eq!(fit("setings", "Settings"), None);
        assert_eq!(typo("setings").map(|it| it.class), Some(Class::Typo));
        assert_eq!(typo("sttings").map(|it| it.class), Some(Class::Typo));
        assert_eq!(typo("ettings"), None);
    }

    #[test]
    fn the_field_with_the_words_is_named() {
        let inside = Field { inside: true, ..Field::new("Refactoring", 1.0) };
        let fields = [inside, Field::new("feat/login", 0.6)];
        assert_eq!(Query::new("login").fit(&fields).map(|it| it.field), Some(1));
        let within = Query::new("actor").fit(&fields);
        assert_eq!(within.map(|it| (it.field, it.class)), Some((0, Class::Loose)));
        assert!(Query::new("  ").is_empty());
        assert_eq!(Query::new("#42").fit(&[Field::new("42", 1.0)]).map(|it| it.score), Some(1.0));
    }
}
