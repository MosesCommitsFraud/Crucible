//! The two short sounds that say that a thread is done or needs the user. They are those of T3 Code, see
//! THIRD_PARTY_NOTICES.md.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{AudioClip, AudioClipPlayer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Done,
    /// A question, a permission or something that went wrong.
    Asks,
}

/// Whether each of them is heard right now.
static PLAYING: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];

impl Sound {
    fn file(self) -> &'static [u8] {
        match self {
            Self::Done => include_bytes!("../sounds/done.wav"),
            Self::Asks => include_bytes!("../sounds/asks.wav"),
        }
    }

    /// Plays it, unless the same one is still heard. The window does not wait for that.
    pub fn play(self) {
        let playing = &PLAYING[self as usize];
        if playing.swap(true, Ordering::Relaxed) {
            return;
        }
        std::thread::spawn(move || {
            if let Err(error) = self.play_through() {
                eprintln!("no sound: {error}");
            }
            playing.store(false, Ordering::Relaxed);
        });
    }

    fn play_through(self) -> Result<(), Box<dyn std::error::Error>> {
        /// What the device may still hold back once the last of it was handed over.
        const REST: Duration = Duration::from_millis(300);
        let clip = AudioClip::from_wav_bytes(self.file())?;
        let long = clip.duration();
        let player = AudioClipPlayer::open(clip)?;
        player.play();
        std::thread::sleep(long + REST);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sounds_are_short() {
        for sound in [Sound::Done, Sound::Asks] {
            let clip = AudioClip::from_wav_bytes(sound.file()).unwrap();
            assert!((Duration::from_millis(100)..Duration::from_secs(3)).contains(&clip.duration()));
        }
    }
}
