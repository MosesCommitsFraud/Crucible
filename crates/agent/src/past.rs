//! What was said in the conversations that a provider's own program keeps, so that a thread can go on with one of
//! them. The records are only read. What is taken from them and what is left out follows DevBench, see
//! THIRD_PARTY_NOTICES.md.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use crucible_proto::Time;

/// The first message stays, and so many after it, the latest ones.
const MOST: usize = 199;
/// So much of a record is looked at to learn where its conversation took place.
const BEGINNING: u64 = 1024 * 1024;
/// A longer line holds pictures or the output of a tool, and none of it is wanted.
const LINE: usize = 4 * 1024 * 1024;
/// Characters of a name that is made from the first message.
const NAME: usize = 100;

/// A conversation as far as it was read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Past {
    /// What the program resumes it by.
    pub native: Option<String>,
    /// Where the agent worked at first.
    pub folder: Option<PathBuf>,
    pub title: Option<String>,
    pub model: Option<String>,
    pub said: Vec<Said>,
    /// How many messages are missing after the first one.
    pub omitted: usize,
    /// Another agent began it, not the user.
    pub inner: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    pub user: bool,
    pub text: String,
    pub at: Time,
}

/// Takes a conversation out of its record, line by line.
pub trait Teller {
    fn read(&mut self, line: &str, past: &mut Past);
}

impl Past {
    pub fn say(&mut self, user: bool, text: &str, at: Time) {
        // An agent may have worked for days.
        if self.said.len() > MOST {
            self.said.remove(1);
            self.omitted += 1;
        }
        self.said.push(Said { user, text: text.to_owned(), at });
    }

    /// Whether there is something to go on with: both of them said something.
    pub fn is_whole(&self) -> bool {
        !self.inner
            && self.native.is_some()
            && [true, false].iter().all(|who| self.said.iter().any(|it| it.user == *who))
    }
}

/// The first line of what the user asked, for a conversation without a name.
pub fn name(text: &str) -> Option<String> {
    let line = text.trim().lines().next()?;
    let name: String = line.chars().take(NAME).collect();
    Some(name.trim().to_owned()).filter(|it| !it.is_empty())
}

/// Where a conversation took place, which its record says near its beginning.
pub fn glance(path: &Path, teller: &mut dyn Teller) -> io::Result<Past> {
    read(File::open(path)?.take(BEGINNING), teller, |past| past.folder.is_some() || past.inner)
}

pub fn whole(path: &Path, teller: &mut dyn Teller) -> io::Result<Past> {
    read(File::open(path)?, teller, |_| false)
}

fn read(from: impl Read, teller: &mut dyn Teller, enough: impl Fn(&Past) -> bool) -> io::Result<Past> {
    let (mut from, mut past, mut line) =
        (BufReader::with_capacity(256 * 1024, from), Past::default(), Vec::new());
    loop {
        line.clear();
        if from.by_ref().take(LINE as u64).read_until(b'\n', &mut line)? == 0 {
            return Ok(past);
        }
        if line.len() == LINE && !line.ends_with(b"\n") {
            from.skip_until(b'\n')?;
            continue;
        }
        if let Ok(line) = std::str::from_utf8(&line) {
            teller.read(line, &mut past);
        }
        if enough(&past) {
            return Ok(past);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every line is a message, the user's where it begins with `>`.
    struct Plain;

    impl Teller for Plain {
        fn read(&mut self, line: &str, past: &mut Past) {
            match line.trim_end().strip_prefix("in ") {
                Some(folder) => past.folder = Some(folder.into()),
                None => past.say(line.starts_with('>'), line.trim_end(), 0),
            }
        }
    }

    #[test]
    fn a_long_conversation_keeps_its_first_message_and_the_latest() {
        let written: String = (0..500).map(|it| format!("> {it}\n")).collect();
        let past = read(written.as_bytes(), &mut Plain, |_| false).unwrap();
        assert_eq!((past.said.len(), past.omitted), (MOST + 1, 500 - MOST - 1));
        assert_eq!((past.said[0].text.as_str(), past.said[1].text.as_str()), ("> 0", "> 301"));
        assert_eq!(past.said[MOST].text, "> 499");
        assert!(!past.is_whole());
    }

    #[test]
    fn a_line_with_a_picture_is_passed_over() {
        let written = format!("> look\n{}\nin /code\n> later\n", "x".repeat(LINE + 10));
        let past = read(written.as_bytes(), &mut Plain, |it| it.folder.is_some()).unwrap();
        assert_eq!((past.said.len(), past.folder), (1, Some("/code".into())));
    }

    #[test]
    fn a_name_is_the_first_line_of_the_question() {
        assert_eq!(name("\n Fix the test \nIt fails").as_deref(), Some("Fix the test"));
        assert_eq!(name(&"ä".repeat(300)).unwrap().chars().count(), NAME);
        assert_eq!(name(" \n"), None);
    }
}
