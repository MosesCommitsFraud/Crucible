//! What a changed file is for, as far as its path tells.

/// The lines added and taken away in files of each [`Kind`], in its order.
pub type Kinds = [(u64, u64); 5];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Code,
    Tests,
    /// What only tests need, or what they left.
    Mocks,
    Generated,
    Docs,
}

/// Folders and names that hold what tests need or what they left.
const SUPPORT: [&str; 10] = [
    "__fixtures__",
    "__mocks__",
    "__snapshots__",
    "fakes",
    "fixture",
    "fixtures",
    "mock",
    "mocks",
    "stubs",
    "testdata",
];
const TESTS: [&str; 9] =
    ["__tests__", "__test__", "cypress", "e2e", "evals", "spec", "specs", "test", "tests"];
const MADE: [&str; 3] = ["__generated__", "_generated", "generated"];
const LOCKS: [&str; 20] = [
    "bun.lock",
    "bun.lockb",
    "cargo.lock",
    "composer.lock",
    "deno.lock",
    "flake.lock",
    "gemfile.lock",
    "go.sum",
    "gradle.lockfile",
    "mix.lock",
    "npm-shrinkwrap.json",
    "package-lock.json",
    "packages.lock.json",
    "pipfile.lock",
    "pnpm-lock.yaml",
    "podfile.lock",
    "poetry.lock",
    "pubspec.lock",
    "uv.lock",
    "yarn.lock",
];
/// Languages whose test classes are named like `FooTest`.
const CLASSES: [&str; 9] = ["java", "kt", "kts", "scala", "groovy", "cs", "php", "swift", "m"];

/// Written by a program: locks, builds and the like.
pub(crate) fn is_generated(path: &str) -> bool {
    let (folders, name) = parts(path);
    let ends = [".g.dart", ".pb.go", "_pb2.py", "_pb2_grpc.py", ".pb.cc", ".pb.h", ".min.js", ".min.css"];
    LOCKS.contains(&name.as_str())
        || name.contains(".generated.")
        || name.contains(".gen.")
        || (name.ends_with(".map")
            && [".js", ".mjs", ".cjs", ".jsx", ".ts", ".mts", ".cts", ".css"]
                .iter()
                .any(|it| name.trim_end_matches(".map").ends_with(it)))
        || ends.iter().any(|it| name.ends_with(it))
        || folders.iter().any(|it| MADE.contains(&it.as_str()))
}

/// A test, or something that only tests need.
pub(crate) fn is_test(path: &str) -> bool {
    matches!(kind(path), Kind::Tests | Kind::Mocks)
}

pub(crate) fn kind(path: &str) -> Kind {
    if is_generated(path) {
        return Kind::Generated;
    }
    let (folders, name) = parts(path);
    let own = path.rsplit('/').next().unwrap_or(path);
    let inside = |all: &[&str]| folders.iter().any(|it| all.contains(&it.as_str()));
    let mut words = name.rsplit('.');
    let (end, before) = (words.next().unwrap_or_default(), words.next());
    let stem = before.map_or(name.as_str(), |_| &name[..name.len() - end.len() - 1]);
    let marked = |all: &[&str]| before.is_some_and(|it| all.contains(&it)) && stem.contains('.');
    let supports = ["mock", "mocks", "fixture", "fixtures", "stub", "stubs", "fake", "fakes"];
    if marked(&supports) || end == "snap" || is_support(own) || inside(&SUPPORT) {
        return Kind::Mocks;
    }
    let ended = before.is_some() && ["_test", "_tests", "_spec"].iter().any(|it| stem.ends_with(it));
    let python = end == "py" && (name.starts_with("test_") || name == "conftest.py");
    let setup = name.starts_with("vitest.setup.") || name.starts_with("jest.setup.");
    let tests = ["test", "spec", "e2e", "eval", "stories", "test-d", "spec-d"];
    if marked(&tests) || ended || python || setup || is_class(own) || inside(&TESTS) {
        return Kind::Tests;
    }
    // Some plain texts are read by programs.
    let read = ["cmakelists", "robots", "llms"].contains(&stem)
        || stem.starts_with("requirements")
        || stem.starts_with("constraints");
    let prose = ["md", "mdx", "markdown", "rst", "adoc"].contains(&end) || end == "txt" && !read;
    if before.is_some() && prose { Kind::Docs } else { Kind::Code }
}

/// `FooTest.java` is a test, `Latest.java` is not.
fn is_class(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(stem, end)| {
        CLASSES.contains(&end) && ["Test", "Tests", "Spec"].iter().any(|it| stem.ends_with(it))
    })
}

/// `MockClock.ts` helps a test, `Mockup.ts` does not.
fn is_support(name: &str) -> bool {
    ["mock", "fixture", "stub", "fake"].iter().any(|word| {
        let head =
            name.get(..word.len()).is_some_and(|it| it.eq_ignore_ascii_case(word) && it[1..] == word[1..]);
        let rest = if head { &name[word.len()..] } else { return false };
        let ends =
            |it: &str| it.chars().next().is_none_or(|it| "-_.".contains(it) || it.is_ascii_uppercase());
        ends(rest) || rest.strip_prefix('s').is_some_and(ends)
    })
}

/// The folders and the name, in small letters. Git separates them with `/` on every system.
fn parts(path: &str) -> (Vec<String>, String) {
    let mut parts: Vec<_> = path.split('/').map(str::to_lowercase).collect();
    let name = parts.pop().unwrap_or_default();
    (parts, name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tests_are_told_by_their_path() {
        for path in [
            "src/queue.test.ts",
            "tests/sync.rs",
            "a/queue_test.go",
            "test_queue.py",
            "FooTest.java",
            "ui/__snapshots__/a.snap",
            "src/MockClock.ts",
            "src/mocks.ts",
            "src/user.fixture.json",
            "vitest.setup.ts",
        ] {
            assert!(is_test(path), "{path}");
        }
        for path in [
            "src/queue.ts",
            "Latest.java",
            "src/Mockup.ts",
            "test",
            "src/contest.rs",
            "docs/spec.md",
            // The first letter takes more than one byte.
            "docs/übersicht.md",
            "Öffnen.tsx",
            "файл.rs",
        ] {
            assert!(!is_test(path), "{path}");
        }
        assert!(is_generated("Cargo.lock") && is_generated("a/b.min.js") && is_generated("web/app.js.map"));
        assert!(["src/__mocks__/a.ts", "a.snap"].iter().all(|it| kind(it) == Kind::Mocks));
        assert!(["docs/plan.md", "NOTES.txt"].iter().all(|it| kind(it) == Kind::Docs));
        assert!(["requirements-dev.txt", "md", "src/a.rs"].iter().all(|it| kind(it) == Kind::Code));
        assert!(!is_generated("src/map.ts") && !is_test("tests/pnpm-lock.yaml"));
    }
}
