//! Makes heights for the line out of how loud it is.

/// Speech is not taken for quieter than that, or the noise of a room would fill the line.
const LEAST: f32 = 0.16;
/// How much of what it was louder than [`LEAST`] is kept each time. Half of it is gone after some three seconds.
const KEEPS: f32 = 0.99;
/// How much of the way down is gone each time. Less than that, and the gaps between syllables fill up.
const FALLS: f32 = 0.6;

/// Measures against the loudest of the last seconds, so that a loud voice and a near microphone still give a line
/// that goes up and down.
pub struct Meter {
    level: f32,
    loudest: f32,
}

impl Default for Meter {
    fn default() -> Self {
        Self { level: 0.0, loudest: LEAST }
    }
}

impl Meter {
    /// How high that is, from 0 to 1.
    pub fn height(&mut self, loud: f32) -> f32 {
        self.level = loud.max(self.level + (loud - self.level) * FALLS);
        self.loudest = self.level.max(LEAST + (self.loudest - LEAST) * KEEPS);
        (self.level / self.loudest).powf(0.8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four syllables a second, with a level every 50 ms.
    fn speech(loud: f32) -> Vec<f32> {
        let mut meter = Meter::default();
        let syllable = [0.3, 1.0, 0.7, 0.2, 0.1];
        (0..100)
            .map(|at| meter.height(syllable[at % 5] * loud * if at % 10 < 5 { 1.0 } else { 0.7 }))
            .collect()
    }

    #[test]
    fn a_loud_voice_goes_up_and_down_like_a_quiet_one() {
        for loud in [0.2, 0.6, 1.2, 3.0] {
            let heights = speech(loud);
            assert!(heights.iter().all(|it| (0.0..=1.0).contains(it)), "{loud}");
            let count = |high: fn(f32) -> bool| heights.iter().filter(|it| high(**it)).count();
            assert!(count(|it| it > 0.95) <= 12, "{loud}: {heights:?}");
            assert!(count(|it| it < 0.4) >= 30, "{loud}: {heights:?}");
        }
    }

    #[test]
    fn a_quiet_room_stays_low() {
        let mut meter = Meter::default();
        assert!((0..200).all(|_| meter.height(0.01) < 0.15));
        meter.height(2.0);
        assert!((0..400).map(|_| meter.height(0.01)).last().unwrap() < 0.15);
    }
}
