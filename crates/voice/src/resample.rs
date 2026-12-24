//! Brings what the microphone gives to the rate of the model. Taken from `pcmResampler.ts` of T3 Code, see
//! THIRD_PARTY_NOTICES.md.

use std::f32::consts::PI;

use crate::RATE;

const TAPS: usize = 63;
/// A power of two, so that the ring wraps with a mask.
const HISTORY: usize = 64;
const PHASES: usize = 64;

/// Takes away what is too high for the new rate before it leaves samples out, and keeps its place between blocks. A
/// slower microphone, such as a headset in a call, is filled up in between instead.
pub struct Resampler {
    /// The filter at each of the places between two samples. Empty when nothing is left out.
    phases: Vec<f32>,
    history: [f32; HISTORY],
    position: usize,
    phase: f32,
    previous: f32,
    ratio: f32,
}

impl Resampler {
    pub fn new(rate: u32) -> Self {
        let ratio = rate.max(1) as f32 / RATE as f32;
        let mut phases = Vec::new();
        if ratio > 1.0 {
            let middle = (TAPS - 1) as f32 / 2.0;
            let cutoff = 7_200.0 / rate as f32;
            for phase in 0..=PHASES {
                let row = (0..HISTORY).map(|tap| {
                    let x = tap as f32 - middle - phase as f32 / PHASES as f32;
                    if x.abs() > middle {
                        return 0.0;
                    }
                    let sinc = if x == 0.0 { 2.0 * cutoff } else { (2.0 * PI * cutoff * x).sin() / (PI * x) };
                    sinc * (0.54 + 0.46 * (PI * x / middle).cos())
                });
                let row: Vec<f32> = row.collect();
                let sum: f32 = row.iter().sum();
                phases.extend(row.iter().map(|it| it / sum));
            }
        }
        // The first sample in between lands on the first one that comes in.
        let phase = if ratio < 1.0 { 1.0 } else { 0.0 };
        Self { phases, history: [0.0; HISTORY], position: 0, phase, previous: 0.0, ratio }
    }

    pub fn push(&mut self, sample: f32, out: &mut Vec<f32>) {
        if self.ratio == 1.0 {
            out.push(sample.clamp(-1.0, 1.0));
        } else if self.ratio < 1.0 {
            while self.phase <= 1.0 {
                out.push((self.previous + (sample - self.previous) * self.phase).clamp(-1.0, 1.0));
                self.phase += self.ratio;
            }
            self.phase -= 1.0;
            self.previous = sample;
        } else {
            self.history[self.position] = sample;
            self.phase += 1.0;
            if self.phase >= self.ratio {
                self.phase -= self.ratio;
                out.push(self.filtered().clamp(-1.0, 1.0));
            }
            self.position = (self.position + 1) % HISTORY;
        }
    }

    fn filtered(&self) -> f32 {
        let offset = self.phase * PHASES as f32;
        let lower = (offset as usize).min(PHASES - 1);
        let blend = offset - lower as f32;
        let (low, high) = self.phases[lower * HISTORY..(lower + 2) * HISTORY].split_at(HISTORY);
        (0..HISTORY)
            .map(|tap| {
                let past = self.history[(self.position + HISTORY - tap) % HISTORY];
                past * (low[tap] + (high[tap] - low[tap]) * blend)
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hertz: f32) -> Vec<f32> {
        let mut resampler = Resampler::new(rate);
        let mut out = Vec::new();
        for at in 0..rate {
            resampler.push((2.0 * PI * hertz * at as f32 / rate as f32).sin() * 0.5, &mut out);
        }
        out
    }

    fn loudness(samples: &[f32]) -> f32 {
        (samples.iter().map(|it| it * it).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn a_second_stays_a_second() {
        for rate in [8_000, 16_000, 22_050, 44_100, 48_000, 96_000] {
            let out = tone(rate, 440.0);
            assert!(out.len().abs_diff(RATE) <= 2, "{rate}: {}", out.len());
            let loud = loudness(&out[1_000..]);
            assert!((0.34..0.37).contains(&loud), "{rate}: {loud}");
        }
    }

    #[test]
    fn what_is_too_high_does_not_come_back_as_something_else() {
        assert!(loudness(&tone(48_000, 11_000.0)[1_000..]) < 0.005);
    }
}
