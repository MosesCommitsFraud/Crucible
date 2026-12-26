//! What is being said stands in the message while it is said. The model only takes whole recordings, so what there is
//! of one is read again and again, and each reading takes the place of the one before it.

use std::ops::Range;

use crucible_proto::Time;
use crucible_voice::join;
use rune::TextEdit;

use super::spaced;

/// The least time between two readings. After a slow one it is as long as that took, so that a computer without a fast
/// graphics card is not kept busy all the time.
const REST: Time = 400;
/// What is quieter is nobody who speaks. On the scale of the line.
const QUIET: f32 = 0.02;

/// How far into the recording a reading goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    /// The sample it ends before.
    pub to: usize,
    /// It is a whole piece, which is not read again.
    pub last: bool,
}

struct Asked {
    number: u64,
    reach: Reach,
    at: Time,
}

/// The words in the draft that the next reading replaces.
struct Place {
    /// The draft as it was with them, to find out what the user changed since.
    whole: String,
    range: Range<usize>,
    /// How far into the recording they go.
    to: usize,
}

#[derive(Default)]
pub(super) struct Live {
    asked: Option<Asked>,
    /// No reading before that.
    next: Time,
    /// Whether anything was said since the last one.
    loud: bool,
    /// The engine could not do it. The whole recording is still tried at the end.
    broken: bool,
    /// The sample from which on it is read.
    pub from: usize,
    /// What was said before that and stands in `place`.
    head: String,
    place: Option<Place>,
    /// What was said before the user went on by hand. It is theirs now.
    left: String,
}

impl Live {
    pub fn level(&mut self, level: f32) {
        self.loud |= level > QUIET;
    }

    pub fn wants(&self, now: Time) -> bool {
        self.loud && !self.broken && self.asked.is_none() && now >= self.next
    }

    pub fn ask(&mut self, number: u64, reach: Reach, at: Time) {
        self.asked = Some(Asked { number, reach, at });
        self.loud = false;
    }

    pub fn awaits(&self, number: u64) -> bool {
        self.asked.as_ref().is_some_and(|it| it.number == number)
    }

    /// Does not wait for a reading any more. Gives its number.
    pub fn forget(&mut self) -> Option<u64> {
        self.asked.take().map(|it| it.number)
    }

    /// Reads it once more in a moment, whether or not anything is said until then.
    pub fn later(&mut self, now: Time) {
        (self.asked, self.next, self.loud) = (None, now + REST, true);
    }

    pub fn fail(&mut self) {
        (self.asked, self.broken) = (None, true);
    }

    /// Whether any of it is in the draft.
    pub fn any(&self) -> bool {
        self.place.is_some() || !self.left.is_empty()
    }

    /// Takes the reading that was awaited. Gives what is to stand in the draft now and how far it goes, if that is
    /// anything new.
    pub fn read(&mut self, text: &str, now: Time) -> Option<(String, usize)> {
        let Asked { reach, at, .. } = self.asked.take()?;
        self.next = now + REST.max(now.saturating_sub(at));
        if reach.last {
            join(&mut self.head, text);
            (self.from, self.next, self.loud) = (reach.to, now, true);
            // The draft may already have what comes after it. Then that waits for the next reading.
            let more = self.place.as_ref().is_none_or(|it| it.to < reach.to) && !self.head.is_empty();
            return more.then(|| (self.head.clone(), reach.to));
        }
        // The full stop is only there because the recording ends.
        let text = text.strip_suffix('.').unwrap_or(text);
        (!text.is_empty()).then(|| (self.with_head(text), reach.to))
    }

    pub fn with_head(&self, text: &str) -> String {
        let mut all = self.head.clone();
        join(&mut all, text);
        all
    }

    /// All that was said, for when the draft is gone.
    pub fn all(&self, text: &str) -> String {
        let mut all = self.left.clone();
        join(&mut all, &self.with_head(text));
        all
    }

    /// Finds the words again. Whoever changed them, or wrote on right behind them, keeps them as they are, and only what
    /// is said after them is still to come. Then this is false, and no reading from before counts.
    pub fn follow(&mut self, draft: &TextEdit) -> bool {
        let Some(place) = &mut self.place else { return true };
        if let Some(range) = moved(&place.whole, &draft.text, &place.range) {
            if place.whole != draft.text {
                (place.range, place.whole) = (range, draft.text.clone());
            }
            return true;
        }
        let words = place.whole[place.range.clone()].trim();
        join(&mut self.left, words);
        self.from = place.to;
        self.head.clear();
        (self.place, self.asked) = (None, None);
        false
    }

    /// Puts the words where the ones before them stand, or at the caret. Only after [`follow`](Self::follow).
    pub fn put(&mut self, draft: &mut TextEdit, said: &str, to: usize) {
        let range = if let Some(Place { range, .. }) = self.place.take() {
            let (before, after) = (&draft.text[..range.start], &draft.text[range.end..]);
            let spoken = spaced(before, said, after);
            let whole = format!("{before}{spoken}{after}");
            let end = range.start + spoken.len();
            let behind = draft.anchor == draft.focus && draft.focus == range.end;
            // One step to undo, however often it is read.
            draft.amend_text(whole);
            if behind {
                draft.set_caret(end);
            }
            range.start..end
        } else {
            let (_, caret) = draft.range();
            draft.set_caret(caret);
            let spoken = spaced(&draft.text[..caret], said, &draft.text[caret..]);
            draft.insert(&spoken);
            caret..caret + spoken.len()
        };
        self.place = Some(Place { whole: draft.text.clone(), range, to });
    }

    /// The words in the draft, where they stand.
    pub fn words(&self) -> Option<(&str, Range<usize>)> {
        self.place.as_ref().map(|it| (&it.whole[it.range.clone()], it.range.clone()))
    }

    /// Takes the words out again, unless the user has made them theirs.
    pub fn take_out(&mut self, draft: &mut TextEdit) {
        if self.follow(draft)
            && let Some(Place { range, .. }) = self.place.take()
        {
            let whole = format!("{}{}", &draft.text[..range.start], &draft.text[range.end..]);
            draft.amend_text(whole);
        }
    }
}

/// Where `range` of `old` is in `new`. `None` when something in it or right behind it is different.
pub(super) fn moved(old: &str, new: &str, range: &Range<usize>) -> Option<Range<usize>> {
    if old == new {
        return Some(range.clone());
    }
    let same = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b).count();
    if same > range.end {
        return Some(range.clone());
    }
    let most = old.len().min(new.len()) - same;
    let tail = old.bytes().rev().zip(new.bytes().rev()).take(most).take_while(|(a, b)| a == b).count();
    let behind = old.len() - range.start;
    (tail >= behind).then(|| {
        let start = new.len() - behind;
        start..start + range.len()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_found_again_unless_they_were_changed() {
        let old = "Vor über danach";
        let range = 4..9;
        assert_eq!(&old[range.clone()], "über");
        for (new, found) in [
            (old, Some(4..9)),
            ("Davor über danach", Some(6..11)),
            ("über danach", Some(0..5)),
            ("Vor über dann", Some(4..9)),
            ("Vor üben danach", None),
            ("Vor über, danach", None),
            ("Vor  danach", None),
            ("", None),
        ] {
            assert_eq!(moved(old, new, &range), found, "{new}");
        }
    }
}
