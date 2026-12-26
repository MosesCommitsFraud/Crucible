//! The order in which changed files are read best: what others build on first, tests after what they test, what a
//! program wrote last. Files of one folder stay together, so that a tree lists them in the same order.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use rune_kit::diff::{FileDiff, LineKind};

/// Endings that an import may leave out. The longer ones first.
const MODULES: [&str; 8] = [".mts", ".cts", ".mjs", ".cjs", ".tsx", ".jsx", ".ts", ".js"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tier {
    Source,
    Test,
    Generated,
}

/// The places of the files in `files`, in the order to show them.
pub(crate) fn order(files: &[FileDiff]) -> Vec<usize> {
    let paths: Vec<&str> = files.iter().map(FileDiff::path).collect();
    let of = |tier: Tier| {
        let mut all: Vec<usize> = (0..paths.len()).filter(|it| self::tier(paths[*it]) == tier).collect();
        all.sort_by_key(|it| paths[*it]);
        all
    };
    let source = by_imports(files, &paths, of(Tier::Source));
    let stems: Vec<&str> = source.iter().map(|it| stem(paths[*it])).collect();
    let mut tests = of(Tier::Test);
    tests.sort_by_key(|it| tested(paths[*it], &stems).unwrap_or(usize::MAX));
    let all = source.iter().copied().chain(tests).chain(of(Tier::Generated)).collect();
    like_a_tree(&paths, all)
}

fn tier(path: &str) -> Tier {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let inside = |all: &[&str]| folder.split('/').any(|it| all.contains(&it));
    if crate::kinds::is_generated(path)
        || name.ends_with(".snap")
        || inside(&["__snapshots__", "dist", "build", "vendor"])
    {
        Tier::Generated
    } else if name.contains(".test.") || name.contains(".spec.") || inside(&["__tests__", "tests", "test"]) {
        Tier::Test
    } else {
        Tier::Source
    }
}

/// Without its ending.
fn stem(path: &str) -> &str {
    path.rfind('.').filter(|dot| path.rfind('/').is_none_or(|it| *dot > it)).map_or(path, |it| &path[..it])
}

fn module(path: &str) -> &str {
    MODULES.iter().find_map(|it| path.strip_suffix(it)).unwrap_or(path)
}

/// `a.logic.test.ts` tests `a.logic.ts`, and `a.browser.test.ts` tests `a.ts`: the longest name that fits, best one
/// from the same folder.
fn tested(path: &str, sources: &[&str]) -> Option<usize> {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let name = [".test.", ".spec."].iter().find_map(|it| name.find(it)).map_or(name, |at| &name[..at]);
    let names =
        || std::iter::successors(Some(name), |it| it.rfind('.').filter(|dot| *dot > 0).map(|dot| &it[..dot]));
    let find = |name: &str, near: bool| {
        sources.iter().position(|it| {
            let (beside, own) = it.rsplit_once('/').unwrap_or(("", it));
            own == name && (!near || beside == folder)
        })
    };
    names().find_map(|it| find(it, true)).or_else(|| names().find_map(|it| find(it, false)))
}

/// What is imported comes before what imports it.
fn by_imports(files: &[FileDiff], paths: &[&str], sorted: Vec<usize>) -> Vec<usize> {
    let modules: HashMap<&str, usize> =
        sorted.iter().enumerate().map(|(at, file)| (module(paths[*file]), at)).collect();
    let last = |path: &str| path.rsplit('/').next().unwrap_or(path).to_owned();
    let mut names: HashMap<String, Option<usize>> = HashMap::new();
    for (at, file) in sorted.iter().enumerate() {
        names.entry(last(module(paths[*file]))).and_modify(|it| *it = None).or_insert(Some(at));
    }
    let mut missing = vec![0; sorted.len()];
    let mut needed_by = vec![Vec::new(); sorted.len()];
    for (at, file) in sorted.iter().enumerate() {
        let lines = files[*file].hunks.iter().flat_map(|it| &it.lines);
        let mut needs = HashSet::new();
        for line in lines.filter(|it| it.kind != LineKind::Context) {
            for name in imports(&line.text) {
                let near = name.starts_with('.');
                let Some(path) = (if near { beside(paths[*file], name) } else { Some(name.to_owned()) })
                else {
                    continue;
                };
                let path = module(&path);
                let found =
                    modules.get(path).or_else(|| modules.get(format!("{path}/index").as_str())).copied();
                let far = || names.get(&last(path)).copied().flatten();
                needs.extend(found.or_else(|| if near { None } else { far() }).filter(|it| *it != at));
            }
        }
        missing[at] = needs.len();
        needs.into_iter().for_each(|it| needed_by[it].push(at));
    }
    let mut ready: BinaryHeap<_> = (0..sorted.len()).filter(|it| missing[*it] == 0).map(Reverse).collect();
    let mut done = vec![false; sorted.len()];
    let mut order = Vec::with_capacity(sorted.len());
    // Where files import each other, the first of them has to begin.
    while let Some(at) = ready.pop().map(|it| it.0).or_else(|| done.iter().position(|it| !it)) {
        if std::mem::replace(&mut done[at], true) {
            continue;
        }
        order.push(sorted[at]);
        for it in &needed_by[at] {
            missing[*it] -= 1;
            if missing[*it] == 0 && !done[*it] {
                ready.push(Reverse(*it));
            }
        }
    }
    order
}

/// What a line names after `from`, `import` or `require(`.
fn imports(line: &str) -> impl Iterator<Item = &str> {
    let words = ["from", "import", "require"].into_iter();
    words.flat_map(move |word| line.match_indices(word)).filter_map(move |(at, word)| {
        let within = |it: char| it.is_alphanumeric() || it == '_';
        let rest = &line[at + word.len()..];
        if line[..at].ends_with(within) || rest.starts_with(within) {
            return None;
        }
        let rest = rest.trim_start().trim_start_matches('(').trim_start();
        let quote = rest.chars().next().filter(|it| matches!(it, '"' | '\''))?;
        let name = rest[1..].split(quote).next()?.split('?').next()?;
        (!name.is_empty()).then_some(name)
    })
}

/// Where a path like `../a` leads from a file.
fn beside(file: &str, name: &str) -> Option<String> {
    let mut parts: Vec<&str> = file.split('/').collect();
    parts.pop();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(if parts.is_empty() { "index".into() } else { parts.join("/") })
}

/// Keeps the files of a folder together, where the first of them is.
fn like_a_tree(paths: &[&str], mut order: Vec<usize>) -> Vec<usize> {
    let first = first_places(order.iter().map(|it| paths[*it]));
    order.sort_by_cached_key(|it| {
        let path = paths[*it];
        let folders = path.match_indices('/').map(|it| &path[..it.0]);
        folders.chain([path]).map(|it| first.get(it).copied().unwrap_or_default()).collect::<Vec<_>>()
    });
    order
}

/// Where each file, and each folder with one of its files, is first met.
pub(crate) fn first_places<'a>(paths: impl Iterator<Item = &'a str>) -> HashMap<&'a str, usize> {
    let mut places = HashMap::new();
    for (at, path) in paths.enumerate() {
        for end in path.match_indices('/').map(|it| it.0).chain([path.len()]) {
            places.entry(&path[..end]).or_insert(at);
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use rune_kit::diff::parse_folded;

    use super::{imports, order};

    #[test]
    fn a_name_that_holds_the_word_hides_no_import() {
        let named = |line| imports(line).collect::<Vec<_>>();
        assert_eq!(named("import { fromRow } from './row';"), ["./row"]);
        assert_eq!(named("const important = require('./tide')"), ["./tide"]);
        assert_eq!(named("import './one';"), ["./one"]);
        assert!(named("let from = 'here';").is_empty());
    }

    #[test]
    fn what_others_build_on_comes_first() {
        let file = |path: &str, line: &str| {
            format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1,2 @@\n a\n+{line}\n")
        };
        let patch = [
            file("Cargo.lock", ""),
            file("src/app.ts", "import { queue } from './sync/queue';"),
            file("src/queue.test.ts", ""),
            file("src/sync/queue.ts", "import { store } from \"../store\";"),
            file("src/store.ts", ""),
            file("a/one.ts", "import './two';"),
            file("a/two.ts", "import './one';"),
        ];
        let files = parse_folded(&patch.concat(), 3);
        let sorted: Vec<_> = order(&files).into_iter().map(|it| files[it].path()).collect();
        let wanted = [
            "src/store.ts",
            "src/sync/queue.ts",
            "src/app.ts",
            "src/queue.test.ts",
            "a/one.ts",
            "a/two.ts",
            "Cargo.lock",
        ];
        assert_eq!(sorted, wanted);
    }
}
