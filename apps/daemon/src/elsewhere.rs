//! What the agents used outside Crucible. It is read from their own records, and only from those the user
//! allowed. Nothing of it leaves this computer, and what was said is not looked at.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use crucible_agent::history::{Answer, Conversation, History};
use crucible_client::Profile;
use crucible_proto::{Elsewhere, Failure, FailureKind, Records, Time, Use};

const FILE: &str = "elsewhere.json";
const HOUR: Time = 3_600_000;
/// More would only wait for the disk, and the agents want to work meanwhile.
const READERS: usize = 4;

/// An account with the records of its program.
pub struct Source {
    pub account: String,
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
}

pub type Shared = Arc<Mutex<Reading>>;

impl Reading {
    pub fn open(profile: &Profile) -> Result<Self> {
        let file = profile.data().join(FILE);
        let allowed = match std::fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes).context("elsewhere.json cannot be read")?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(error).context("elsewhere.json cannot be read"),
        };
        Ok(Self { file, allowed, known: HashMap::new() })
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
        }
        Ok(())
    }

    /// Everything since then, without the conversations that Crucible had itself.
    pub fn spent(&mut self, sources: &[Source], own: &HashSet<String>, since: Time) -> Elsewhere {
        let records = sources.iter().map(|it| Records {
            account: it.account.clone(),
            folders: it.history.folders.iter().map(|it| it.to_string_lossy().into()).collect(),
            allowed: self.allowed.get(&it.account).copied(),
        });
        let records = records.collect();
        let allowed: Vec<_> =
            sources.iter().filter(|it| self.allowed.get(&it.account) == Some(&true)).collect();
        self.read(&allowed, since);
        Elsewhere { records, uses: self.sum(&allowed, own, since) }
    }

    /// Looks for files that are new or have grown, and reads what was added.
    fn read(&mut self, sources: &[&Source], since: Time) {
        let since = UNIX_EPOCH + Duration::from_millis(since);
        let mut found = HashSet::new();
        let mut jobs = Vec::new();
        for source in sources {
            let mut files = Vec::new();
            source.history.folders.iter().for_each(|it| conversations(it, &mut files));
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

    fn sum(&self, sources: &[&Source], own: &HashSet<String>, since: Time) -> Vec<Use> {
        let mut answers: Vec<(&Source, &Answer)> = Vec::new();
        for source in sources {
            let read = self.known.values().filter(|it| it.account == source.account);
            let said = read.flat_map(|it| it.conversation.answers()).filter(|it| it.at >= since);
            answers.extend(said.map(|it| (*source, it)));
        }
        // A conversation that goes on from another one repeats it. What Crucible had comes first, so that a copy
        // of it does not count either.
        answers.sort_by_key(|(_, it)| (!own.contains(&*it.session), it.at));
        let mut seen = HashSet::new();
        let mut uses: BTreeMap<_, Use> = BTreeMap::new();
        for (source, answer) in answers {
            if !seen.insert((&source.account, answer.key)) || own.contains(&*answer.session) {
                continue;
            }
            let place = (answer.at / HOUR, &source.account, &answer.model, &answer.effort, &answer.folder);
            let sum = uses.entry(place).or_insert_with(|| Use {
                account: source.account.clone(),
                model: answer.model.to_string(),
                effort: answer.effort.as_deref().map(str::to_owned),
                folder: answer.folder.as_deref().map(str::to_owned),
                cost: Some(0.0),
                ..Use::default()
            });
            sum.at = answer.at;
            sum.turns += answer.asked;
            sum.input += answer.tokens.input;
            sum.output += answer.tokens.output;
            sum.cache_read += answer.tokens.cache_read;
            sum.cache_write += answer.tokens.cache_write;
            sum.cost = sum.cost.zip((source.history.price)(answer)).map(|(one, other)| one + other);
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

/// All files of lines below a folder. One that is not there has none.
fn conversations(folder: &Path, found: &mut Vec<(PathBuf, Metadata)>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        // Does not follow links, so it comes to an end.
        let (path, Ok(about)) = (entry.path(), entry.metadata()) else { continue };
        if about.is_dir() {
            conversations(&path, found);
        } else if about.is_file() && path.extension().is_some_and(|it| it == "jsonl") {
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
                fast: false,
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
            price: |it| (&*it.model == "m").then_some(0.5),
        };
        let sources = [Source { account: "one".into(), history }];
        let own = HashSet::from(["own".to_owned()]);
        let mut reading = Reading::open(&profile).unwrap();
        let spent = reading.spent(&sources, &own, hour(1));
        assert_eq!((spent.records[0].allowed, spent.uses.len(), reading.known.len()), (None, 0, 0));

        let said = |it: &Elsewhere| -> Vec<(Time, u32, u64, Option<f64>)> {
            it.uses.iter().map(|it| (it.at, it.turns, it.output, it.cost)).collect()
        };
        reading.allow("one", true).unwrap();
        let both = [(hour(50) + 9, 2, 20, Some(1.0)), (hour(52), 1, 10, None), (hour(52), 1, 10, Some(0.5))];
        assert_eq!(said(&reading.spent(&sources, &own, hour(1))), both);

        // One grows, one is gone, and the choice is still known after a restart.
        std::fs::write(folder.join("one.jsonl"), format!("{first}s e {} m\n", hour(53))).unwrap();
        std::fs::remove_file(folder.join("deep/two.jsonl")).unwrap();
        let later = [(hour(52), 1, 10, Some(0.5)), (hour(53), 1, 10, Some(0.5))];
        assert_eq!(said(&reading.spent(&sources, &own, hour(52))), later);
        let mut reading = Reading::open(&profile).unwrap();
        assert_eq!(said(&reading.spent(&sources, &own, hour(52))), later);
        reading.allow("one", false).unwrap();
        assert_eq!((reading.spent(&sources, &own, 0).uses.len(), reading.known.len()), (0, 0));
    }
}
