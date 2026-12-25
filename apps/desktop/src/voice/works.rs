//! What a dictation needs from this computer and from the network. Whatever takes time does so on a thread of its own.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crucible_voice::catalog;
use crucible_voice::client::{Client, Event, Files};
use crucible_voice::microphone::{self, Recording};
use crucible_voice::store::{Error, Fetch, Progress, Reply, Store};
use rune_update::transport::{HttpRequest, Transport, UreqTransport};

use super::{Failure, Hitch, Reach, Say, Seen, Step, Works};

/// How long one connection may take. The download goes on with the next one where it was.
const CONNECTION: Duration = Duration::from_secs(120);

pub struct Real {
    store: Store,
    fetch: Arc<dyn Fetch>,
    say: Say,
    client: Mutex<Option<Client>>,
    recording: Mutex<Option<Recording>>,
    /// Ends the download that runs.
    cancel: Mutex<Arc<AtomicBool>>,
}

impl Real {
    /// `None` where there is no engine for this computer.
    pub fn new(data: &Path, say: Say) -> Option<Self> {
        let store = Store::new(data.join("voice"), catalog::here()?);
        Some(Self::with(store, Arc::new(Network(UreqTransport::new())), say))
    }

    fn with(store: Store, fetch: Arc<dyn Fetch>, say: Say) -> Self {
        Self {
            store,
            fetch,
            say,
            client: Mutex::default(),
            recording: Mutex::default(),
            cancel: Mutex::default(),
        }
    }

    /// Calls `with` with the engine, which is started when there is something to hear.
    fn client(&self, with: impl FnOnce(&Client)) {
        let mut client = held(&self.client);
        with(client.get_or_insert_with(|| {
            let files = Files { library: self.store.library(), model: self.store.model() };
            let say = self.say.clone();
            Client::new(files, move |event| match event {
                Event::Ready { backend } => eprintln!("voice: runs on {backend}"),
                Event::Heard { id, text } => say(id, Step::Heard(text)),
                Event::Failed { id, reason } if reason.contains(crucible_voice::NO_RUNTIME) => {
                    say(id, Step::NotHeard(Failure::Runtime));
                }
                Event::Failed { id, .. } => say(id, Step::NotHeard(Failure::Text)),
            })
        }));
    }
}

fn held<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

fn seen(store: &Store) -> Seen {
    Seen {
        microphones: microphone::names(),
        usual: microphone::system(),
        installed: store.ready(),
        bytes: store.size(),
    }
}

impl Works for Real {
    fn installed(&self) -> bool {
        self.store.ready()
    }

    fn bytes(&self) -> u64 {
        self.store.bytes()
    }

    fn download(&self, number: u64) {
        let cancel = Arc::new(AtomicBool::new(false));
        std::mem::replace(&mut *held(&self.cancel), cancel.clone()).store(true, Ordering::Relaxed);
        let (store, fetch, say) = (self.store.clone(), self.fetch.clone(), self.say.clone());
        std::thread::spawn(move || {
            let tell = |it| match it {
                Progress::Loaded { done, total } => say(number, Step::Came { done, total }),
                Progress::Checking => say(number, Step::Checking),
            };
            let mut done = store.download(&*fetch, &cancel, &tell);
            // The one that was just cancelled may still be about to end.
            for _ in 0..10 {
                if !matches!(done, Err(Error::Busy)) || cancel.load(Ordering::Relaxed) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
                done = store.download(&*fetch, &cancel, &tell);
            }
            let hitch = match done {
                Ok(()) => return say(number, Step::Installed),
                // What came so far stays, and the settings say how much that is.
                Err(Error::Cancelled) => return say(number, Step::Seen(seen(&store))),
                Err(error) => {
                    eprintln!("voice: {error}");
                    match error {
                        Error::Space { need, free } => Hitch::Space(need.saturating_sub(free)),
                        Error::Damaged(_) => Hitch::Damaged,
                        Error::Busy => Hitch::Busy,
                        Error::Disk(_) => Hitch::Disk,
                        Error::Network(_) | Error::Cancelled => Hitch::Network,
                    }
                }
            };
            say(number, Step::NotInstalled(hitch));
        });
    }

    fn cancel(&self) {
        held(&self.cancel).store(true, Ordering::Relaxed);
    }

    fn warm(&self) {
        self.client(Client::warm);
    }

    fn record(&self, number: u64, microphone: Option<String>) {
        let say = self.say.clone();
        let recording = Recording::start(microphone, move |event| {
            say(
                number,
                match event {
                    microphone::Event::Began => Step::Began,
                    microphone::Event::Level(level) => Step::Level(level),
                    microphone::Event::Done(samples) => Step::Recorded(samples),
                    microphone::Event::Failed(trouble) => Step::Silent(trouble),
                },
            );
        });
        *held(&self.recording) = Some(recording);
    }

    fn stop(&self) {
        if let Some(recording) = &*held(&self.recording) {
            recording.stop();
        }
    }

    fn discard(&self) {
        *held(&self.recording) = None;
    }

    fn hear(&self, number: u64, language: Option<&str>, samples: Arc<Vec<f32>>) {
        self.client(|client| client.hear(number, language, samples));
    }

    fn read(&self, number: u64, language: Option<&str>, from: usize) -> Option<Reach> {
        let part = held(&self.recording).as_ref()?.since(from)?;
        let reach = Reach { to: from + part.samples.len(), last: part.full };
        self.hear(number, language, Arc::new(part.samples));
        Some(reach)
    }

    fn leave(&self, number: u64) {
        self.client(|client| client.leave(number));
    }

    fn remove(&self) {
        let client = held(&self.client).take();
        let (store, say) = (self.store.clone(), self.say.clone());
        std::thread::spawn(move || {
            // Its files cannot be deleted as long as it has them open.
            if let Some(client) = client {
                client.rest();
            }
            if let Err(error) = store.remove() {
                eprintln!("voice: {error}");
            }
            say(0, Step::Seen(seen(&store)));
        });
    }

    fn look(&self) {
        let (store, say) = (self.store.clone(), self.say.clone());
        std::thread::spawn(move || say(0, Step::Seen(seen(&store))));
    }
}

/// The way updates take as well: encrypted, with the certificates and the proxy of the system.
struct Network(UreqTransport);

impl Fetch for Network {
    fn get(&self, url: &str, from: u64) -> Result<Reply, String> {
        let range = (from > 0).then(|| ("Range".to_owned(), format!("bytes={from}-")));
        let request = HttpRequest {
            url: url.to_owned(),
            headers: range.into_iter().collect(),
            timeout: Some(CONNECTION),
        };
        let answer = self.0.get(&request).map_err(|it| it.to_string())?;
        Ok(Reply { status: answer.status, body: answer.body })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    /// Into the folder that `CRUCIBLE_VOICE_TRIAL` names, where it goes on with what is there.
    #[test]
    #[ignore = "downloads 2.4 GB"]
    fn everything_comes_from_where_it_really_is() {
        let folder = std::env::var_os("CRUCIBLE_VOICE_TRIAL").expect("a folder of its own");
        let (send, steps) = mpsc::channel();
        let say = move |number, step| drop(send.send((number, step)));
        let real =
            Real::new(Path::new(&folder), Arc::new(say)).expect("there is an engine for this computer");
        real.download(1);
        let mut told = 0;
        for (_, step) in steps {
            match step {
                Step::Came { done, total } if done * 10 / total > told => {
                    told = done * 10 / total;
                    eprintln!("{} %", told * 10);
                }
                Step::NotInstalled(hitch) => panic!("{hitch:?}"),
                Step::Installed => break,
                _ => {}
            }
        }
        assert!(real.installed());
    }
}
