//! Leaves out what differs only in spaces, for changes that whoever sent them cannot send without it.

use rune_kit::diff::{FileDiff, Hunk, Line, LineKind, Side, pair_lines};

pub(crate) fn hide(file: &mut FileDiff) {
    for hunk in &mut file.hunks {
        if let Some(lines) = without(hunk) {
            hunk.lines = lines;
        }
    }
    pair_lines(&mut file.hunks);
}

/// The lines of both sides, compared again without their spaces. `None` if they cannot be compared.
fn without(hunk: &Hunk) -> Option<Vec<Line>> {
    let on = |side| hunk.lines.iter().filter(|it| it.number(side).is_some()).collect::<Vec<_>>();
    let (old, new) = (on(Side::Old), on(Side::New));
    let bare = |lines: &[&Line]| {
        let lines = lines.iter().map(|it| it.text.split_whitespace().chain(["\n"]).collect::<String>());
        lines.collect::<String>()
    };
    let same = |old: &Line, new: &Line| {
        let mut line = new.clone();
        (line.kind, line.old, line.pair) = (LineKind::Context, old.old, None);
        line.changes.clear();
        line
    };
    let only = |line: &Line, kind| {
        let mut line = line.clone();
        line.kind = kind;
        match kind {
            LineKind::Added => line.old = None,
            _ => line.new = None,
        }
        line
    };
    let compared = FileDiff::from_texts_with_context("", &bare(&old), &bare(&new), u32::MAX);
    if compared.binary {
        return None;
    }
    if compared.hunks.is_empty() {
        return Some(old.iter().zip(&new).map(|(old, new)| same(old, new)).collect());
    }
    let at =
        |lines: &[&Line], number: Option<u32>| lines.get(number?.checked_sub(1)? as usize).copied().cloned();
    let lines = compared.hunks.iter().flat_map(|it| &it.lines).map(|it| {
        Some(match it.kind {
            LineKind::Context => same(&at(&old, it.old)?, &at(&new, it.new)?),
            LineKind::Added => only(&at(&new, it.new)?, LineKind::Added),
            LineKind::Removed => only(&at(&old, it.old)?, LineKind::Removed),
        })
    });
    lines.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune_kit::diff;

    fn shown(patch: &str) -> Vec<(char, String, Option<u32>, Option<u32>)> {
        let mut files = diff::parse(patch);
        hide(&mut files[0]);
        let sign = |kind| match kind {
            LineKind::Context => ' ',
            LineKind::Added => '+',
            LineKind::Removed => '-',
        };
        let lines = files[0].hunks.iter().flat_map(|it| &it.lines);
        lines.map(|it| (sign(it.kind), it.text.clone(), it.old, it.new)).collect()
    }

    #[test]
    fn lines_that_differ_in_spaces_are_unchanged() {
        let head = "diff --git a/f b/f\n--- a/f\n+++ b/f\n";
        let found = shown(&format!("{head}@@ -4,3 +4,4 @@\n a\n-b(1,2)\n-c\n+  b(1, 2)\n+d\n+\n"));
        let line = |sign, text: &str, old, new| (sign, text.to_owned(), old, new);
        let expected = [
            line(' ', "a", Some(4), Some(4)),
            line(' ', "  b(1, 2)", Some(5), Some(5)),
            line('-', "c", Some(6), None),
            line('+', "d", None, Some(6)),
            line('+', "", None, Some(7)),
        ];
        assert_eq!(found, expected);
        // Nothing else is left.
        let found = shown(&format!("{head}@@ -1,2 +1,2 @@\n-\ta\n-b\n+    a\n+b \n"));
        assert!(found.iter().all(|it| it.0 == ' ') && found.len() == 2, "{found:?}");
    }
}
