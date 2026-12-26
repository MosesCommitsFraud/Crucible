//! The process that holds the model. It is this same program, started with [`ARGUMENT`], and ends with the window.
//!
//! Requests are lines of JSON, a recording follows its line as raw samples. Answers are lines that begin with a
//! mark, as the engine or a driver may print something of its own.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};

use serde::{Deserialize, Serialize};

use crate::{RATE, fillers, native, speech};

pub const ARGUMENT: &str = "--voice-worker";
const MARK: &str = "crucible-voice:";

/// The longest piece that is given to the model at once, whatever it says it takes: with more it loses the thread.
pub(crate) const PIECE: usize = 30 * RATE;
/// Shorter ones are not cut again when the model did not get to the end.
const SMALLEST: usize = 4 * RATE;

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Request {
    /// Comes first and only once.
    Load { library: PathBuf, model: PathBuf, cpu: bool, threads: usize },
    /// `samples` samples follow.
    Hear { id: u64, language: Option<String>, samples: usize },
    /// Leaves that recording.
    Stop { id: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Answer {
    Ready { backend: String },
    NotLoaded { reason: String },
    Text { id: u64, text: String },
    Failed { id: u64, reason: String },
}

impl Answer {
    /// Reads a line. `None` when it is not an answer.
    pub fn read(line: &str) -> Option<Self> {
        serde_json::from_str(line.split_once(MARK)?.1).ok()
    }

    fn write(&self, out: &mut dyn Write) -> io::Result<()> {
        writeln!(out, "\n{MARK}{}", serde_json::to_string(self)?)?;
        out.flush()
    }
}

impl Request {
    pub fn write(&self, out: &mut dyn Write) -> io::Result<()> {
        writeln!(out, "{}", serde_json::to_string(self)?)?;
        out.flush()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Heard {
    pub text: String,
    pub language: Option<String>,
    /// The model got to the end of it.
    pub whole: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RunError {
    Stopped,
    Broken(String),
}

/// A model that turns speech into text.
pub trait Recognize {
    /// How many samples it takes at once, 0 when it does not say.
    fn longest(&self) -> usize;
    fn backend(&self) -> &str;
    fn run(&mut self, samples: &[f32], language: Option<&str>) -> Result<Heard, RunError>;
}

/// What the process does until the window lets go of it.
pub fn main() -> ! {
    let served = serve(io::stdin(), &mut io::stdout(), |load, stop| match load {
        Request::Load { library, model, cpu, threads } => {
            let mut engine = native::Engine::load(&library, &model, cpu, threads, stop)?;
            if !cpu {
                warm_up(&mut engine)?;
            }
            Ok(engine)
        }
        _ => Err("nothing to load".into()),
    });
    if let Err(error) = &served {
        eprintln!("voice: {error}");
    }
    native::leave(u32::from(served.is_err()))
}

/// Runs it once with nothing in particular. The first run on a graphics card compiles what it needs, which takes many
/// seconds the first time ever, and a card that does not work is found out before something is said.
fn warm_up(engine: &mut impl Recognize) -> Result<(), String> {
    // Some of it is only compiled for more than a few seconds.
    let hum: Vec<f32> = (0..12 * RATE).map(|at| (at as f32 * 0.09).sin() * 0.01).collect();
    match engine.run(&hum, None) {
        Err(RunError::Broken(reason)) => Err(reason),
        Ok(_) | Err(RunError::Stopped) => Ok(()),
    }
}

struct Recording {
    id: u64,
    language: Option<String>,
    samples: Vec<f32>,
}

/// Answers requests until there are no more. `load` gets the first one and a flag that ends a run early.
pub(crate) fn serve<R: Recognize>(
    requests: impl Read + Send + 'static,
    answers: &mut dyn Write,
    load: impl FnOnce(Request, Arc<AtomicBool>) -> Result<R, String>,
) -> io::Result<()> {
    let mut requests = BufReader::new(requests);
    let mut line = String::new();
    requests.read_line(&mut line)?;
    let first = serde_json::from_str(&line)?;
    let stop = Arc::new(AtomicBool::new(false));
    // The last recording that nobody waits for any more.
    let left = Arc::new(AtomicU64::new(0));
    let (send, recordings) = mpsc::channel();
    let (stops, leaves) = (stop.clone(), left.clone());
    // Reads on while the model works, so that it can be stopped and does not outlive the window.
    std::thread::spawn(move || {
        let ended = listen(requests, &send, &stops, &leaves);
        if cfg!(not(test)) {
            native::leave(u32::from(ended.is_err()));
        }
    });

    let mut engine = match load(first, stop.clone()) {
        Ok(engine) => engine,
        Err(reason) => return Answer::NotLoaded { reason }.write(answers),
    };
    Answer::Ready { backend: engine.backend().to_owned() }.write(answers)?;
    for Recording { id, language, samples } in recordings {
        // In this order: a stop that comes in between is seen by one of the two.
        stop.store(false, Ordering::SeqCst);
        if left.load(Ordering::SeqCst) >= id {
            continue;
        }
        let answer = match transcribe(&mut engine, &samples, language.as_deref(), &stop) {
            Ok(text) => Answer::Text { id, text },
            Err(RunError::Stopped) => continue,
            Err(RunError::Broken(reason)) => Answer::Failed { id, reason },
        };
        answer.write(answers)?;
    }
    Ok(())
}

fn listen(
    mut requests: impl BufRead,
    recordings: &mpsc::Sender<Recording>,
    stop: &AtomicBool,
    left: &AtomicU64,
) -> io::Result<()> {
    let mut line = String::new();
    loop {
        line.clear();
        if requests.read_line(&mut line)? == 0 {
            return Ok(());
        }
        match serde_json::from_str(&line)? {
            Request::Load { .. } => return Err(io::Error::other("loaded twice")),
            Request::Stop { id } => {
                left.store(id, Ordering::SeqCst);
                stop.store(true, Ordering::SeqCst);
            }
            Request::Hear { id, language, samples } => {
                let samples = samples_of(&mut requests, samples)?;
                if recordings.send(Recording { id, language, samples }).is_err() {
                    return Ok(());
                }
            }
        }
    }
}

fn samples_of(from: &mut impl Read, count: usize) -> io::Result<Vec<f32>> {
    let most = crate::LONGEST.as_secs() as usize * RATE + RATE;
    if count > most {
        return Err(io::Error::other("too long"));
    }
    let mut bytes = vec![0; count * 4];
    from.read_exact(&mut bytes)?;
    Ok(bytes.as_chunks::<4>().0.iter().map(|it| f32::from_le_bytes(*it)).collect())
}

pub(crate) fn write_samples(samples: &[f32], out: &mut dyn Write) -> io::Result<()> {
    let bytes: Vec<u8> = samples.iter().flat_map(|it| it.to_le_bytes()).collect();
    out.write_all(&bytes)?;
    out.flush()
}

/// The text of a whole recording. Empty when nothing is said in it.
fn transcribe(
    engine: &mut impl Recognize,
    samples: &[f32],
    language: Option<&str>,
    stop: &AtomicBool,
) -> Result<String, RunError> {
    let longest = match engine.longest() {
        0 => PIECE,
        longest => longest.min(PIECE),
    };
    let said = speech::said(samples);
    let mut text = String::new();
    // The last one is next.
    let mut left = speech::pieces(&said, longest);
    left.reverse();
    while let Some(piece) = left.pop() {
        if stop.load(Ordering::Relaxed) {
            return Err(RunError::Stopped);
        }
        if piece.is_empty() {
            continue;
        }
        let heard = engine.run(piece, language)?;
        if !heard.whole && piece.len() >= SMALLEST {
            let (one, two) = speech::halves(piece);
            left.extend([two, one]);
            continue;
        }
        speech::join(&mut text, &fillers::without(&heard.text, language.or(heard.language.as_deref())));
    }
    Ok(text)
}

#[cfg(test)]
pub(crate) mod tests;
