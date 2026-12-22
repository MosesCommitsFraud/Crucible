//! What a changed file is for, as far as its path tells.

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
    if is_generated(path) {
        return false;
    }
    let (folders, name) = parts(path);
    let own = path.rsplit('/').next().unwrap_or(path);
    let inside = |all: &[&str]| folders.iter().any(|it| all.contains(&it.as_str()));
    let mut words = name.rsplit('.');
    let (end, before) = (words.next().unwrap_or_default(), words.next());
    let stem = before.map_or(name.as_str(), |_| &name[..name.len() - end.len() - 1]);
    let marks = ["test", "spec", "e2e", "eval", "stories", "test-d", "spec-d"];
    let supports = ["mock", "mocks", "fixture", "fixtures", "stub", "stubs", "fake", "fakes"];
    let marked = before.is_some_and(|it| marks.contains(&it) || supports.contains(&it)) && stem.contains('.');
    let ended = ["_test", "_tests", "_spec"].iter().any(|it| stem.ends_with(it));
    let python = end == "py" && (name.starts_with("test_") || name == "conftest.py");
    let setup = name.starts_with("vitest.setup.") || name.starts_with("jest.setup.");
    marked
        || (before.is_some() && ended)
        || python
        || setup
        || end == "snap"
        || is_class(own)
        || is_support(own)
        || inside(&SUPPORT)
        || inside(&TESTS)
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
            name.get(..word.len()).is_some_and(|it| it[1..] == word[1..] && it.eq_ignore_ascii_case(word));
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
        for path in ["src/queue.ts", "Latest.java", "src/Mockup.ts", "test", "src/contest.rs", "docs/spec.md"]
        {
            assert!(!is_test(path), "{path}");
        }
        assert!(is_generated("Cargo.lock") && is_generated("a/b.min.js") && is_generated("web/app.js.map"));
        assert!(!is_generated("src/map.ts") && !is_test("tests/pnpm-lock.yaml"));
    }
}
