//! What the conversations a provider's own program keeps say about use, whoever started them.
//!
//! Only numbers, times, models and folders are taken out of them, never what was said.

use std::collections::HashMap;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crucible_proto::{KindCosts, Time};

use crate::past::Teller;

pub type Price = Arc<dyn Fn(&Answer) -> Option<f64> + Send + Sync>;

/// Where a provider's program keeps its conversations, and how they are read.
#[derive(Clone)]
pub struct History {
    /// One file of lines for each conversation, in any folder below these.
    pub folders: Vec<PathBuf>,
    pub reader: fn() -> Box<dyn Reader>,
    /// What the API would charge for an answer, in US dollars, if its model has a known price.
    pub price: Price,
    /// How to read what was said in them, where a thread can go on with one.
    pub teller: Option<fn() -> Box<dyn Teller>>,
}

impl History {
    /// What tokens of a model cost by their kind, for `cost` in all or, where nobody named that, at its prices.
    pub fn kinds(&self, model: &str, tokens: &Tokens, cost: Option<f64>) -> Option<KindCosts> {
        // Few enough that no price for a long prompt applies.
        const FEW: u64 = 1000;
        let each = |tokens: Tokens| {
            let (session, model) = ("".into(), model.into());
            let (key, at, effort, folder, speed, cost, asked) = (0, 0, None, None, Speed::Standard, None, 0);
            let answer = Answer { key, session, at, model, effort, folder, tokens, speed, cost, asked };
            (self.price)(&answer).map(|it| it / FEW as f64)
        };
        let none = Tokens::default();
        let input = each(Tokens { input: FEW, ..none })?;
        let known = KindCosts {
            input: tokens.input as f64 * input,
            output: tokens.output as f64 * each(Tokens { output: FEW, ..none })?,
            cache_read: tokens.cache_read as f64 * each(Tokens { cache_read: FEW, ..none })?,
            cache_write: tokens.cache_write as f64 * each(Tokens { cache_write: FEW, ..none })?,
            saved: 0.0,
        };
        let saved = tokens.cache_read as f64 * input - known.cache_read;
        let sum = known.input + known.output + known.cache_read + known.cache_write;
        let scale = cost.filter(|_| sum > 0.0).map_or(1.0, |it| it / sum);
        Some(KindCosts {
            input: known.input * scale,
            output: known.output * scale,
            cache_read: known.cache_read * scale,
            cache_write: known.cache_write * scale,
            saved: saved * scale,
        })
    }

    /// How many times the usual price an answer of a model costs at that speed, where both are known.
    pub fn faster(&self, model: &str, speed: Speed, at: Time) -> Option<f64> {
        let tokens = Tokens { output: 1000, ..Tokens::default() };
        let of = |speed| {
            let (session, model) = ("".into(), model.into());
            let (key, effort, folder, cost, asked) = (0, None, None, None, 0);
            let answer = Answer { key, session, at, model, effort, folder, tokens, speed, cost, asked };
            (self.price)(&answer).filter(|it| *it > 0.0)
        };
        Some(of(speed)? / of(Speed::Standard)?)
    }
}

/// How fast a model answered. Faster costs more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Speed {
    #[default]
    Standard,
    Fast,
    Ultrafast,
}

impl Speed {
    /// By the name an agent gives it.
    pub fn of(name: Option<&str>) -> Self {
        match name {
            Some("fast" | "priority") => Self::Fast,
            Some("ultrafast") => Self::Ultrafast,
            _ => Self::Standard,
        }
    }
}

/// Reads one conversation from its beginning, and later what was added to it.
pub trait Reader: Send {
    /// A line without any of these says nothing about use and is not even parsed.
    fn marks(&self) -> &'static [&'static str];
    fn read(&mut self, line: &str, found: &mut Found);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tokens {
    /// Without what was read from the cache or written to it.
    pub input: u64,
    pub output: u64,
    /// The part of `output` that nobody reads.
    pub thinking: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// The part of `cache_write` that is kept for longer, which costs more.
    pub cache_long: u64,
}

impl Tokens {
    /// Everything that was sent.
    pub fn prompt(&self) -> u64 {
        self.input + self.cache_read + self.cache_write
    }

    fn most(self, other: Self) -> Self {
        Self {
            input: self.input.max(other.input),
            output: self.output.max(other.output),
            thinking: self.thinking.max(other.thinking),
            cache_read: self.cache_read.max(other.cache_read),
            cache_write: self.cache_write.max(other.cache_write),
            cache_long: self.cache_long.max(other.cache_long),
        }
    }
}

/// One answer of a model.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    /// The same wherever the same answer is written down again.
    pub key: u64,
    /// The provider's id of the conversation it belongs to.
    pub session: Arc<str>,
    pub at: Time,
    pub model: Arc<str>,
    pub effort: Option<Arc<str>>,
    /// Where the agent worked.
    pub folder: Option<Arc<str>>,
    pub tokens: Tokens,
    pub speed: Speed,
    /// The price as the program wrote it down, if it did.
    pub cost: Option<f64>,
    /// How many messages of the user came right before it.
    pub asked: u32,
}

/// The answers of one conversation, each once.
#[derive(Default)]
pub struct Found {
    answers: Vec<Answer>,
    places: HashMap<u64, usize>,
}

impl Found {
    /// The same answer may be written down several times while it grows. Its last state counts.
    pub fn add(&mut self, answer: Answer) {
        if let Some(known) = self.places.get(&answer.key).and_then(|at| self.answers.get_mut(*at)) {
            known.tokens = known.tokens.most(answer.tokens);
            known.asked += answer.asked;
            return;
        }
        self.places.insert(answer.key, self.answers.len());
        self.answers.push(answer);
    }

    pub fn answers(&self) -> &[Answer] {
        &self.answers
    }
}

pub fn key(parts: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

/// The same text again takes no more room.
pub fn shared(last: &mut Option<Arc<str>>, text: &str) -> Arc<str> {
    match last {
        Some(it) if **it == *text => it.clone(),
        _ => last.insert(text.into()).clone(),
    }
}

/// Milliseconds since 1970 of a time like `2026-12-20T18:30:05.120Z`, which is how the programs write it.
pub fn time(text: &str) -> Option<Time> {
    let (date, rest) = text.strip_suffix('Z')?.split_once('T')?;
    let mut date = date.splitn(3, '-').map(str::parse::<u64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let (clock, part) = rest.split_once('.').unwrap_or((rest, "0"));
    let mut clock = clock.splitn(3, ':').map(str::parse::<u64>);
    let (hour, minute, second) = (clock.next()?.ok()?, clock.next()?.ok()?, clock.next()?.ok()?);
    let part: u64 = format!("{:0<3}", part.get(..part.len().min(3))?).parse().ok()?;
    let sane = (1970..10_000).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day);
    if !sane || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // Years begin in March, so that the day that is there only sometimes is the last one.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day - 1;
    let seconds = (days - 719_468) * 86_400 + hour * 3600 + minute * 60 + second;
    Some(seconds * 1000 + part)
}

/// How much before the place where reading goes on has to be unchanged.
const GUARD: usize = 64;

/// What the names of files end in that were packed with Zstandard, as Codex does with old ones.
pub const PACKED: &str = "zst";

/// A file that was read, and what is needed to read on when it grows.
pub struct Conversation {
    reader: Box<dyn Reader>,
    found: Found,
    /// Behind the last whole line.
    end: u64,
    guard: Vec<u8>,
}

impl Conversation {
    pub fn new(reader: Box<dyn Reader>) -> Self {
        Self { reader, found: Found::default(), end: 0, guard: Vec::new() }
    }

    pub fn answers(&self) -> &[Answer] {
        self.found.answers()
    }

    /// Reads what was added since. `false` if the file is not a longer version of what was read before.
    pub fn read_on(&mut self, path: &Path) -> io::Result<bool> {
        if path.extension().is_some_and(|it| it == PACKED) {
            return self.read_packed(path);
        }
        let mut file = File::open(path)?;
        let mut before = vec![0; self.guard.len()];
        file.seek(SeekFrom::Start(self.end - self.guard.len() as u64))?;
        if file.read_exact(&mut before).is_err() || before != self.guard {
            return Ok(false);
        }
        let mut file = BufReader::with_capacity(256 * 1024, file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let length = file.read_until(b'\n', &mut line)?;
            // What is still being written is read next time.
            if line.last() != Some(&b'\n') {
                break;
            }
            self.end += length as u64;
            self.guard.extend_from_slice(&line[line.len().saturating_sub(GUARD)..]);
            self.guard.drain(..self.guard.len().saturating_sub(GUARD));
            self.take(&line);
        }
        Ok(true)
    }

    /// Nobody knows where a packed file goes on, so it is read as a whole, each time from the beginning.
    fn read_packed(&mut self, path: &Path) -> io::Result<bool> {
        if self.end > 0 {
            return Ok(false);
        }
        // Fails at the end of one that is still being written.
        let mut file = BufReader::with_capacity(256 * 1024, zstd::Decoder::new(File::open(path)?)?);
        let mut line = Vec::new();
        while file.read_until(b'\n', &mut line)? > 0 {
            self.end += line.len() as u64;
            self.take(&line);
            line.clear();
        }
        Ok(true)
    }

    fn take(&mut self, line: &[u8]) {
        let Ok(text) = std::str::from_utf8(line) else { return };
        if self.reader.marks().iter().any(|it| text.contains(it)) {
            self.reader.read(text, &mut self.found);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn times_are_read_as_the_programs_write_them() {
        assert_eq!(time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(time("2000-02-29T00:00:00.000Z"), Some(951_782_400_000));
        assert_eq!(time("2026-12-20T18:30:05.12Z"), Some(1_797_791_405_120));
        for wrong in ["", "2026-12-20", "2026-13-20T00:00:00Z", "2026-12-20T18:30:05+01:00", "x-y-zT1:2:3Z"] {
            assert_eq!(time(wrong), None, "{wrong}");
        }
    }

    /// Every line is the key of an answer.
    struct Keys;

    impl Reader for Keys {
        fn marks(&self) -> &'static [&'static str] {
            &["k"]
        }

        fn read(&mut self, line: &str, found: &mut Found) {
            found.add(Answer {
                key: key(line.trim()),
                session: "s".into(),
                at: 0,
                model: "m".into(),
                effort: None,
                folder: None,
                tokens: Tokens { output: 1, ..Tokens::default() },
                speed: Speed::Standard,
                cost: None,
                asked: 1,
            });
        }
    }

    #[test]
    fn a_growing_file_is_read_on_and_a_rewritten_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.jsonl");
        std::fs::write(&path, "k1\nnothing\nk2\nk1\nk3").unwrap();
        let mut conversation = Conversation::new(Box::new(Keys));
        assert!(conversation.read_on(&path).unwrap());
        // The same answer counts once, and one that is being written not yet.
        assert_eq!(conversation.answers().len(), 2);
        let mut file = File::options().append(true).open(&path).unwrap();
        file.write_all(b"0\nk4\n").unwrap();
        for _ in 0..2 {
            assert!(conversation.read_on(&path).unwrap());
            assert_eq!(conversation.answers().len(), 4);
        }
        std::fs::write(&path, "k9\nanother conversation that is longer than before\n").unwrap();
        assert!(!conversation.read_on(&path).unwrap());
        std::fs::write(&path, "").unwrap();
        assert!(!conversation.read_on(&path).unwrap());
    }

    #[test]
    fn a_packed_file_is_read_as_a_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("one.jsonl.zst");
        // Several packages in one file, as after something was added.
        let packed = ["k1\nnothing\n", "k2\nk1\nk3"].map(|it| zstd::encode_all(it.as_bytes(), 0).unwrap());
        std::fs::write(&path, packed.concat()).unwrap();
        let mut conversation = Conversation::new(Box::new(Keys));
        assert!(conversation.read_on(&path).unwrap());
        assert_eq!(conversation.answers().len(), 3, "nothing is written to it any more");
        assert!(!conversation.read_on(&path).unwrap(), "it has to begin anew");
        // One that is still being written, and one that is something else.
        let whole = packed.concat();
        for wrong in [&whole[..whole.len() - 3], b"k1\n"] {
            std::fs::write(&path, wrong).unwrap();
            assert!(Conversation::new(Box::new(Keys)).read_on(&path).is_err());
        }
    }
}
