//! The code of a line with its colours, the words that changed in it, and what is looked for.

use std::ops::Range;

use rune::{El, Span, TextHighlight, rich};
use rune_kit::diff::{DiffState, LineRef, Mark};

use super::Paper;

/// Longer lines are cut there, such as those of a minified file.
const LONGEST: usize = 4096;
/// Tabs reach to the next multiple of this.
const TAB: usize = 2;

/// Text as it is drawn: every tab is followed by spaces up to its stop, which are not copied.
#[derive(Default)]
struct Drawn {
    text: String,
    /// Without the mark of a cut.
    end: usize,
    /// After which byte of the original spaces were added, and how many there are up to there.
    added: Vec<(usize, usize)>,
    spaces: Vec<Range<usize>>,
}

impl Drawn {
    fn new(line: &str) -> Self {
        let line_end = line.floor_char_boundary(LONGEST);
        let mut drawn = Self::default();
        drawn.text.reserve(line_end);
        let (mut column, mut sum) = (0, 0);
        for (at, letter) in line[..line_end].char_indices() {
            drawn.text.push(letter);
            column += 1;
            if letter == '\t' {
                let more = (TAB - column % TAB) % TAB;
                let from = drawn.text.len();
                drawn.text.extend(std::iter::repeat_n(' ', more));
                (column, sum) = (column + more, sum + more);
                drawn.added.push((at, sum));
                drawn.spaces.extend((more > 0).then_some(from..from + more));
            }
        }
        drawn.end = drawn.text.len();
        if line_end < line.len() {
            drawn.spaces.push(drawn.end..drawn.end + '…'.len_utf8());
            drawn.text.push('…');
        }
        drawn
    }

    /// Where a place of the original is now.
    fn place(&self, at: usize) -> usize {
        let before = self.added.partition_point(|it| it.0 < at);
        let added = before.checked_sub(1).map_or(0, |it| self.added[it].1);
        self.text.floor_char_boundary((at + added).min(self.end))
    }

    fn range(&self, of: &Range<usize>) -> Option<Range<usize>> {
        let range = self.place(of.start)..self.place(of.end);
        (range.start < range.end).then_some(range)
    }
}

/// How high the code is within this width, in lines.
pub(crate) fn lines(text: &str, paper: &Paper, width: f32) -> f32 {
    let most = text.len() + text.matches('\t').count() * (TAB - 1);
    if !paper.wrap || most as f32 * paper.ch < width {
        return 1.0;
    }
    let high = rune::text::measure(&Drawn::new(text).text, &[], paper.font, Some(width)).1;
    (high / paper.high).round().max(1.0)
}

/// What there is to say about a line besides its text.
pub(crate) struct Marked<'a> {
    pub words: &'a [Range<usize>],
    pub word: rune::Color,
    pub found: Vec<(Range<usize>, Mark)>,
    /// Whether it can be copied.
    pub copied: bool,
}

pub(crate) fn code(
    diff: &DiffState,
    file: usize,
    at: LineRef,
    text: &str,
    marked: Marked,
    paper: &Paper,
) -> El {
    let drawn = Drawn::new(text);
    let runs = diff.line_highlights(file, at, text).runs;
    let spans = runs.iter().filter_map(|(range, paint)| {
        let range = drawn.range(range)?;
        Some(Span::new(range.start, range.end).color(paper.syntax.paint(*paint)))
    });
    let spans = spans.collect::<Vec<_>>();
    let words = marked.words.iter().filter_map(|it| drawn.range(it));
    let words = words.map(|it| TextHighlight::new(it, marked.word).radius(3.0));
    let found = marked
        .found
        .iter()
        .filter_map(|(range, mark)| Some(paper.found.highlight(drawn.range(range)?, *mark == Mark::Active)));
    let highlights = words.chain(found).collect::<Vec<_>>();
    let code = rich(drawn.text, spans).key("text").font(paper.font).color(paper.shades.text);
    let code = if highlights.is_empty() { code } else { code.text_highlights(highlights) };
    let code = if paper.wrap { code.w_full().wrap_anywhere() } else { code.nowrap() };
    if !marked.copied {
        return code;
    }
    let code = code.selectable(true).selection_color(paper.selection);
    drawn.spaces.into_iter().fold(code, |code, it| code.uncopied(it))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_reach_their_stops_and_marks_go_along() {
        let drawn = Drawn::new("\ta\tbc\td");
        assert_eq!(drawn.text, "\t a\tbc\t d");
        assert_eq!(drawn.range(&(1..2)), Some(2..3));
        assert_eq!(drawn.range(&(3..5)), Some(4..6));
        assert_eq!(drawn.range(&(6..7)), Some(8..9));
        assert_eq!(drawn.spaces, [1..2, 7..8]);
        assert_eq!(drawn.range(&(7..9)), None);
    }

    #[test]
    fn an_endless_line_is_cut() {
        let drawn = Drawn::new(&"ä".repeat(LONGEST));
        assert!(drawn.text.ends_with('…') && drawn.text.len() <= LONGEST + 3);
        assert_eq!(drawn.range(&(LONGEST + 1..LONGEST + 9)), None);
    }
}
