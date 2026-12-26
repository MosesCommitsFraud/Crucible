//! What a message names, such as files and skills, stands there by its name with a sign. Each remembers how it is written in full.

use std::ops::Range;

use crucible_kit::chip::Refers;
use crucible_kit::{Look, chip, split_path};
use crucible_proto::{
    FileQuote, KeptKey, NamedThread, Quote, Skill, file_quotes_in, kept_keys_in, machines_in, models_in,
    quotes_in, threads_in,
};
use crucible_theme::{file_icon, icons, sign_picture};
use rune::{Icon, PillStyle, Pixels, TextEdit};

use super::lines::{Kind, lines};
use crate::app::App;

/// So many letters of a quote or a title are shown.
const SHOWN: usize = 36;

/// Room at the end of a quote for the pen that comments on it. Unlike a wide space, every font has these.
const PEN: &str = "\u{a0}\u{a0}\u{a0}\u{a0}\u{a0}";

/// What the agent gets.
pub fn source(edit: &TextEdit) -> String {
    let mut all = String::with_capacity(edit.text.len());
    let mut at = 0;
    for (range, id) in edit.pills() {
        all.push_str(&edit.text[at..range.start]);
        all.push_str(id);
        at = range.end;
    }
    all + &edit.text[at..]
}

/// How a file or a folder is written. With a space in it, a path needs quotes.
pub fn file(path: &str) -> String {
    if path.contains(' ') { format!("@\"{path}\"") } else { format!("@{path}") }
}

/// The path in what [`file`] wrote.
pub fn path(written: &str) -> Option<&str> {
    Some(written.strip_prefix('@')?.trim_matches('"'))
}

/// The part of an answer that it stands for.
pub fn quote(written: &str) -> Option<Quote> {
    quotes_in(written).pop().map(|it| it.1)
}

/// The lines of a file that it stands for.
pub fn file_quote(written: &str) -> Option<FileQuote> {
    file_quotes_in(written).pop().map(|it| it.1)
}

/// The thread that it names.
pub fn thread(written: &str) -> Option<NamedThread> {
    threads_in(written).pop().map(|it| it.1)
}

/// The key in a file that it names.
pub fn key(written: &str) -> Option<KeptKey> {
    kept_keys_in(written).pop().map(|it| it.1)
}

fn one_line(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cut(words: &str) -> String {
    let short: String = words.chars().take(SHOWN).collect();
    if short.len() < words.len() { format!("{}…", short.trim_end()) } else { short }
}

fn label(written: &str) -> String {
    if let Some(named) = thread(written) {
        return cut(&named.title);
    }
    if let Some(quote) = quote(written) {
        let said = cut(&quote.line());
        if quote.comment.is_empty() {
            return said + PEN;
        }
        let few: String = quote.line().chars().take(SHOWN / 2).collect();
        return format!("{}… · {}{PEN}", few.trim_end(), cut(&one_line(&quote.comment)));
    }
    if let Some(FileQuote { path, lines: (first, last), .. }) = file_quote(written) {
        let name = split_path(&path).1;
        return if first == last {
            format!("{name} L{first}")
        } else {
            format!("{name} L{first}\u{2013}L{last}")
        };
    }
    if let Some(key) = key(written) {
        return key.name;
    }
    if let Some((_, machine)) = machines_in(written).pop() {
        return cut(&machine.name);
    }
    if let Some((_, model)) = models_in(written).pop() {
        return cut(&model.name);
    }
    match path(written) {
        Some(path) => split_path(path.trim_end_matches('/')).1.into(),
        None => written.trim_start_matches('$').into(),
    }
}

/// Puts one in place of `range`.
pub fn put(edit: &mut TextEdit, range: Range<usize>, written: &str) {
    edit.replace_with_pill(range, written, &label(written));
}

/// Where files, skills, threads and answers are named in a text. The word has to be over, or it may still become another.
fn named(text: &str, skills: &[Skill]) -> Vec<Range<usize>> {
    let quotes = quotes_in(text).into_iter().map(|it| it.0);
    let threads = threads_in(text).into_iter().map(|it| it.0);
    let files = file_quotes_in(text).into_iter().map(|it| it.0);
    let keys = kept_keys_in(text).into_iter().map(|it| it.0);
    let machines = machines_in(text).into_iter().map(|it| it.0);
    let models = models_in(text).into_iter().map(|it| it.0);
    let mut links: Vec<_> =
        quotes.chain(threads).chain(files).chain(keys).chain(machines).chain(models).collect();
    // A quote may name a key itself, which stays a part of it.
    links.sort_by_key(|it| it.start);
    let mut end = 0;
    links.retain(|it| {
        let apart = it.start >= end;
        end = end.max(it.end);
        apart
    });
    let mut found = links.clone();
    for line in lines(text).iter().filter(|it| !matches!(it.kind, Kind::Code | Kind::Fence { .. })) {
        let mut at = line.start;
        let mut in_code = false;
        while let Some(letter) = text[at..line.end].chars().next() {
            let start = at;
            at += letter.len_utf8();
            in_code ^= letter == '`';
            let begins = text[line.start..start].chars().next_back().is_none_or(char::is_whitespace);
            if in_code || !begins || !matches!(letter, '@' | '$') {
                continue;
            }
            let rest = &text[at..line.end];
            let length = match rest.strip_prefix('"').and_then(|it| it.find('"')) {
                Some(quoted) if letter == '@' => quoted + 2,
                _ => rest.find(char::is_whitespace).unwrap_or(rest.len()),
            };
            let word = &rest[..length];
            let is_over = text[at + length..].starts_with(char::is_whitespace);
            let known = match letter {
                '@' => {
                    word.contains(['/', '.']) && !word.contains('@') && !word.ends_with(['.', ',', ':', ')'])
                }
                _ => skills.iter().any(|it| it.name == word),
            };
            if is_over && known && !links.iter().any(|it| it.start < at + length && start < it.end) {
                found.push(start..at + length);
                at += length;
            }
        }
    }
    found.sort_by_key(|it| it.start);
    found
}

/// A text to go on writing.
pub fn edit(text: impl Into<String>, skills: &[Skill]) -> TextEdit {
    let text = text.into();
    let named = named(&text, skills);
    if named.is_empty() {
        return TextEdit::new(text);
    }
    let mut edit = TextEdit::new("");
    write(&mut edit, &text, named);
    let mut whole = TextEdit::new(edit.text.clone());
    // Nobody can take back what was there from the start.
    whole.set_marks(edit.marks().to_vec());
    whole
}

/// Writes what was pasted. Returns whether there is anything in it that is more than text.
pub fn paste(edit: &mut TextEdit, text: &str, skills: &[Skill]) -> bool {
    let named = named(text, skills);
    if named.is_empty() {
        return false;
    }
    edit.undo_group(|edit| write(edit, text, named));
    true
}

fn write(edit: &mut TextEdit, text: &str, named: Vec<Range<usize>>) {
    let mut at = 0;
    for range in named {
        edit.insert(&text[at..range.start]);
        let written = &text[range.clone()];
        edit.insert_pill(written, &label(written));
        at = range.end;
    }
    edit.insert(&text[at..]);
}

/// An account and the logo of its agent.
type Logo = (String, &'static Icon);

/// The logos for the models that are named in it.
pub fn logos(app: &App, edit: &TextEdit) -> Vec<Logo> {
    let named = edit.pills().flat_map(|(_, id)| models_in(id)).map(|it| it.1.account);
    named.filter_map(|id| Some((app.logo_of(&id)?.0, id))).map(|(logo, id)| (id, logo)).collect()
}

/// Which of the three kinds it is.
fn refers(written: &str) -> Refers {
    if thread(written).is_some() || quote(written).is_some() {
        Refers::Talk
    } else if file_quote(written).is_some() || path(written).is_some() {
        Refers::File
    } else {
        Refers::Tool
    }
}

pub fn look(written: &str, look: &Look) -> PillStyle {
    let ink = refers(written).ink(look);
    PillStyle::new().bg(ink.alpha(chip::FILL)).fg(ink).radius(chip::RADIUS).pad_x(5.0).margin_x(1.0)
}

/// The sign before the name.
pub fn picture(written: &str, logos: &[Logo], look: &Look) -> Option<Pixels> {
    sign_picture(sign(written, logos), refers(written).ink(look))
}

fn sign(written: &str, logos: &[Logo]) -> &'static Icon {
    if thread(written).is_some() {
        return &icons::MESSAGES_SQUARE;
    }
    if !machines_in(written).is_empty() {
        return &icons::SERVER;
    }
    if let Some((_, model)) = models_in(written).pop() {
        return logos.iter().find(|it| it.0 == model.account).map_or(&icons::AGENT, |it| it.1);
    }
    if written.starts_with('[') {
        return &icons::QUOTE;
    }
    if key(written).is_some() {
        return &icons::LOCK;
    }
    match path(written) {
        Some(path) if path.ends_with('/') => &icons::FOLDER,
        Some(path) => &file_icon(path).icon,
        None => &icons::BOX,
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::{ItemId, SkillSource, ThreadId};

    use super::*;

    fn skills() -> Vec<Skill> {
        let skill = Skill {
            name: "review".into(),
            detail: String::new(),
            text: "/review".into(),
            switched_off: false,
            source: Some(SkillSource::Personal),
        };
        vec![skill]
    }

    #[test]
    fn a_message_keeps_what_stands_behind_its_chips() {
        let said = "Look at @src/a_b.rs and @\"my notes/x.md\" with $review now";
        let edit = edit(said, &skills());
        assert_eq!(edit.text, "Look at a_b.rs and x.md with review now");
        assert_eq!(source(&edit), said);
    }

    #[test]
    fn a_kept_key_stands_there_by_its_name() {
        let file = format!("/srv/crucible/secrets/files/{}", "0f".repeat(16));
        let said = format!("Use {} now", KeptKey { name: "MY_KEY".into(), file }.written());
        let edit = edit(said.clone(), &[]);
        assert_eq!((edit.text.as_str(), source(&edit)), ("Use MY_KEY now", said));
    }

    #[test]
    fn only_names_that_are_over_become_chips() {
        for said in [
            "@src/a.rs",
            "Ask @reviewer now",
            "$20 or $nothing at all",
            "me@home.org now",
            "`@src/a.rs ` now",
            "```\n@src/a.rs now\n```",
            "see @src/a.rs, then",
        ] {
            assert_eq!(edit(said, &skills()).pills().count(), 0, "{said}");
        }
        assert_eq!(edit("@src/a.rs\nnow", &skills()).pills().count(), 1);
    }

    #[test]
    fn a_name_that_runs_into_a_link_leaves_the_link_whole() {
        let link = NamedThread { title: "Fix the login".into(), thread: ThreadId::new() }.written();
        let said = format!("@src/{link} now");
        let edit = edit(said.clone(), &[]);
        assert_eq!((edit.text.as_str(), source(&edit)), ("@src/Fix the login now", said));
    }

    #[test]
    fn a_key_that_a_quote_names_stays_in_the_quote() {
        let key = KeptKey {
            name: "MY_KEY".into(),
            file: "/srv/crucible/secrets/files/".to_owned() + &"0f".repeat(16),
        };
        let quote =
            Quote { item: ItemId::new(), text: format!("Use {}", key.written()), comment: String::new() };
        let said = format!("{} and {}", quote.written(), key.written());
        let edit = edit(said.clone(), &[]);
        assert_eq!((edit.pills().count(), source(&edit)), (2, said));
    }

    #[test]
    fn what_is_pasted_gets_its_chips() {
        let mut edit = TextEdit::new("See ");
        edit.set_caret(4);
        assert!(!paste(&mut edit, "nothing", &[]));
        assert!(paste(&mut edit, "@src/a.rs there", &[]));
        assert_eq!((edit.text.as_str(), source(&edit).as_str()), ("See a.rs there", "See @src/a.rs there"));
        edit.undo();
        assert_eq!(edit.text, "See ");
    }
}
