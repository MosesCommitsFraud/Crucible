//! Completes `@name` and `#12` in what the user writes about a pull request. What counts as one of them follows
//! DevBench, see tools/licenses.toml.

use std::borrow::Cow;

use crucible_proto::{Person, ProjectId, PullState, Reason, Reference, Suggest};
use rune::{Key, KeyEvent, TextEdit};

use crate::app::App;
use crate::desk::{Field, words};
use crate::pull_page::{compose, remarks};

/// How many are offered.
const MOST: usize = 8;

/// The word at the caret that can be completed, and where it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Begun {
    pub sign: char,
    pub words: String,
    from: usize,
    to: usize,
}

impl Begun {
    fn at(text: &str, caret: usize) -> Option<Self> {
        let (before, after) = (text.get(..caret)?, text.get(caret..)?);
        if after.chars().next().is_some_and(|it| !it.is_whitespace()) {
            return None;
        }
        let from = before.char_indices().rev().find(|it| it.1.is_whitespace());
        let from = from.map_or(0, |(at, it)| at + it.len_utf8());
        let mut signs = before[from..].chars();
        let sign = signs.next().filter(|it| matches!(it, '@' | '#' | '!'))?;
        let words = signs.as_str();
        let first = |it: char| it.is_alphanumeric() || it == '_' || it == '-' && sign != '@';
        let fine = |it: char| it.is_alphanumeric() || it == '_' || it == '-' || it == '.' && sign == '@';
        let fits = words.chars().next().is_none_or(first) && words.chars().all(fine);
        fits.then(|| Self { sign, words: words.to_owned(), from, to: caret })
    }

    pub fn what(&self) -> Suggest {
        if self.sign == '@' { Suggest::People } else { Suggest::References(self.sign) }
    }
}

#[derive(Default)]
pub struct Completing {
    /// The user closed the list for what begins here in this text.
    closed: Option<(usize, String)>,
    /// The line that is chosen while these words are written.
    line: (String, usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    Person(Person),
    Reference(char, Reference),
}

impl Offer {
    pub fn written(&self) -> String {
        match self {
            Self::Person(it) => format!("@{}", it.login),
            Self::Reference(sign, it) => format!("{sign}{}", it.number),
        }
    }

    fn fits(&self, words: &str) -> bool {
        let has = |it: &str| it.to_lowercase().contains(words);
        match self {
            Self::Person(it) => has(&it.login) || has(&it.name),
            Self::Reference(_, it) => it.number.to_string().starts_with(words) || has(&it.title),
        }
    }

    pub fn state(&self) -> Option<(bool, PullState)> {
        match self {
            Self::Person(_) => None,
            Self::Reference(_, it) => Some((it.pull, it.state)),
        }
    }
}

impl App {
    /// The field about a pull request that has the keyboard, and what is in it.
    pub fn written_field(&self) -> Option<(Cow<'static, str>, &TextEdit)> {
        let pulls = &self.pulls;
        let own = [(compose::comment_field(self), &pulls.comment), (compose::FIELD, &pulls.summary)];
        let files = pulls.files.written().map(|it| (crucible_diff::FIELD, it));
        let fixed = own.into_iter().chain(files).map(|(key, it)| (Cow::Borrowed(key), it));
        let answers = pulls.answering.iter().map(|it| (remarks::field(&it.0).into(), &it.1));
        let desk = pulls.desk.writing.iter().filter(|it| it.field != Field::Title);
        let desk = desk.map(|it| (words::key(&it.field).into(), &it.words));
        fixed.chain(answers).chain(desk).find(|it| it.1.focused)
    }

    fn written_words(&mut self) -> Option<&mut TextEdit> {
        let pulls = &mut self.pulls;
        let own = [&mut pulls.comment, &mut pulls.summary].into_iter().chain(pulls.files.written_mut());
        let answers = pulls.answering.iter_mut().map(|it| &mut it.1);
        let desk = pulls.desk.writing.iter_mut().filter(|it| it.field != Field::Title);
        own.chain(answers).chain(desk.map(|it| &mut it.words)).find(|it| it.focused)
    }

    /// What is to be completed now, and in which project.
    pub fn completes(&self) -> Option<(ProjectId, Begun)> {
        let (project, _) = self.pulls.viewing?;
        let (_, edit) = self.written_field()?;
        if edit.anchor != edit.focus {
            return None;
        }
        let begun = Begun::at(&edit.text, edit.focus)?;
        let closed = &self.suggestions.completing.closed;
        let is_closed = closed.as_ref().is_some_and(|(from, text)| *from == begun.from && *text == edit.text);
        let known = self.suggestions.known(project, begun.what(), "");
        // Not every forge knows what the sign stands for.
        let offered = !known.failed.is_some_and(|it| it.reason == Some(Reason::NotOffered));
        (!is_closed && offered).then_some((project, begun))
    }

    pub fn completions(&self, project: ProjectId, begun: &Begun) -> Vec<Offer> {
        let known = self.suggestions.known(project, begun.what(), &begun.words);
        let words = begun.words.to_lowercase();
        let mut all: Vec<Offer> = Vec::new();
        // What was found for more of the words comes first.
        for found in known.all.iter().rev() {
            let people = found.people.iter().cloned().map(Offer::Person);
            let references = found.references.iter().cloned().map(|it| Offer::Reference(begun.sign, it));
            for it in people.chain(references).filter(|it| it.fits(&words)) {
                if all.len() < MOST && !all.contains(&it) {
                    all.push(it);
                }
            }
        }
        all
    }

    /// The line that is chosen among so many.
    pub fn completion_line(&self, begun: &Begun, lines: usize) -> usize {
        let (words, line) = &self.suggestions.completing.line;
        if *words == begun.words { (*line).min(lines.saturating_sub(1)) } else { 0 }
    }

    pub fn point_at_completion(&mut self, line: usize) {
        if let Some((_, begun)) = self.completes() {
            self.suggestions.completing.line = (begun.words, line);
        }
    }

    pub fn close_completions(&mut self) {
        let Some((_, begun)) = self.completes() else { return };
        let text = self.written_field().map(|it| it.1.text.clone()).unwrap_or_default();
        self.suggestions.completing.closed = Some((begun.from, text));
    }

    /// Puts it where the word stands that was begun, with a space after it.
    pub fn complete(&mut self, line: usize) {
        let Some((project, begun)) = self.completes() else { return };
        let Some(offer) = self.completions(project, &begun).into_iter().nth(line) else { return };
        let Some(edit) = self.written_words() else { return };
        let spaced = edit.text[begun.to..].starts_with([' ', '\t']);
        edit.set_selection(begun.from, begun.to);
        edit.insert(&(offer.written() + if spaced { "" } else { " " }));
        if spaced {
            edit.set_caret(begun.from + offer.written().len() + 1);
        }
    }

    /// Whether the key was for the list.
    pub fn completing_key(&mut self, key: &KeyEvent) -> bool {
        let Some((project, begun)) = self.completes() else { return false };
        if key.key == Key::Escape {
            self.close_completions();
            return true;
        }
        let lines = self.completions(project, &begun).len();
        let plain = !key.mods.shift && !key.mods.cmd && !key.mods.ctrl && !key.mods.alt;
        if lines == 0 || !plain {
            return false;
        }
        let line = self.completion_line(&begun, lines);
        match key.key {
            Key::Down => self.point_at_completion((line + 1) % lines),
            Key::Up => self.point_at_completion((line + lines - 1) % lines),
            Key::Enter | Key::Tab => self.complete(line),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_end(text: &str) -> Option<(char, String)> {
        Begun::at(text, text.len()).map(|it| (it.sign, it.words))
    }

    #[test]
    fn a_word_after_a_sign_is_completed() {
        assert_eq!(at_end("@"), Some(('@', String::new())));
        assert_eq!(at_end("thanks @mona.l"), Some(('@', "mona.l".into())));
        assert_eq!(at_end("see\n#12"), Some(('#', "12".into())));
        assert_eq!(at_end("see !fix-it"), Some(('!', "fix-it".into())));
        assert_eq!(at_end("für @jürgen"), Some(('@', "jürgen".into())));
    }

    #[test]
    fn other_words_are_left_alone() {
        assert_eq!(at_end("mona@example"), None);
        assert_eq!(at_end("@mona "), None);
        assert_eq!(at_end("## Title"), None);
        assert_eq!(at_end("@acme/web"), None);
        // The caret stands in the middle of a word.
        assert_eq!(Begun::at("@mona", 3), None);
        assert_eq!(Begun::at("@mo na", 3).map(|it| it.words), Some("mo".into()));
    }
}
