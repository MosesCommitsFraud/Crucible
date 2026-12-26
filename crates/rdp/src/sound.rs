//! What the other computer plays, played here. It sends plain samples, which SSH carries easily: 1.5 Mbit in a second.

use std::borrow::Cow;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use ironrdp_rdpsnd::client::{Rdpsnd, RdpsndClientHandler, RdpsndDvc};
use ironrdp_rdpsnd::pdu::{AudioFormat, AudioFormatFlags, PitchPdu, VolumePdu, WaveFormat};

/// Samples in a second, the one that most devices have first.
const RATES: [u32; 2] = [48_000, 44_100];
const CHANNELS: u16 = 2;
/// How much has to be there before it is heard, so that a late packet makes no gap.
const AHEAD: Duration = Duration::from_millis(100);
/// More than this is what piled up while the connection stood still. It is left out, or the sound would lag behind the
/// picture from then on.
const MOST: Duration = Duration::from_millis(500);

type Frame = [f32; 2];

fn frames(time: Duration, rate: u32) -> usize {
    (time.as_secs_f64() * f64::from(rate)) as usize
}

/// What is still to be heard.
#[derive(Debug)]
struct Queue {
    frames: VecDeque<Frame>,
    rate: u32,
    /// Between two frames, from 0 to 1.
    between: f64,
    plays: bool,
    volume: Frame,
}

impl Default for Queue {
    fn default() -> Self {
        Self { frames: VecDeque::new(), rate: RATES[0], between: 0.0, plays: false, volume: [1.0; 2] }
    }
}

impl Queue {
    fn add(&mut self, rate: u32, data: &[u8]) {
        if self.rate != rate {
            (self.rate, self.between) = (rate, 0.0);
            self.frames.clear();
        }
        let sample = |low, high| f32::from(i16::from_le_bytes([low, high])) / 32768.0;
        self.frames
            .extend(data.as_chunks::<4>().0.iter().map(|[a, b, c, d]| [sample(*a, *b), sample(*c, *d)]));
        if self.frames.len() > frames(MOST, rate) {
            self.frames.drain(..self.frames.len() - frames(AHEAD, rate));
        }
    }

    /// The next one for a device with this many in a second.
    fn next(&mut self, rate: u32) -> Frame {
        if !self.plays {
            self.plays = self.frames.len() >= frames(AHEAD, self.rate);
        }
        let (Some(now), true) = (self.frames.front().copied(), self.plays) else {
            self.plays = false;
            return [0.0; 2];
        };
        let then = self.frames.get(1).copied().unwrap_or(now);
        let part = self.between as f32;
        self.between += f64::from(self.rate) / f64::from(rate.max(1));
        while self.between >= 1.0 {
            self.frames.pop_front();
            self.between -= 1.0;
        }
        std::array::from_fn(|it| (now[it] + (then[it] - now[it]) * part) * self.volume[it])
    }

    fn left(&self) -> Duration {
        Duration::from_secs_f64(self.frames.len() as f64 / f64::from(self.rate))
    }
}

type Shared = Arc<Mutex<Queue>>;

fn lock(queue: &Mutex<Queue>) -> MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug)]
struct Speaker {
    formats: Vec<AudioFormat>,
    queue: Shared,
    /// The user wants to hear nothing.
    is_muted: Arc<AtomicBool>,
    /// Ends the sound once it is dropped. None until something is played.
    open: Option<SyncSender<()>>,
}

/// The channel for it on servers before Windows 8 and some for Linux.
pub fn fixed(is_muted: &Arc<AtomicBool>) -> Rdpsnd {
    Rdpsnd::new(speaker(is_muted))
}

/// The one that newer ones want.
pub fn dynamic(is_muted: &Arc<AtomicBool>) -> RdpsndDvc {
    RdpsndDvc::new(speaker(is_muted))
}

fn speaker(is_muted: &Arc<AtomicBool>) -> Box<Speaker> {
    let formats = RATES.map(|rate| AudioFormat {
        format: WaveFormat::PCM,
        n_channels: CHANNELS,
        n_samples_per_sec: rate,
        n_avg_bytes_per_sec: rate * 4,
        n_block_align: 4,
        bits_per_sample: 16,
        data: None,
    });
    Box::new(Speaker {
        formats: formats.into(),
        queue: Shared::default(),
        is_muted: is_muted.clone(),
        open: None,
    })
}

impl RdpsndClientHandler for Speaker {
    fn get_flags(&self) -> AudioFormatFlags {
        AudioFormatFlags::VOLUME
    }

    fn get_formats(&self) -> &[AudioFormat] {
        &self.formats
    }

    fn wave(&mut self, format: &AudioFormat, _: u32, data: Cow<'_, [u8]>) {
        if self.is_muted.load(Ordering::Relaxed) {
            return;
        }
        lock(&self.queue).add(format.n_samples_per_sec, &data);
        if self.open.is_none() {
            let (open, over) = sync_channel(0);
            let queue = Arc::clone(&self.queue);
            // The stream has to stay on the thread that made it.
            std::thread::spawn(move || play(queue, &over));
            self.open = Some(open);
        }
    }

    fn playback_latency(&self) -> Duration {
        lock(&self.queue).left()
    }

    fn set_volume(&mut self, volume: VolumePdu) {
        let part = |it: u16| f32::from(it) / f32::from(u16::MAX);
        lock(&self.queue).volume = [part(volume.volume_left), part(volume.volume_right)];
    }

    fn set_pitch(&mut self, _: PitchPdu) {}

    fn close(&mut self) {
        self.open = None;
        let mut queue = lock(&self.queue);
        queue.frames.clear();
        queue.plays = false;
    }
}

/// Plays until the other end of `over` is gone. If the speaker is unplugged, it goes on with the next one.
fn play(queue: Shared, over: &Receiver<()>) {
    let (failed, gone) = sync_channel(1);
    loop {
        let stream = open(&queue, failed.clone());
        if let Err(error) = &stream {
            log::warn!("no sound from the remote desktop: {error}");
        }
        loop {
            match over.recv_timeout(Duration::from_secs(1)) {
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                _ => return,
            }
            if stream.is_err() || gone.try_recv().is_ok() {
                break;
            }
        }
    }
}

fn open(queue: &Shared, failed: SyncSender<()>) -> Result<cpal::Stream, cpal::Error> {
    let none = || cpal::Error::from(cpal::ErrorKind::DeviceNotAvailable);
    let device = cpal::default_host().default_output_device().ok_or_else(none)?;
    let config = device.default_output_config()?;
    let stream = match config.sample_format() {
        SampleFormat::I8 => build::<i8>(&device, &config, queue, failed),
        SampleFormat::I16 => build::<i16>(&device, &config, queue, failed),
        SampleFormat::I24 => build::<cpal::I24>(&device, &config, queue, failed),
        SampleFormat::I32 => build::<i32>(&device, &config, queue, failed),
        SampleFormat::U8 => build::<u8>(&device, &config, queue, failed),
        SampleFormat::U16 => build::<u16>(&device, &config, queue, failed),
        SampleFormat::F32 => build::<f32>(&device, &config, queue, failed),
        SampleFormat::F64 => build::<f64>(&device, &config, queue, failed),
        _ => return Err(cpal::ErrorKind::UnsupportedConfig.into()),
    }?;
    stream.play()?;
    Ok(stream)
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    queue: &Shared,
    failed: SyncSender<()>,
) -> Result<cpal::Stream, cpal::Error> {
    let (channels, rate, queue) =
        (usize::from(config.channels()).max(1), config.sample_rate(), queue.clone());
    let fill = move |data: &mut [T], _: &_| {
        let mut queue = lock(&queue);
        for to in data.chunks_mut(channels) {
            let [left, right] = queue.next(rate);
            to.fill(T::from_sample_(0.0));
            if let [one] = to {
                *one = T::from_sample_((left + right) / 2.0);
            } else {
                (to[0], to[1]) = (T::from_sample_(left), T::from_sample_(right));
            }
        }
    };
    let trouble = move |error: cpal::Error| {
        use cpal::ErrorKind::{DeviceChanged, RealtimeDenied, Xrun};
        // These say that something was lost or changed, and it goes on.
        if !matches!(error.kind(), DeviceChanged | Xrun | RealtimeDenied) {
            log::warn!("sound of the remote desktop: {error}");
            let _ = failed.try_send(());
        }
    };
    device.build_output_stream((*config).into(), fill, trouble, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(count: usize, value: i16) -> Vec<u8> {
        [value.to_le_bytes(), (-value).to_le_bytes()].concat().repeat(count)
    }

    #[test]
    fn it_begins_once_enough_is_there_and_ends_quietly() {
        let mut queue = Queue::default();
        let ahead = frames(AHEAD, 48_000);
        queue.add(48_000, &samples(ahead - 1, 16_384));
        assert_eq!(queue.next(48_000), [0.0; 2]);
        queue.add(48_000, &samples(1, 16_384));
        queue.volume = [1.0, 0.5];
        for _ in 0..ahead {
            assert_eq!(queue.next(48_000), [0.5, -0.25]);
        }
        assert_eq!(queue.next(48_000), [0.0; 2]);
        queue.add(48_000, &samples(1, 16_384));
        assert_eq!(queue.next(48_000), [0.0; 2], "it waits again instead of stuttering");
    }

    #[test]
    fn a_device_gets_as_many_as_it_wants() {
        let mut queue = Queue::default();
        queue.add(44_100, &samples(4_410, 100));
        let heard = (0..10_000).take_while(|_| queue.next(48_000) != [0.0; 2]).count();
        assert!((4_798..=4_802).contains(&heard), "{heard}");
        let mut queue = Queue::default();
        queue.add(48_000, &[[0, 0, 0, 0], [0, 64, 0, 64]].concat().repeat(3_000));
        assert_eq!([(); 3].map(|()| queue.next(96_000)[0]), [0.0, 0.25, 0.5]);
    }

    #[test]
    fn what_piled_up_is_left_out() {
        let mut queue = Queue::default();
        queue.add(48_000, &samples(48_000, 1));
        assert_eq!(queue.left(), AHEAD);
    }
}
