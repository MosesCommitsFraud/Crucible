//! Finds where something is said, and cuts long recordings into pieces the model can take. Cutting where it is
//! quietest is taken from Hex, see THIRD_PARTY_NOTICES.md.

use crate::RATE;

/// 30 ms, over which loudness is measured.
const FRAME: usize = RATE * 3 / 100;
/// What is quieter is never speech, however quiet the rest is.
const SILENT: f32 = 0.0015;
/// Kept before and after what is said, so that no first or last sound is lost.
const MARGIN: usize = 10;
/// Fewer loud frames are a click or a knock.
const FEWEST: usize = 4;
/// Where a cut is looked for, before the end of a piece.
const SEARCH: usize = 5 * RATE;
/// How long the quietest place is that is looked for.
const QUIET: usize = RATE / 10;

/// What is said, without the silence around it and with long pauses shortened. Empty when nothing is said. The model
/// makes up text for silence, so it must never get any.
pub fn said(samples: &[f32]) -> Vec<f32> {
    let loud: Vec<f32> = samples.chunks(FRAME).map(loudness).collect();
    let mut sorted = loud.clone();
    sorted.sort_by(f32::total_cmp);
    let (Some(&peak), Some(&floor)) = (sorted.last(), sorted.get(sorted.len() / 10)) else {
        return Vec::new();
    };
    // Speech goes up and down. What stays as loud as it is, is a fan or a hum.
    if peak < SILENT || floor * 2.0 > peak {
        return Vec::new();
    }
    let least = (floor * 3.0).min(peak * 0.3).max(SILENT);
    if loud.iter().filter(|it| **it >= least).count() < FEWEST {
        return Vec::new();
    }
    let mut keep = vec![false; loud.len()];
    for (at, _) in loud.iter().enumerate().filter(|(_, it)| **it >= least) {
        let end = (at + MARGIN + 1).min(keep.len());
        keep[at.saturating_sub(MARGIN)..end].fill(true);
    }
    let frames = samples.chunks(FRAME).zip(keep).filter(|(_, keep)| *keep);
    frames.flat_map(|(frame, _)| frame).copied().collect()
}

/// Pieces no longer than `longest`, cut where it is quietest.
pub fn pieces(mut samples: &[f32], longest: usize) -> Vec<&[f32]> {
    let mut pieces = Vec::new();
    while samples.len() > longest {
        // No tiny rest at the end, which the model would have too little to go by for.
        let end = if samples.len() < longest * 2 { samples.len().div_ceil(2) + SEARCH / 2 } else { longest };
        let (piece, rest) = samples.split_at(quietest(samples, end.min(longest)));
        pieces.push(piece);
        samples = rest;
    }
    pieces.push(samples);
    pieces
}

/// Two halves of a piece that was too much for the model.
pub fn halves(samples: &[f32]) -> (&[f32], &[f32]) {
    samples.split_at(quietest(samples, samples.len() / 2 + samples.len() / 8))
}

/// The middle of the quietest place shortly before `end`.
fn quietest(samples: &[f32], end: usize) -> usize {
    let start = end.saturating_sub(SEARCH.min(end / 2));
    let places = (start..end.saturating_sub(QUIET)).step_by(QUIET / 4);
    let quiet = places
        .min_by(|a, b| loudness(&samples[*a..*a + QUIET]).total_cmp(&loudness(&samples[*b..*b + QUIET])));
    quiet.map_or(end, |at| at + QUIET / 2)
}

/// Puts the text of two pieces together. Chinese and Japanese have no spaces.
pub fn join(text: &mut String, next: &str) {
    let next = next.trim();
    let dense =
        |it: char| matches!(it, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}');
    if !text.is_empty() && !next.is_empty() && !text.ends_with(dense) {
        text.push(' ');
    }
    text.push_str(next);
}

pub fn loudness(samples: &[f32]) -> f32 {
    (samples.iter().map(|it| it * it).sum::<f32>() / samples.len().max(1) as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Something like speech: a tone that comes and goes four times a second.
    fn speech(seconds: f32, loud: f32) -> Vec<f32> {
        let samples = (seconds * RATE as f32) as usize;
        let at = |it: usize| it as f32 / RATE as f32;
        (0..samples).map(|it| (at(it) * 1_300.0).sin() * loud * (at(it) * 12.0).sin().max(0.0)).collect()
    }

    #[test]
    fn silence_hum_and_a_click_are_nothing() {
        assert!(said(&[]).is_empty());
        assert!(said(&vec![0.0; RATE]).is_empty());
        let hum: Vec<f32> = (0..RATE * 2).map(|it| (it as f32 * 0.1).sin() * 0.05).collect();
        assert!(said(&hum).is_empty());
        let mut click = vec![0.0; RATE * 2];
        click[RATE..RATE + 400].fill(0.8);
        assert!(said(&click).is_empty());
    }

    #[test]
    fn silence_around_and_long_pauses_go() {
        let mut all = vec![0.0; RATE * 3];
        all.extend(speech(2.0, 0.2));
        all.extend(vec![0.0; RATE * 10]);
        all.extend(speech(2.0, 0.02));
        all.extend(vec![0.0; RATE * 5]);
        let seconds = said(&all).len() as f32 / RATE as f32;
        assert!((4.0..5.5).contains(&seconds), "{seconds}");
        // Said from the first to the last moment.
        assert!(said(&speech(2.0, 0.2)).len() > RATE * 19 / 10);
    }

    #[test]
    fn cuts_where_it_is_quiet() {
        // Never quite silent but in one place.
        let mut long: Vec<f32> = speech(70.0, 0.3).iter().map(|it| it + 0.01).collect();
        long[RATE * 27..RATE * 27 + QUIET * 2].fill(0.0);
        let cut = pieces(&long, RATE * 30);
        assert_eq!(cut.iter().map(|it| it.len()).sum::<usize>(), long.len());
        assert!(cut.iter().all(|it| it.len() <= RATE * 30 && it.len() > RATE * 10));
        assert!(cut[0].len().abs_diff(RATE * 27 + QUIET) <= QUIET);
        assert_eq!(pieces(&long[..RATE], RATE * 30).len(), 1);
        let (one, two) = halves(&long);
        assert!(one.len() > RATE * 25 && two.len() > RATE * 20);
    }

    #[test]
    fn pieces_are_put_together_as_the_language_does_it() {
        let mut text = String::new();
        join(&mut text, " One. ");
        join(&mut text, "Two.");
        assert_eq!(text, "One. Two.");
        let mut text = "一つ。".to_owned();
        join(&mut text, "二つ。");
        assert_eq!(text, "一つ。二つ。");
    }
}
