//! What a pull request changes, as Git writes it.

use crucible_proto::Changes;

/// How much of it goes to the window, in bytes.
const MOST: usize = 4_000_000;

/// A very large one ends after a whole file.
pub fn bounded(patch: String) -> Changes {
    if patch.len() <= MOST {
        return Changes { patch, ..Changes::default() };
    }
    // Where the last file begins that starts within the bound.
    let starts = patch.match_indices("\ndiff --git ").map(|(at, _)| at + 1);
    let end = starts.take_while(|it| *it <= MOST).last().unwrap_or(0);
    Changes { patch: patch[..end].to_owned(), cut: true, ..Changes::default() }
}

/// One file of it, as a server lists it.
#[derive(Default)]
pub struct File<'a> {
    pub old: &'a str,
    pub new: &'a str,
    pub made: bool,
    pub deleted: bool,
    /// The mode of a file that was made or deleted.
    pub mode: &'a str,
    /// Its sections, from the first `@@` on.
    pub sections: &'a str,
}

impl File<'_> {
    pub fn write(&self, patch: &mut String) {
        let mode = if self.mode.is_empty() { "100644" } else { self.mode };
        patch.push_str(&format!("diff --git a/{} b/{}\n", self.old, self.new));
        if self.made {
            patch.push_str(&format!("new file mode {mode}\n"));
        } else if self.deleted {
            patch.push_str(&format!("deleted file mode {mode}\n"));
        } else if self.old != self.new {
            patch.push_str(&format!("rename from {}\nrename to {}\n", self.old, self.new));
        }
        if self.sections.is_empty() {
            return;
        }
        let side = |none: bool, letter: &str, path: &str| {
            if none { "/dev/null".to_owned() } else { format!("{letter}/{path}") }
        };
        let (old, new) = (side(self.made, "a", self.old), side(self.deleted, "b", self.new));
        patch.push_str(&format!("--- {old}\n+++ {new}\n{}", self.sections));
        if !self.sections.ends_with('\n') {
            patch.push('\n');
        }
    }
}

/// Where a line is on both sides, for a file as it is called now or was before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub old_path: String,
    pub new_path: String,
    pub old: Option<u32>,
    pub new: Option<u32>,
}

/// Finds the line `number` of a file, counted as before the change if it was `removed`.
pub fn line(patch: &str, path: &str, removed: bool, number: u32) -> Option<Line> {
    let (mut old_path, mut new_path) = (String::new(), String::new());
    let read = |name: &str, side: &str| {
        let name = crucible_git::header_path(name).unwrap_or_else(|| name.to_owned());
        name.strip_prefix(side).map(str::to_owned).unwrap_or(name)
    };
    let (mut old, mut new) = (0, 0);
    // How many lines of the section are left on each side, since a line may look like the head of a file.
    let mut left = (0, 0);
    for line in patch.lines() {
        if left == (0, 0) {
            if let Some(it) = line.strip_prefix("--- ") {
                old_path = read(it, "a/");
            } else if let Some(it) = line.strip_prefix("+++ ") {
                new_path = read(it, "b/");
            } else if let Some((before, after)) = section(line) {
                (old, new, left) = (before.0, after.0, (before.1, after.1));
            }
            continue;
        }
        let (of_old, of_new) = match line.as_bytes().first() {
            Some(b'+') => (false, true),
            Some(b'-') => (true, false),
            Some(b'\\') => continue,
            _ => (true, true),
        };
        let found = if removed {
            of_old && old == number && old_path == path
        } else {
            of_new && new == number && new_path == path
        };
        if found {
            let named = |it: &str, other: &str| if it == "/dev/null" { other } else { it }.to_owned();
            return Some(Line {
                old_path: named(&old_path, &new_path),
                new_path: named(&new_path, &old_path),
                old: of_old.then_some(old),
                new: of_new.then_some(new),
            });
        }
        if of_old {
            (old, left.0) = (old + 1, left.0.saturating_sub(1));
        }
        if of_new {
            (new, left.1) = (new + 1, left.1.saturating_sub(1));
        }
    }
    None
}

/// The first line and the length of both sides, from `@@ -1,2 +3,4 @@`.
fn section(line: &str) -> Option<((u32, u32), (u32, u32))> {
    let mut sides = line.strip_prefix("@@ -")?.split(" @@").next()?.split(" +");
    let read = |side: &str| {
        let (start, length) = side.split_once(',').unwrap_or((side, "1"));
        Some((start.parse().ok()?, length.parse().ok()?))
    };
    Some((read(sides.next()?)?, read(sides.next()?)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "diff --git a/a.rs b/b.rs\nrename from a.rs\nrename to b.rs\n--- a/a.rs\n+++ b/b.rs\n\
                         @@ -3,3 +3,3 @@ fn main()\n same\n--- old\n+new\n last\n\
                         diff --git a/c.rs b/c.rs\nnew file mode 100644\n--- /dev/null\n+++ b/c.rs\n@@ -0,0 +1 @@\n+one\n";

    #[test]
    fn a_line_is_found_on_both_sides() {
        let at = |path: &str, removed, number| line(PATCH, path, removed, number).map(|it| (it.old, it.new));
        assert_eq!(at("b.rs", false, 3), Some((Some(3), Some(3))));
        assert_eq!(at("b.rs", false, 4), Some((None, Some(4))));
        assert_eq!(at("a.rs", true, 4), Some((Some(4), None)));
        assert_eq!(at("b.rs", false, 5), Some((Some(5), Some(5))));
        assert_eq!(at("b.rs", false, 9), None);
        // As Git writes a path with a space and one with other letters.
        let patch = "--- a/my file.txt\t\n+++ b/my file.txt\t\n@@ -1 +1 @@\n-a\n+b\n\
                     --- /dev/null\n+++ \"b/\\303\\274 \\\"x\\\".txt\"\n@@ -0,0 +1 @@\n+one\n";
        assert_eq!(line(patch, "my file.txt", true, 1).unwrap().new_path, "my file.txt");
        assert_eq!(line(patch, "ü \"x\".txt", false, 1).unwrap().old_path, "ü \"x\".txt");
        let made = line(PATCH, "c.rs", false, 1).unwrap();
        assert_eq!((made.old_path.as_str(), made.new_path.as_str(), made.old), ("c.rs", "c.rs", None));
    }

    #[test]
    fn a_file_is_written_as_git_writes_it() {
        let mut patch = String::new();
        File { old: "a.rs", new: "b.rs", sections: "@@ -1 +1 @@\n-a\n+b", ..File::default() }
            .write(&mut patch);
        File { old: "c.rs", new: "c.rs", made: true, sections: "@@ -0,0 +1 @@\n+one\n", ..File::default() }
            .write(&mut patch);
        assert_eq!(
            patch,
            "diff --git a/a.rs b/b.rs\nrename from a.rs\nrename to b.rs\n--- a/a.rs\n+++ b/b.rs\n\
             @@ -1 +1 @@\n-a\n+b\ndiff --git a/c.rs b/c.rs\nnew file mode 100644\n--- /dev/null\n+++ b/c.rs\n\
             @@ -0,0 +1 @@\n+one\n"
        );
    }

    #[test]
    fn a_very_large_one_ends_after_a_whole_file() {
        let file = format!("diff --git a/a b/a\n{}\n", "+x\n".repeat(MOST / 6));
        let cut = bounded(file.repeat(3));
        assert!(cut.cut && cut.patch.len() < MOST && cut.patch.ends_with("+x\n\n"));
        assert!(!bounded(file).cut);
    }
}
