//! What a message refers to stands in its text as a link: `[its name](thread:<id>)`.

use std::ops::Range;

use crate::ThreadId;

/// In one line, so that nothing in the words ends the link.
pub(crate) fn written(words: &str, kind: &str, id: &str) -> String {
    let mut all = String::from("[");
    for letter in words.chars() {
        match letter {
            '\n' => all.push_str("\\n"),
            '\r' => {}
            '\\' | '[' | ']' => all.extend(['\\', letter]),
            _ => all.push(letter),
        }
    }
    all + "](" + kind + ":" + id + ")"
}

/// The words of the link at the beginning of a text, its id, and how much of the text it is.
fn at_start<'a>(text: &'a str, kind: &str) -> Option<(String, &'a str, usize)> {
    let mut words = String::new();
    let mut letters = text.strip_prefix('[')?.char_indices();
    let end = loop {
        match letters.next()? {
            (_, '\\') => match letters.next()?.1 {
                'n' => words.push('\n'),
                it @ ('\\' | '[' | ']') => words.push(it),
                _ => return None,
            },
            (at, ']') => break at + 2,
            (_, '[' | '\n') => return None,
            (_, it) => words.push(it),
        }
    };
    let rest = text[end..].strip_prefix('(')?.strip_prefix(kind)?.strip_prefix(':')?;
    let id = &rest[..rest.find(')')?];
    Some((words, id, text.len() - rest.len() + id.len() + 1))
}

/// All links of a kind whose id can be read, and where they stand.
pub(crate) fn found<T>(
    text: &str,
    kind: &str,
    read: impl Fn(String, &str) -> Option<T>,
) -> Vec<(Range<usize>, T)> {
    let mut found = Vec::new();
    // Most messages have none.
    if !text.contains(&format!("]({kind}:")) {
        return found;
    }
    let mut at = 0;
    while let Some(next) = text[at..].find('[').map(|it| at + it) {
        let link = at_start(&text[next..], kind);
        at = match link.and_then(|(words, id, long)| Some((read(words, id)?, long))) {
            Some((it, long)) => {
                found.push((next..next + long, it));
                next + long
            }
            None => next + 1,
        };
    }
    found
}

/// The text with something else in place of each of them.
pub(crate) fn instead<T>(
    text: &str,
    found: Vec<(Range<usize>, T)>,
    mut each: impl FnMut(&T) -> String,
) -> String {
    let (mut all, mut at) = (String::new(), 0);
    for (range, it) in found {
        all.push_str(&text[at..range.start]);
        all.push_str(&each(&it));
        at = range.end;
    }
    all + &text[at..]
}

/// What a message refers to, for the block after it. Nothing in it can end the block or name a skill.
pub(crate) fn contained(all: &Vec<serde_json::Value>) -> String {
    let all = serde_json::to_string_pretty(all).unwrap_or_default();
    all.replace('<', "\\u003c").replace('>', "\\u003e").replace('$', "\\u0024")
}

/// Another thread that a message names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedThread {
    pub thread: ThreadId,
    pub title: String,
}

impl NamedThread {
    pub fn written(&self) -> String {
        written(&self.title, "thread", &self.thread.to_string())
    }
}

pub fn threads_in(text: &str) -> Vec<(Range<usize>, NamedThread)> {
    found(text, "thread", |title, id| Some(NamedThread { thread: id.parse().ok()?, title }))
}

/// A computer that the agent may use, which a message names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedMachine {
    pub id: String,
    pub name: String,
}

impl NamedMachine {
    pub fn written(&self) -> String {
        written(&self.name, "machine", &self.id)
    }
}

pub fn machines_in(text: &str) -> Vec<(Range<usize>, NamedMachine)> {
    found(text, "machine", |name, id| (!id.is_empty()).then(|| NamedMachine { id: id.into(), name }))
}

/// A model that a message names, with the account that runs it: `[its name](model:<account>/<id>)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedModel {
    pub account: String,
    pub model: String,
    pub name: String,
}

impl NamedModel {
    pub fn written(&self) -> String {
        written(&self.name, "model", &format!("{}/{}", self.account, self.model))
    }
}

pub fn models_in(text: &str) -> Vec<(Range<usize>, NamedModel)> {
    found(text, "model", |name, id| {
        let (account, model) = id.split_once('/').filter(|(_, it)| !it.is_empty())?;
        Some(NamedModel { account: account.into(), model: model.into(), name })
    })
}

/// With the bare names of all that is named.
pub(crate) fn by_name(text: &str) -> String {
    let text = instead(text, threads_in(text), |it| it.title.clone());
    let text = instead(&text, machines_in(&text), |it| it.name.clone());
    instead(&text, models_in(&text), |it| it.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_named_thread_is_read_as_it_was_written() {
        let named = NamedThread { thread: ThreadId::new(), title: "Fix [a] \\ (b)".into() };
        let text = format!("As in {}, but [here](thread:no)", named.written());
        let found = threads_in(&text);
        assert_eq!(found, [(6..6 + named.written().len(), named)]);
        assert_eq!(by_name(&text), "As in Fix [a] \\ (b), but [here](thread:no)");
    }

    #[test]
    fn computers_and_models_are_read_as_they_were_written() {
        let machine = NamedMachine { id: "atlas".into(), name: "Atlas".into() };
        let model = NamedModel {
            account: "opencode".into(),
            model: "anthropic/opus[1m]".into(),
            name: "Opus".into(),
        };
        let text = format!("Run it on {} with {}", machine.written(), model.written());
        assert_eq!(machines_in(&text)[0].1, machine);
        assert_eq!(models_in(&text)[0].1, model);
        assert_eq!(by_name(&text), "Run it on Atlas with Opus");
        assert!(models_in("[a](model:b) [a](model:b/)").is_empty());
    }
}
