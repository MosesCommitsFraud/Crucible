//! What the agents used outside Crucible. It is read from their own records, and only from those the user
//! allowed. Nothing of it leaves this computer, and what was said is not looked at.
//!
//! The programs remove their old records after a while, so each answer that was read is kept here as well: its
//! tokens, model, effort, folder and time.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::Metadata;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use crucible_agent::history::{Answer, Conversation, History, PACKED, Speed, Tokens, key};
use crucible_client::Profile;
use crucible_proto::{Account, Elsewhere, Failure, FailureKind, KindCosts, Prices, Records, Time, Use};
use serde::{Deserialize, Serialize};

use crate::prices::{self, Named};

const FILE: &str = "elsewhere.json";
/// The answers that were read, one a line. A later line of the same answer is its newer state.
const KEPT: &str = "elsewhere-answers.jsonl";
const HOUR: Time = 3_600_000;
/// More than a year back is not shown anywhere.
const KEEP: Time = 400 * 24 * HOUR;
/// More would only wait for the disk, and the agents want to work meanwhile.
const READERS: usize = 4;

/// An account with the records of its program.
pub struct Source {
    pub account: String,
    /// What is known of it, for the names of its models.
    pub about: Account,
    pub history: History,
}

/// A conversation, and how its file looked when it was read.
struct Known {
    account: String,
    size: u64,
    changed: Option<SystemTime>,
    conversation: Conversation,
}

struct Job<'a> {
    source: &'a Source,
    path: PathBuf,
    size: u64,
    changed: Option<SystemTime>,
    before: Option<Conversation>,
}

/// Which accounts the user decided about, and what was read so far.
pub struct Reading {
    file: PathBuf,
    allowed: BTreeMap<String, bool>,
    known: HashMap<PathBuf, Known>,
    /// Every answer that was read, also of records that are gone since, by account, answer and conversation.
    kept: HashMap<(String, u64, Arc<str>), Answer>,
}

/// An answer as it is kept, without anything that was said.
#[derive(Serialize, Deserialize)]
struct Line {
    account: String,
    key: u64,
    session: String,
    at: Time,
    model: String,
    #[serde(default)]
    effort: Option<String>,
    #[serde(default)]
    folder: Option<String>,
    #[serde(default)]
    input: u64,
    #[serde(default)]
    output: u64,
    #[serde(default)]
    thinking: u64,
    #[serde(default)]
    cache_read: u64,
    #[serde(default)]
    cache_write: u64,
    #[serde(default)]
    cache_long: u64,
    #[serde(default)]
    fast: bool,
    /// Even faster than that, in which case `fast` is set as well.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ultrafast: bool,
    #[serde(default)]
    cost: Option<f64>,
    #[serde(default)]
    asked: u32,
}

impl Line {
    fn of(account: &str, it: &Answer) -> Self {
        Self {
            account: account.to_owned(),
            key: it.key,
            session: it.session.to_string(),
            at: it.at,
            model: it.model.to_string(),
            effort: it.effort.as_deref().map(str::to_owned),
            folder: it.folder.as_deref().map(str::to_owned),
            input: it.tokens.input,
            output: it.tokens.output,
            thinking: it.tokens.thinking,
            cache_read: it.tokens.cache_read,
            cache_write: it.tokens.cache_write,
            cache_long: it.tokens.cache_long,
            fast: it.speed != Speed::Standard,
            ultrafast: it.speed == Speed::Ultrafast,
            cost: it.cost,
            asked: it.asked,
        }
    }

    fn answer(self) -> (String, Answer) {
        let tokens = Tokens {
            input: self.input,
            output: self.output,
            thinking: self.thinking,
            cache_read: self.cache_read,
            cache_write: self.cache_write,
            cache_long: self.cache_long,
        };
        let answer = Answer {
            key: self.key,
            session: self.session.into(),
            at: self.at,
            model: self.model.into(),
            effort: self.effort.map(Into::into),
            folder: self.folder.map(Into::into),
            tokens,
            speed: match (self.fast, self.ultrafast) {
                (_, true) => Speed::Ultrafast,
                (true, _) => Speed::Fast,
                _ => Speed::Standard,
            },
            cost: self.cost,
            asked: self.asked,
        };
        (self.account, answer)
    }
}

pub type Shared = Arc<Mutex<Reading>>;

impl Reading {
    pub fn open(profile: &Profile, now: Time) -> Result<Self> {
        let file = profile.data().join(FILE);
        let allowed: BTreeMap<String, bool> = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("elsewhere.json cannot be read")?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(error).context("elsewhere.json cannot be read"),
        };
        let mut reading = Self { file, allowed, known: HashMap::new(), kept: HashMap::new() };
        let said = match std::fs::read_to_string(reading.kept_file()) {
            Ok(said) => said,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error).context("elsewhere-answers.jsonl cannot be read"),
        };
        let mut lines = 0;
        // A line that was cut off when the computer stopped says nothing.
        for line in said.lines().filter_map(|it| serde_json::from_str::<Line>(it).ok()) {
            lines += 1;
            let (account, answer) = line.answer();
            if answer.at + KEEP >= now && reading.allowed.get(&account) == Some(&true) {
                reading.kept.insert((account, answer.key, answer.session.clone()), answer);
            }
        }
        // Without what is old, forbidden or repeated.
        if lines > reading.kept.len() {
            reading.write_kept();
        }
        Ok(reading)
    }

    fn kept_file(&self) -> PathBuf {
        self.file.with_file_name(KEPT)
    }

    /// Writes all that is kept anew. It is only kept for longer, so a failure loses nothing that is shown now.
    fn write_kept(&self) {
        let mut text = String::new();
        for ((account, ..), answer) in &self.kept {
            if let Ok(line) = serde_json::to_string(&Line::of(account, answer)) {
                text.push_str(&line);
                text.push('\n');
            }
        }
        let fresh = self.kept_file().with_extension("jsonl.new");
        let written = std::fs::write(&fresh, text).and_then(|()| std::fs::rename(&fresh, self.kept_file()));
        if let Err(error) = written {
            log::warn!("the answers read elsewhere could not be kept: {error}");
        }
    }

    /// Keeps what is new or has grown since it was last read.
    fn keep(&mut self) {
        let mut text = String::new();
        for known in self.known.values() {
            for answer in known.conversation.answers() {
                let place = (known.account.clone(), answer.key, answer.session.clone());
                if self.kept.get(&place) == Some(answer) {
                    continue;
                }
                if let Ok(line) = serde_json::to_string(&Line::of(&known.account, answer)) {
                    text.push_str(&line);
                    text.push('\n');
                }
                self.kept.insert(place, answer.clone());
            }
        }
        if text.is_empty() {
            return;
        }
        let file = std::fs::OpenOptions::new().create(true).append(true).open(self.kept_file());
        if let Err(error) = file.and_then(|mut file| file.write_all(text.as_bytes())) {
            log::warn!("the answers read elsewhere could not be kept: {error}");
        }
    }

    /// What was read of an account is forgotten with the permission.
    pub fn allow(&mut self, account: &str, allowed: bool) -> Result<(), Failure> {
        let mut next = self.allowed.clone();
        next.insert(account.to_owned(), allowed);
        let fresh = self.file.with_extension("json.new");
        serde_json::to_vec_pretty(&next)
            .map_err(std::io::Error::from)
            .and_then(|text| std::fs::write(&fresh, text))
            .and_then(|()| std::fs::rename(&fresh, &self.file))
            .map_err(|error| {
                Failure::new(FailureKind::Internal, format!("could not keep the choice: {error}"))
            })?;
        self.allowed = next;
        if !allowed {
            self.known.retain(|_, it| it.account != account);
            let before = self.kept.len();
            self.kept.retain(|place, _| place.0 != account);
            if self.kept.len() < before {
                self.write_kept();
            }
        }
        Ok(())
    }

    /// Everything since then, without the conversations that Crucible had itself.
    pub fn spent(
        &mut self,
        sources: &[Source],
        own: &HashMap<String, Time>,
        prices: &Prices,
        since: Time,
    ) -> Elsewhere {
        let records = sources.iter().map(|it| Records {
            account: it.account.clone(),
            folders: it.history.folders.iter().map(|it| it.to_string_lossy().into()).collect(),
            allowed: self.allowed.get(&it.account).copied(),
        });
        let records = records.collect();
        let allowed: Vec<_> =
            sources.iter().filter(|it| self.allowed.get(&it.account) == Some(&true)).collect();
        self.read(&allowed, since);
        self.keep();
        Elsewhere { records, uses: self.sum(&allowed, own, prices, since) }
    }

    /// Looks for files that are new or have grown, and reads what was added.
    fn read(&mut self, sources: &[&Source], since: Time) {
        let since = UNIX_EPOCH + Duration::from_millis(since);
        let mut found = HashSet::new();
        let mut jobs = Vec::new();
        for source in sources {
            let mut files = Vec::new();
            source.history.folders.iter().for_each(|it| conversations(it, true, &mut files));
            for (path, about) in files {
                let (size, changed) = (about.len(), about.modified().ok());
                if changed.is_some_and(|it| it < since) || !found.insert(path.clone()) {
                    continue;
                }
                if self.known.get(&path).is_some_and(|it| it.size == size && it.changed == changed) {
                    continue;
                }
                let before = self.known.remove(&path).map(|it| it.conversation);
                jobs.push(Mutex::new(Some(Job { source, path, size, changed, before })));
            }
        }
        self.known.retain(|it, _| found.contains(it));
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                let Some(job) = job.lock().unwrap_or_else(PoisonError::into_inner).take() else { continue };
                let Job { source, path, size, changed, before } = job;
                match read(&path, source, before) {
                    Ok(conversation) => {
                        let account = source.account.clone();
                        done.push((path, Known { account, size, changed, conversation }));
                    }
                    // Its program may have removed it meanwhile.
                    Err(error) => log::debug!("a conversation could not be read: {error}"),
                }
            }
            done
        };
        std::thread::scope(|scope| {
            let readers: Vec<_> = (0..READERS.min(jobs.len())).map(|_| scope.spawn(work)).collect();
            for reader in readers {
                self.known.extend(reader.join().unwrap_or_default());
            }
        });
    }

    fn sum(
        &self,
        sources: &[&Source],
        own: &HashMap<String, Time>,
        prices: &Prices,
        since: Time,
    ) -> Vec<Use> {
        let mut answers: Vec<(&Source, &Answer)> = Vec::new();
        for source in sources {
            let kept = self.kept.iter().filter(|(place, _)| place.0 == source.account);
            let said = kept.map(|(_, it)| it).filter(|it| it.at >= since);
            answers.extend(said.map(|it| (*source, it)));
        }
        // A conversation that goes on from another one repeats it. What Crucible had comes first, so that a copy
        // of it does not count either. A copy says the same time, so the name decides, always in the same way.
        // One that was brought in began elsewhere.
        let ours = |it: &Answer| own.get(&*it.session).is_some_and(|from| it.at >= *from);
        let place = |it: &Answer| (!ours(it), it.at);
        answers.sort_by(|(_, a), (_, b)| place(a).cmp(&place(b)).then_with(|| a.session.cmp(&b.session)));
        let mut seen = HashSet::new();
        let mut uses: BTreeMap<_, Use> = BTreeMap::new();
        for (source, answer) in answers {
            if !seen.insert((&source.account, answer.key)) || ours(answer) {
                continue;
            }
            let named = Named::of(Some(&source.about), &answer.model);
            let model = named.counts_as(prices).unwrap_or(&answer.model);
            let place = (answer.at / HOUR, &source.account, model, &answer.effort, &answer.folder);
            let sum = uses.entry(place).or_insert_with(|| Use {
                account: source.account.clone(),
                model: model.to_owned(),
                effort: answer.effort.as_deref().map(str::to_owned),
                folder: answer.folder.as_deref().map(str::to_owned),
                cost: Some(0.0),
                kinds: Some(KindCosts::default()),
                ..Use::default()
            });
            sum.at = answer.at;
            sum.turns += answer.asked;
            sum.input += answer.tokens.input;
            sum.output += answer.tokens.output;
            sum.thinking += answer.tokens.thinking;
            sum.cache_read += answer.tokens.cache_read;
            sum.cache_write += answer.tokens.cache_write;
            let cost = prices::answer(prices, &source.history, &named, answer);
            if let Some(speeds) = cost.speeds {
                *sum.speeds.get_or_insert_default() += speeds;
            }
            sum.cost = sum.cost.zip(cost.all).map(|(one, other)| one + other);
            sum.kinds = sum.kinds.zip(cost.kinds).map(|(one, other)| KindCosts {
                input: one.input + other.input,
                output: one.output + other.output,
                cache_read: one.cache_read + other.cache_read,
                cache_write: one.cache_write + other.cache_write,
                saved: one.saved + other.saved,
            });
            let session = key(&answer.session);
            if !sum.sessions.contains(&session) {
                sum.sessions.push(session);
            }
        }
        uses.into_values().collect()
    }
}

fn read(path: &Path, source: &Source, before: Option<Conversation>) -> std::io::Result<Conversation> {
    if let Some(mut before) = before
        && before.read_on(path)?
    {
        return Ok(before);
    }
    let mut conversation = Conversation::new((source.history.reader)());
    conversation.read_on(path)?;
    Ok(conversation)
}

fn lines(path: &Path, packed: bool) -> bool {
    let ends = |path: &Path, with: &str| path.extension().is_some_and(|it| it == with);
    ends(path, "jsonl")
        || packed && ends(path, PACKED) && path.file_stem().is_some_and(|it| ends(it.as_ref(), "jsonl"))
}

/// All files of lines below a folder, `packed` ones as well. One that is not there has none.
pub fn conversations(folder: &Path, packed: bool, found: &mut Vec<(PathBuf, Metadata)>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        // Does not follow links, so it comes to an end.
        let (path, Ok(about)) = (entry.path(), entry.metadata()) else { continue };
        if about.is_dir() {
            conversations(&path, packed, found);
        } else if about.is_file() && lines(&path, packed) {
            found.push((path, about));
        }
    }
}

#[cfg(test)]
mod tests {
    use crucible_agent::history::{Found, Reader, Tokens, key};

    use super::*;

    /// Each line is a conversation, an answer, its time and its model.
    struct Lines;

    impl Reader for Lines {
        fn marks(&self) -> &'static [&'static str] {
            &[" "]
        }

        fn read(&mut self, line: &str, found: &mut Found) {
            let parts: Vec<_> = line.split_whitespace().collect();
            found.add(Answer {
                key: key(parts[1]),
                session: parts[0].into(),
                at: parts[2].parse().unwrap(),
                model: parts[3].into(),
                effort: None,
                folder: Some("/code".into()),
                tokens: Tokens { output: 10, ..Tokens::default() },
                speed: Speed::Standard,
                cost: None,
                asked: 1,
            });
        }
    }

    #[test]
    fn only_what_is_allowed_is_read_and_everything_counts_once() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path().join("data"));
        std::fs::create_dir_all(profile.data()).unwrap();
        let folder = dir.path().join("records");
        std::fs::create_dir_all(folder.join("deep")).unwrap();
        let hour = |it: u64| it * HOUR;
        let first = format!("s a {} m\ns b {} m\ns c {} m\ns old 5 m\n", hour(50), hour(50) + 9, hour(52));
        std::fs::write(folder.join("one.jsonl"), &first).unwrap();
        // It went on from the first and from one of Crucible's.
        let copies = format!("t a {} m\nt mine {} m\nt d {} free\n", hour(50), hour(51), hour(52));
        std::fs::write(folder.join("deep/two.jsonl"), copies).unwrap();
        std::fs::write(folder.join("three.jsonl"), format!("own mine {} m\n", hour(51))).unwrap();
        std::fs::write(folder.join("notes.txt"), "s z 1 m\n").unwrap();

        let history = History {
            folders: vec![folder.clone(), dir.path().join("gone")],
            reader: || Box::new(Lines),
            price: Arc::new(|it| (&*it.model == "m").then_some(0.5)),
            teller: None,
        };
        let sources = [Source { account: "one".into(), about: Account::default(), history }];
        let own = HashMap::from([("own".to_owned(), 0)]);
        let mut reading = Reading::open(&profile, hour(60)).unwrap();
        let spent = reading.spent(&sources, &own, &Prices::default(), hour(1));
        assert_eq!((spent.records[0].allowed, spent.uses.len(), reading.known.len()), (None, 0, 0));

        let said = |it: &Elsewhere| -> Vec<(Time, u32, u64, Option<f64>)> {
            it.uses.iter().map(|it| (it.at, it.turns, it.output, it.cost)).collect()
        };
        reading.allow("one", true).unwrap();
        let both = [(hour(50) + 9, 2, 20, Some(1.0)), (hour(52), 1, 10, None), (hour(52), 1, 10, Some(0.5))];
        let spent = reading.spent(&sources, &own, &Prices::default(), hour(1));
        assert_eq!(said(&spent), both);
        // Both of the first hour were in the same conversation, and one of the second in another.
        let sessions: Vec<_> = spent.uses.iter().map(|it| it.sessions.clone()).collect();
        assert_eq!(
            (sessions[0].len(), sessions[2] == sessions[0], sessions[1] == sessions[0]),
            (1, true, false)
        );

        // One grows, and one is gone but still counts. All of it and the choice are still known after a restart,
        // also once the records are gone.
        std::fs::write(folder.join("one.jsonl"), format!("{first}s e {} m\n", hour(53))).unwrap();
        std::fs::remove_file(folder.join("deep/two.jsonl")).unwrap();
        let later = [(hour(52), 1, 10, None), (hour(52), 1, 10, Some(0.5)), (hour(53), 1, 10, Some(0.5))];
        assert_eq!(said(&reading.spent(&sources, &own, &Prices::default(), hour(52))), later);
        let mut reading = Reading::open(&profile, hour(60)).unwrap();
        assert_eq!(said(&reading.spent(&sources, &own, &Prices::default(), hour(52))), later);
        std::fs::remove_dir_all(&folder).unwrap();
        let mut reading = Reading::open(&profile, hour(60)).unwrap();
        assert_eq!(said(&reading.spent(&sources, &own, &Prices::default(), hour(52))), later);
        // What was said is not kept.
        let kept = std::fs::read_to_string(profile.data().join(KEPT)).unwrap();
        assert!(kept.lines().count() >= 5 && !kept.contains("one.jsonl"), "{kept}");

        // One that was packed meanwhile is the same.
        std::fs::create_dir_all(&folder).unwrap();
        let packed =
            zstd::encode_all(format!("{first}s e {} m\ns f {} m\n", hour(53), hour(54)).as_bytes(), 0);
        std::fs::write(folder.join("one.jsonl.zst"), packed.unwrap()).unwrap();
        std::fs::write(folder.join("other.zst"), "s z 1 m\n").unwrap();
        let more = [&later[..], &[(hour(54), 1, 10, Some(0.5))]].concat();
        assert_eq!(said(&reading.spent(&sources, &own, &Prices::default(), hour(52))), more);
        std::fs::remove_dir_all(&folder).unwrap();

        // Long ago is forgotten.
        let mut reading = Reading::open(&profile, hour(53) + KEEP + 1).unwrap();
        assert_eq!(reading.spent(&sources, &own, &Prices::default(), 0).uses.len(), 0);
        let mut reading = Reading::open(&profile, hour(60)).unwrap();
        assert_eq!(said(&reading.spent(&sources, &own, &Prices::default(), hour(52))), []);

        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("one.jsonl"), &first).unwrap();
        reading.spent(&sources, &own, &Prices::default(), hour(1));
        reading.allow("one", false).unwrap();
        assert_eq!(
            (reading.spent(&sources, &own, &Prices::default(), 0).uses.len(), reading.known.len()),
            (0, 0)
        );
        let mut reading = Reading::open(&profile, hour(60)).unwrap();
        reading.allow("one", true).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(reading.spent(&sources, &own, &Prices::default(), 0).uses.len(), 0);
    }
}
