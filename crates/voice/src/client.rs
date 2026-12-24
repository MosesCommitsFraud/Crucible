//! The window's side of the engine: starts its process when there is something to hear, tries again without the
//! graphics card when it fails, and lets go of it once it was not used for a while.

use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::worker::{ARGUMENT, Answer, Request, write_samples};

/// After this long without a recording the process goes, and with it the memory of the model.
const IDLE: Duration = Duration::from_secs(5 * 60);
/// A driver that takes longer has hung itself up.
const LOADING: Duration = Duration::from_secs(180);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Which part of the computer it runs on, such as `vulkan` or `cpu`.
    Ready {
        backend: String,
    },
    Heard {
        id: u64,
        text: String,
    },
    /// Also not without the graphics card.
    Failed {
        id: u64,
        reason: String,
    },
}

/// Where the engine and its model are.
#[derive(Clone, Debug)]
pub struct Files {
    pub library: PathBuf,
    pub model: PathBuf,
}

/// The engine as the window sees it. Its process ends when this goes.
pub struct Client {
    send: Sender<Message>,
}

enum Message {
    Warm,
    Hear {
        id: u64,
        language: Option<String>,
        samples: Arc<Vec<f32>>,
    },
    Leave {
        id: u64,
    },
    /// Lets go of the process, and says when it is gone.
    Rest(Sender<()>),
    Close,
    /// From the process with this number.
    Answer(u64, Answer),
    Gone(u64, String),
}

impl Client {
    /// `tell` is called on a thread of its own.
    pub fn new(files: Files, tell: impl Fn(Event) + Send + 'static) -> Self {
        Self::with(files, Box::new(start), IDLE, Box::new(tell))
    }

    fn with(files: Files, start: Box<Start>, idle: Duration, tell: Box<dyn Fn(Event) + Send>) -> Self {
        let (send, messages) = mpsc::channel();
        let own = send.clone();
        std::thread::spawn(move || {
            Hand { files, start, idle, tell, own, process: None, last: 0, cpu: false, pending: None }
                .run(&messages);
        });
        Self { send }
    }

    /// Loads the model already, as something will soon be heard.
    pub fn warm(&self) {
        let _ = self.send.send(Message::Warm);
    }

    /// Answers with [`Event::Heard`] or [`Event::Failed`]. A recording before it is left. Ids go up.
    pub fn hear(&self, id: u64, language: Option<&str>, samples: Arc<Vec<f32>>) {
        let _ = self.send.send(Message::Hear { id, language: language.map(str::to_owned), samples });
    }

    /// Nobody waits for that text any more.
    pub fn leave(&self, id: u64) {
        let _ = self.send.send(Message::Leave { id });
    }

    /// Waits until the process is gone, so that its files can be deleted.
    pub fn rest(&self) {
        let (send, gone) = mpsc::channel();
        if self.send.send(Message::Rest(send)).is_ok() {
            let _ = gone.recv();
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.send.send(Message::Close);
    }
}

/// A process that was started, or what a test takes for one.
struct Link {
    requests: Box<dyn Write + Send>,
    answers: Box<dyn Read + Send>,
    /// Ends it and waits for that.
    end: Box<dyn FnMut() + Send>,
    /// The last it said before it broke down.
    last_words: Arc<Mutex<VecDeque<String>>>,
}

type Start = dyn Fn() -> io::Result<Link> + Send;

struct Process {
    number: u64,
    link: Link,
    since: Instant,
    backend: Option<String>,
    /// The recording it has got.
    hears: Option<u64>,
}

impl Drop for Process {
    fn drop(&mut self) {
        (self.link.end)();
    }
}

struct Pending {
    id: u64,
    language: Option<String>,
    samples: Arc<Vec<f32>>,
}

struct Hand {
    files: Files,
    start: Box<Start>,
    idle: Duration,
    tell: Box<dyn Fn(Event) + Send>,
    own: Sender<Message>,
    process: Option<Process>,
    last: u64,
    /// The graphics card has failed. Forgotten when the process rests.
    cpu: bool,
    pending: Option<Pending>,
}

impl Hand {
    fn run(mut self, messages: &Receiver<Message>) {
        loop {
            let loading = self.process.as_ref().filter(|it| it.backend.is_none()).map(|it| it.since);
            let message = match (&self.process, loading) {
                (None, _) => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
                (_, Some(since)) => messages.recv_timeout(LOADING.saturating_sub(since.elapsed())),
                (Some(_), None) if self.pending.is_none() => messages.recv_timeout(self.idle),
                _ => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match message {
                Ok(Message::Warm) => self.need(),
                Ok(Message::Hear { id, language, samples }) => {
                    self.leave();
                    self.pending = Some(Pending { id, language, samples });
                    self.need();
                    self.hand_on();
                }
                Ok(Message::Leave { id }) if self.pending.as_ref().is_some_and(|it| it.id == id) => {
                    self.leave()
                }
                Ok(Message::Leave { .. }) => {}
                Ok(Message::Rest(gone)) => {
                    self.rest();
                    let _ = gone.send(());
                }
                Ok(Message::Answer(number, answer)) if self.is(number) => self.answer(answer),
                Ok(Message::Gone(number, reason)) if self.is(number) => self.failed(reason),
                Ok(Message::Answer(..) | Message::Gone(..)) => {}
                Err(RecvTimeoutError::Timeout) if loading.is_some() => {
                    self.failed("it does not start".into())
                }
                Err(RecvTimeoutError::Timeout) => self.rest(),
                Ok(Message::Close) | Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn is(&self, number: u64) -> bool {
        self.process.as_ref().is_some_and(|it| it.number == number)
    }

    fn rest(&mut self) {
        self.process = None;
        self.cpu = false;
    }

    /// Starts a process unless there is one.
    fn need(&mut self) {
        while self.process.is_none() {
            match self.begin() {
                Ok(process) => self.process = Some(process),
                Err(error) => {
                    self.give_up(error.to_string());
                    return;
                }
            }
        }
    }

    fn begin(&mut self) -> io::Result<Process> {
        self.last += 1;
        let number = self.last;
        let mut link = (self.start)()?;
        let Files { library, model } = self.files.clone();
        let answers = BufReader::new(std::mem::replace(&mut link.answers, Box::new(io::empty())));
        let (own, last_words) = (self.own.clone(), link.last_words.clone());
        std::thread::spawn(move || {
            for answer in answers.lines().map_while(Result::ok).filter_map(|it| Answer::read(&it)) {
                if own.send(Message::Answer(number, answer)).is_err() {
                    return;
                }
            }
            let words = last_words.lock().map(|it| it.iter().cloned().collect::<Vec<_>>().join(" "));
            let _ = own
                .send(Message::Gone(number, format!("the engine has ended. {}", words.unwrap_or_default())));
        });
        let mut process = Process { number, link, since: Instant::now(), backend: None, hears: None };
        let load = Request::Load { library, model, cpu: self.cpu, threads: crate::threads() };
        load.write(&mut *process.link.requests)?;
        Ok(process)
    }

    /// Gives the recording to a process that is ready and does not have it yet.
    fn hand_on(&mut self) {
        let (Some(process), Some(pending)) = (&mut self.process, &self.pending) else { return };
        if process.backend.is_none() || process.hears == Some(pending.id) {
            return;
        }
        process.hears = Some(pending.id);
        let out = &mut *process.link.requests;
        let hear = Request::Hear {
            id: pending.id,
            language: pending.language.clone(),
            samples: pending.samples.len(),
        };
        let written = hear.write(out).and_then(|()| write_samples(&pending.samples, out));
        if let Err(error) = written {
            self.failed(error.to_string());
        }
    }

    fn leave(&mut self) {
        let Some(pending) = self.pending.take() else { return };
        if let Some(process) = self.process.as_mut().filter(|it| it.hears == Some(pending.id)) {
            // When that does not reach it, its end is told soon.
            let _ = Request::Stop { id: pending.id }.write(&mut *process.link.requests);
        }
    }

    fn answer(&mut self, answer: Answer) {
        let waits = |this: &Self, id| this.pending.as_ref().is_some_and(|it| it.id == id);
        match answer {
            Answer::Ready { backend } => {
                if let Some(process) = &mut self.process {
                    process.backend = Some(backend.clone());
                }
                (self.tell)(Event::Ready { backend });
                self.hand_on();
            }
            Answer::NotLoaded { reason } => self.failed(reason),
            Answer::Text { id, text } if waits(self, id) => {
                self.pending = None;
                (self.tell)(Event::Heard { id, text });
            }
            Answer::Failed { id, reason } if waits(self, id) => self.failed(reason),
            Answer::Text { .. } | Answer::Failed { .. } => {}
        }
    }

    /// Begins anew without the graphics card, unless that was so already.
    fn failed(&mut self, reason: String) {
        eprintln!("voice: {reason}");
        let ended = self.process.take();
        if self.pending.is_none() && ended.as_ref().is_some_and(|it| it.backend.is_some()) {
            // Nobody waits for anything. The next recording begins anew.
            return;
        }
        let on_cpu = ended
            .as_ref()
            .and_then(|it| it.backend.as_deref())
            .is_some_and(|it| it.eq_ignore_ascii_case("cpu"));
        drop(ended);
        if self.cpu || on_cpu {
            self.give_up(reason);
            return;
        }
        self.cpu = true;
        self.need();
    }

    fn give_up(&mut self, reason: String) {
        // The next recording tries everything again.
        self.rest();
        if let Some(pending) = self.pending.take() {
            (self.tell)(Event::Failed { id: pending.id, reason });
        }
    }
}

/// Starts this program once more, for the model.
fn start() -> io::Result<Link> {
    let mut command = Command::new(std::env::current_exe()?);
    command.arg(ARGUMENT).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // CREATE_NO_WINDOW
    let mut child: Child = command.spawn()?;
    let (Some(requests), Some(answers), Some(errors)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return Err(io::Error::other("no way to speak with the engine"));
    };
    let last_words = Arc::new(Mutex::new(VecDeque::new()));
    let words = last_words.clone();
    std::thread::spawn(move || {
        /// Lines that are kept to say why it broke down.
        const KEPT: usize = 4;
        for line in BufReader::new(errors).lines().map_while(Result::ok) {
            let Ok(mut words) = words.lock() else { return };
            words.push_back(line);
            if words.len() > KEPT {
                words.pop_front();
            }
        }
    });
    let end = Box::new(move || {
        let _ = child.kill();
        let _ = child.wait();
    });
    Ok(Link { requests: Box::new(requests), answers: Box::new(answers), end, last_words })
}

#[cfg(test)]
mod tests;
