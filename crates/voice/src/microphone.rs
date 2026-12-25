//! Records the microphone into memory, as the model wants to hear it.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, Stream};

use crate::resample::Resampler;
use crate::worker::PIECE;
use crate::{LONGEST, RATE, speech};

/// How often the loudness is told.
const EVERY: Duration = Duration::from_millis(50);
/// How much of the way to a new loudness is gone each time, up and down.
const RISES: f32 = 0.49;
const FALLS: f32 = 0.22;
/// A microphone that gives nothing for this long is not going to.
const PATIENCE: Duration = Duration::from_secs(5);
/// Less than that is hardly a word.
const LEAST: usize = RATE / 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// There is none.
    None,
    /// The system does not let this program record.
    Blocked,
    /// It went away while it recorded.
    Gone,
    /// Another program has it for itself, or it does not work.
    Failed,
}

#[derive(Clone, Debug)]
pub enum Event {
    /// The first sound came in.
    Began,
    /// How loud it is, from 0 to 1.
    Level(f32),
    /// All of it, when it was stopped or reached [`LONGEST`].
    Done(Arc<Vec<f32>>),
    Failed(Trouble),
}

/// Some of a recording that still runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub samples: Vec<f32>,
    /// As much as the model takes at once. It ends where it is quiet, and more was recorded after it.
    pub full: bool,
}

/// A recording that runs. Nothing is kept of it when this goes without [`stop`](Self::stop).
pub struct Recording {
    end: Sender<()>,
    taken: Arc<Mutex<Taken>>,
}

impl Recording {
    /// Records with the microphone of that name, or that of the system when there is none. `tell` is called on a
    /// thread of its own, and no more once this is gone.
    pub fn start(name: Option<String>, tell: impl Fn(Event) + Send + 'static) -> Self {
        let (end, ended) = mpsc::channel();
        let taken = Arc::new(Mutex::new(Taken::default()));
        let shared = taken.clone();
        std::thread::spawn(move || {
            // It has to stay on the thread it was made on.
            let stream = match open(name.as_deref(), &taken) {
                Ok(stream) => stream,
                Err(trouble) => return tell(Event::Failed(trouble)),
            };
            let mut began = false;
            let mut level = 0.0;
            let mut quiet = Duration::ZERO;
            loop {
                let ended = ended.recv_timeout(EVERY);
                if ended == Err(RecvTimeoutError::Disconnected) {
                    return;
                }
                let Ok(mut now) = taken.lock() else { return };
                // It rises at once and falls slowly, as T3 Code has it.
                let loud = now.level();
                level += (loud - level) * if loud > level { RISES } else { FALLS };
                let new = now.samples.len() > now.told;
                now.told = now.samples.len();
                let trouble = now.trouble;
                let full = now.samples.len() >= LONGEST.as_secs() as usize * RATE;
                // What was said before the microphone went away is still worth something.
                if ended.is_ok() || full || trouble.is_some() && began {
                    let samples = std::mem::take(&mut now.samples);
                    drop(now);
                    drop(stream);
                    return tell(Event::Done(Arc::new(samples)));
                }
                drop(now);
                quiet = if new { Duration::ZERO } else { quiet + EVERY };
                if let Some(trouble) = trouble.or((quiet > PATIENCE).then_some(Trouble::Failed)) {
                    return tell(Event::Failed(trouble));
                }
                if new && !std::mem::replace(&mut began, true) {
                    tell(Event::Began);
                }
                if began {
                    tell(Event::Level(level));
                }
            }
        });
        Self { end, taken: shared }
    }

    /// What was recorded from that sample on. `None` when that is too little to be read.
    pub fn since(&self, from: usize) -> Option<Part> {
        let taken = self.taken.lock().ok()?;
        // No more is copied than can be read, as the microphone waits for it.
        let samples = taken.samples.get(from..)?;
        let samples = samples[..samples.len().min(PIECE + 1)].to_vec();
        drop(taken);
        part(samples)
    }

    /// Ends it. What was recorded comes as [`Event::Done`], so this has to be kept until then.
    pub fn stop(&self) {
        let _ = self.end.send(());
    }
}

/// The names of all microphones. This can take a moment.
pub fn names() -> Vec<String> {
    let devices = cpal::default_host().input_devices();
    let mut names: Vec<String> = devices.into_iter().flatten().filter_map(|it| name(&it)).collect();
    names.sort_by_key(|it| it.to_lowercase());
    names.dedup();
    names
}

/// The one the system uses.
pub fn system() -> Option<String> {
    name(&cpal::default_host().default_input_device()?)
}

fn name(device: &cpal::Device) -> Option<String> {
    Some(device.description().ok()?.name().to_owned()).filter(|it| !it.is_empty())
}

#[derive(Default)]
struct Taken {
    samples: Vec<f32>,
    /// How many of them there were when the loudness was told.
    told: usize,
    trouble: Option<Trouble>,
}

impl Taken {
    /// Speech is much quieter than the loudest there is, so it is brought up to be seen.
    fn level(&self) -> f32 {
        (speech::loudness(&self.samples[self.told.min(self.samples.len())..]) * 4.0).min(1.0)
    }
}

fn part(mut samples: Vec<f32>) -> Option<Part> {
    if samples.len() < LEAST {
        return None;
    }
    let first = speech::pieces(&samples, PIECE)[0].len();
    let full = first < samples.len();
    samples.truncate(first);
    Some(Part { samples, full })
}

fn open(wanted: Option<&str>, taken: &Arc<Mutex<Taken>>) -> Result<Stream, Trouble> {
    let host = cpal::default_host();
    let named = wanted
        .and_then(|wanted| host.input_devices().ok()?.find(|it| name(it).is_some_and(|it| it == wanted)));
    // One that is not plugged in right now is no reason not to record.
    let device = named.or_else(|| host.default_input_device()).ok_or(Trouble::None)?;
    let config = device.default_input_config().map_err(|it| trouble(&it))?;
    let stream = match config.sample_format() {
        SampleFormat::I8 => build::<i8>(&device, &config, taken),
        SampleFormat::I16 => build::<i16>(&device, &config, taken),
        SampleFormat::I24 => build::<cpal::I24>(&device, &config, taken),
        SampleFormat::I32 => build::<i32>(&device, &config, taken),
        SampleFormat::U8 => build::<u8>(&device, &config, taken),
        SampleFormat::U16 => build::<u16>(&device, &config, taken),
        SampleFormat::F32 => build::<f32>(&device, &config, taken),
        SampleFormat::F64 => build::<f64>(&device, &config, taken),
        _ => return Err(Trouble::Failed),
    };
    let stream = stream.map_err(|it| trouble(&it))?;
    stream.play().map_err(|it| trouble(&it))?;
    Ok(stream)
}

fn build<T: SizedSample>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    taken: &Arc<Mutex<Taken>>,
) -> Result<Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels()).max(1);
    let mut resampler = Resampler::new(config.sample_rate());
    let (samples, problems) = (taken.clone(), taken.clone());
    let heard = move |data: &[T], _: &_| {
        let Ok(mut taken) = samples.lock() else { return };
        for frame in data.chunks_exact(channels) {
            let sum: f32 = frame.iter().map(|it| f32::from_sample_(*it)).sum();
            resampler.push(sum / channels as f32, &mut taken.samples);
        }
    };
    let failed = move |error: cpal::Error| {
        // These say that something was lost or changed, and it goes on.
        if matches!(error.kind(), ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
            return;
        }
        eprintln!("microphone: {error}");
        if let Ok(mut taken) = problems.lock() {
            taken.trouble = Some(match trouble(&error) {
                Trouble::None => Trouble::Gone,
                trouble => trouble,
            });
        }
    };
    device.build_input_stream((*config).into(), heard, failed, None)
}

fn trouble(error: &cpal::Error) -> Trouble {
    /// How Windows says that its settings keep programs from the microphone, for which cpal has no kind there.
    const DENIED: &str = "(os error -2147024891)";
    match error.kind() {
        _ if cfg!(windows) && error.message().is_some_and(|it| it.contains(DENIED)) => Trouble::Blocked,
        ErrorKind::PermissionDenied => Trouble::Blocked,
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable => Trouble::None,
        _ => Trouble::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_no_longer_than_the_model_takes() {
        assert_eq!(part(vec![0.1; LEAST - 1]), None);
        assert_eq!(part(vec![0.1; PIECE]), Some(Part { samples: vec![0.1; PIECE], full: false }));
        let mut long = vec![0.1; PIECE + 1];
        long[14 * RATE..15 * RATE].fill(0.0);
        let first = part(long).unwrap();
        assert!(first.full && (14 * RATE..=15 * RATE).contains(&first.samples.len()));
    }
}
