//! Which files the user has seen. A file counts as seen only as it was then.

use std::collections::HashSet;

use crate::Review;

/// Older ones are forgotten.
const MOST: usize = 2000;

/// One number for each file in the patch, which changes with anything in it.
pub fn prints(patch: &str) -> Vec<u64> {
    // Within a file every line has a sign or a space before it.
    let starts = patch.match_indices("diff --git ").map(|it| it.0);
    let mut starts: Vec<_> =
        starts.filter(|it| *it == 0 || patch.as_bytes()[it - 1] == b'\n').chain([patch.len()]).collect();
    starts.dedup();
    starts.windows(2).map(|it| print(&patch[it[0]..it[1]])).collect()
}

/// FNV-1a, because this is kept and has to be the same in every version.
fn print(file: &str) -> u64 {
    file.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, it| (hash ^ u64::from(it)).wrapping_mul(0x0100_0000_01b3))
}

impl Review {
    pub fn viewed(&self) -> &[u64] {
        &self.viewed
    }

    /// What each file that is shown is now.
    pub fn prints(&self) -> &[u64] {
        &self.prints
    }

    pub fn set_viewed(&mut self, viewed: Vec<u64>) {
        self.viewed = viewed;
    }

    pub(crate) fn is_viewed(&self, file: usize) -> bool {
        self.prints.get(file).is_some_and(|it| self.viewed.contains(it))
    }

    /// How many of the files that are shown.
    pub(crate) fn count_viewed(&self) -> usize {
        let viewed: HashSet<_> = self.viewed.iter().collect();
        self.prints.iter().filter(|it| viewed.contains(it)).count()
    }

    /// What was seen makes room for the rest.
    pub(crate) fn view(&mut self, file: usize, viewed: bool) {
        let Some(print) = self.prints.get(file).copied() else { return };
        self.viewed.retain(|it| *it != print);
        if viewed {
            self.viewed.push(print);
            let old = self.viewed.len().saturating_sub(MOST);
            self.viewed.drain(..old);
        }
        self.diff.set_collapsed(file, viewed);
    }
}
