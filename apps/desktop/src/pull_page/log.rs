//! Where in the log of a check it failed.

use std::ops::Range;

/// How many lines are shown at first, and how many around each failure.
const MOST: usize = 60;
const AROUND: usize = 3;
/// How many places are named.
const PLACES: usize = 20;
/// How the daemon marks where a step begins.
const STEP: &str = "── ";

/// The part of a log where it failed.
pub struct Excerpt<'a> {
    pub lines: Vec<&'a str>,
    pub shown: Vec<Range<usize>>,
    /// The step that failed, if the log has steps.
    pub step: Option<&'a str>,
}

const BAD: [&str; 14] = [
    "error",
    "errors",
    "failed",
    "failure",
    "failures",
    "failing",
    "panic",
    "panicked",
    "exception",
    "traceback",
    "assertion",
    "assertionerror",
    "fatal",
    "##[error]",
];

/// Whether a line tells of a failure, and does not say that there was none.
pub fn is_failure(line: &str) -> bool {
    let start = line.trim_start();
    if ['✗', '✕', '×'].iter().any(|it| start.starts_with(*it)) || line.contains("##[error]") {
        return true;
    }
    let words: Vec<String> = line
        .split(|it: char| !it.is_alphanumeric() && it != '_')
        .filter(|it| !it.is_empty())
        .map(str::to_lowercase)
        .collect();
    let none = |it: &str| matches!(it, "0" | "no" | "zero");
    words.iter().enumerate().any(|(at, word)| {
        let bad = BAD.contains(&word.as_str()) || (word == "fail" && line.contains("FAIL"));
        let before = at.checked_sub(1).and_then(|it| words.get(it)).is_some_and(|it| none(it));
        let after = words.get(at + 1).is_some_and(|it| it == "0") && line.contains(':');
        bad && !before && !after
    })
}

/// Only says that it ended, which the lines before explain.
fn is_end(line: &str) -> bool {
    line.contains("Process completed with exit code")
}

impl<'a> Excerpt<'a> {
    pub fn of(log: &'a str) -> Self {
        let mut lines: Vec<&str> = log.lines().collect();
        while lines.last().is_some_and(|it| it.trim().is_empty()) {
            lines.pop();
        }
        let (range, step) = failing_step(&lines);
        let shown = excerpt(&lines, range);
        Self { lines, shown, step }
    }

    /// Whether nothing is left out.
    pub fn is_whole(&self) -> bool {
        self.shown.first().is_none_or(|it| *it == (0..self.lines.len()))
    }

    /// The shown lines, with a mark where others were left out.
    pub fn text(&self) -> String {
        let (mut parts, mut end) = (Vec::new(), 0);
        for range in &self.shown {
            if range.start > end {
                parts.push("…");
            }
            parts.extend(&self.lines[range.clone()]);
            end = range.end;
        }
        if end < self.lines.len() {
            parts.push("…");
        }
        parts.join("\n")
    }

    /// The files of the repository that the failing lines name, in their order, each once.
    pub fn places(&self) -> Vec<(String, Option<u32>)> {
        let mut found: Vec<(String, Option<u32>)> = Vec::new();
        for line in self.shown.iter().flat_map(|it| &self.lines[it.clone()]).filter(|it| is_failure(it)) {
            for place in places(line) {
                if !found.contains(&place) {
                    found.push(place);
                }
            }
        }
        found.truncate(PLACES);
        found
    }
}

/// From where the step began that failed last to its failure, or all where there are no steps.
fn failing_step<'a>(lines: &[&'a str]) -> (Range<usize>, Option<&'a str>) {
    let step = |it: &&str| it.starts_with(STEP) || it.starts_with("##[group]");
    let end = lines.iter().rposition(|it| it.contains("##[error]"));
    let end = end.or_else(|| lines.iter().rposition(|it| is_failure(it))).filter(|_| lines.iter().any(step));
    let Some(end) = end else { return (0..lines.len(), None) };
    let start = lines[..=end].iter().rposition(step);
    let name = start.map(|it| lines[it].trim_start_matches("##[group]").trim_start_matches(STEP).trim());
    (start.unwrap_or(0)..end + 1, name.filter(|it| !it.is_empty()))
}

/// The whole step if it is short, or else the lines around each failure in it.
fn excerpt(lines: &[&str], step: Range<usize>) -> Vec<Range<usize>> {
    if lines.is_empty() {
        return Vec::new();
    }
    if step.len() <= MOST {
        return vec![step];
    }
    let mut shown: Vec<Range<usize>> = Vec::new();
    let mut left = MOST;
    for at in step.clone().filter(|at| is_failure(lines[*at]) && !is_end(lines[*at])) {
        if left == 0 {
            break;
        }
        let (start, end) = (at.saturating_sub(AROUND).max(step.start), (at + AROUND + 1).min(step.end));
        match shown.last_mut().filter(|it| start <= it.end) {
            Some(last) => {
                let grown = end.min(last.end + left).max(last.end);
                left -= grown - last.end;
                last.end = grown;
            }
            None => {
                let taken = (end - start).min(left);
                shown.push(start..start + taken);
                left -= taken;
            }
        }
    }
    if shown.is_empty() {
        shown.push(step.end - MOST..step.end);
    }
    shown
}

/// `path:line` and `path(line,column)` in a line.
fn places(line: &str) -> Vec<(String, Option<u32>)> {
    let ends = |it: char| it.is_whitespace() || "'\"`<>[]=,;".contains(it);
    line.split(ends).filter_map(|it| place(it.trim_start_matches('('))).collect()
}

fn place(word: &str) -> Option<(String, Option<u32>)> {
    // The letter of a drive has a colon too.
    let drive =
        word.as_bytes().get(1) == Some(&b':') && word.as_bytes().get(2).is_some_and(|it| b"\\/".contains(it));
    let skip = if drive { 2 } else { 0 };
    let cut = word[skip..].find([':', '('])? + skip;
    let digits: String = word[cut + 1..].chars().take_while(char::is_ascii_digit).collect();
    let line = digits.parse().ok().filter(|it| *it > 0)?;
    let path = own_path(&word[..cut])?;
    Some((path, Some(line)))
}

/// The path within the repository. Others lead to files that are not in it.
fn own_path(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let mut rest = path.as_str();
    for root in ["/home/runner/work/", "/Users/runner/work/", "/__w/"] {
        if let Some(it) = path.strip_prefix(root) {
            rest = it.splitn(3, '/').nth(2)?;
        }
    }
    if path.get(1..3) == Some(":/") {
        // Hosted runners on Windows check out to `D:/a/<repository>/<repository>/`.
        rest = path.get(3..)?.strip_prefix("a/")?.splitn(3, '/').nth(2)?;
    }
    let rest = rest.trim_start_matches("./");
    let name = rest.rsplit('/').next()?;
    let (stem, kind) = name.rsplit_once('.')?;
    let fits = !stem.is_empty()
        && kind.starts_with(|it: char| it.is_ascii_alphabetic())
        && kind.len() <= 10
        && kind.chars().all(|it| it.is_ascii_alphanumeric());
    let web = ["com", "org", "net", "io", "dev", "app", "local"].contains(&kind.to_lowercase().as_str());
    let outside = rest.starts_with('/') || rest.split('/').any(|it| it == ".." || it == "node_modules");
    let letters = |it: char| it.is_alphanumeric() || "_./@+-".contains(it);
    (fits && !web && !outside && rest.chars().all(letters)).then(|| rest.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ends(it: &Excerpt) -> Vec<(usize, usize)> {
        it.shown.iter().map(|it| (it.start, it.end)).collect()
    }

    #[test]
    fn the_step_that_failed_is_shown_with_what_it_names() {
        let log = "── Install\nadded 0 errors\n── Test\nrunning\n\
                   /home/runner/work/app/app/src/a.ts:12:5 - error TS1: no\nFAIL src/b.rs:7\n── Clean up\nbye\n\n";
        let it = Excerpt::of(log);
        assert_eq!((it.step, ends(&it)), (Some("Test"), vec![(2, 6)]));
        assert_eq!(it.places(), [("src/a.ts".to_owned(), Some(12)), ("src/b.rs".to_owned(), Some(7))]);
        assert!(!it.is_whole() && it.text().starts_with("…\n── Test") && it.text().ends_with("\n…"));
    }

    #[test]
    fn a_long_log_is_cut_around_its_failures() {
        let line = |at: usize| match at {
            20 | 22 => "error: broken".to_owned(),
            90 => "Failures: 0".to_owned(),
            _ => format!("line {at}"),
        };
        let log = (0..100).map(line).collect::<Vec<_>>().join("\n");
        assert_eq!(ends(&Excerpt::of(&log)), [(17, 26)]);
        let quiet = (0..100).map(|it| format!("line {it}")).collect::<Vec<_>>().join("\n");
        assert_eq!(ends(&Excerpt::of(&quiet)), [(40, 100)]);
        assert!(Excerpt::of("one\ntwo").is_whole() && Excerpt::of("").is_whole());
    }

    #[test]
    fn only_files_of_the_repository_are_named() {
        assert_eq!(place(r"D:\a\app\app\src\main.rs:3:1"), Some(("src/main.rs".into(), Some(3))));
        assert_eq!(place("src/index.ts(4,2):"), Some(("src/index.ts".into(), Some(4))));
        for other in
            ["/usr/lib/x.so:1", "node_modules/a/b.js:1", "crates.io:443", r"C:\Windows\x.dll:1", "12:30"]
        {
            assert_eq!(place(other), None, "{other}");
        }
    }
}
