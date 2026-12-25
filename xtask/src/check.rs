//! Everything that has to be right before a pull request, in one command. What is fine takes one line, and of what is
//! wrong only the part that says so is shown. All that was said lies in `check` in Cargo's target folder.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{Context, Result, bail};

use crate::{beitraege, deps, output, root};

/// Lines shown of a step that failed. The rest is in its file.
const SHOWN: usize = 80;

/// `--fast` leaves the tests out. Whatever else is given goes to `cargo test` instead of `--workspace`.
pub fn run(args: &[&str]) -> Result<()> {
    let root = root();
    let fast = args.contains(&"--fast");
    let tests: Vec<&str> = args.iter().copied().filter(|it| *it != "--fast").collect();
    if fast && !tests.is_empty() {
        bail!("--fast runs no tests, so it takes nothing else");
    }
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), |it| root.join(it));
    let logs = target.join("check");
    fs::create_dir_all(&logs).with_context(|| format!("could not create {}", logs.display()))?;

    let mut wrong = Vec::new();
    // These two look only at files Git knows.
    let new = output(&root, "git", &["ls-files", "--others", "--exclude-standard"])?;
    if !new.is_empty() {
        println!("not looked at by contributions, as Git does not know them: {}", new.lines().count());
    }
    for (name, found) in [("contributions", beitraege::run(None)), ("dependencies", deps::verify())] {
        if let Err(error) = found {
            println!("WRONG  {error:#}");
            wrong.push(name);
        }
    }
    let mut step = |name: &'static str, arguments: &[&str], part: fn(&str) -> Vec<&str>| -> Result<bool> {
        let fine = cargo(&root, &logs, name, arguments, part)?;
        if !fine {
            wrong.push(name);
        }
        Ok(fine)
    };
    step("format", &["fmt", "--all", "--check"], unformatted)?;
    let lint = ["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"];
    // What does not compile has no tests to run.
    if step("clippy", &lint, compiler)? && !fast {
        let mut arguments = vec!["test", "--locked", "--no-fail-fast"];
        if tests.is_empty() {
            arguments.push("--workspace");
        }
        arguments.extend(tests);
        step("tests", &arguments, failures)?;
    }
    if !wrong.is_empty() {
        bail!("not right: {}", wrong.join(", "));
    }
    println!("all is right{}", if fast { ", without the tests" } else { "" });
    Ok(())
}

/// Runs Cargo, writes down what it says and shows the `part` of it that matters if it fails.
fn cargo(root: &Path, logs: &Path, name: &str, args: &[&str], part: fn(&str) -> Vec<&str>) -> Result<bool> {
    let log: PathBuf = logs.join(format!("{name}.log"));
    let file = File::create(&log).with_context(|| format!("could not create {}", log.display()))?;
    let began = Instant::now();
    let ended = Command::new("cargo")
        .args(args)
        .current_dir(root)
        .stdout(file.try_clone()?)
        .stderr(file)
        .status()
        .context("could not start cargo")?;
    let took = began.elapsed().as_secs();
    let said = String::from_utf8_lossy(&fs::read(&log)?).into_owned();
    let counted = tests_run(&said).map(|(passed, failed)| format!(", {passed} passed, {failed} failed"));
    let counted = counted.unwrap_or_default();
    if ended.success() {
        println!("{name}: ok, {took} s{counted}");
        return Ok(true);
    }
    println!("WRONG  {name}, {took} s{counted}, all of it in {}", log.display());
    let mut lines = part(&said);
    if lines.is_empty() {
        lines = said.lines().collect();
        lines.drain(..lines.len().saturating_sub(SHOWN / 2));
    }
    for line in lines.iter().take(SHOWN) {
        println!("    {line}");
    }
    if lines.len() > SHOWN {
        println!("    … {} more lines", lines.len() - SHOWN);
    }
    Ok(false)
}

/// The files that are not formatted, each once.
fn unformatted(said: &str) -> Vec<&str> {
    let mut files: Vec<&str> = said.lines().filter(|it| it.starts_with("Diff in ")).collect();
    let place = |line: &str| line.trim_end_matches(|it: char| it.is_ascii_digit() || it == ':').to_owned();
    files.dedup_by_key(|it| place(it));
    files
}

/// The messages of the compiler, each up to its empty line.
fn compiler(said: &str) -> Vec<&str> {
    let mut within = false;
    let mut found = Vec::new();
    for line in said.lines() {
        within =
            line.starts_with("error") || line.starts_with("warning: unused") || within && !line.is_empty();
        if within && !line.starts_with("error: could not compile") {
            found.push(line);
        }
    }
    found
}

/// What the failed tests said, or the compiler if it did not come that far.
fn failures(said: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut within = false;
    for line in said.lines() {
        if line.starts_with("---- ") {
            within = true;
        } else if line == "failures:" || line.starts_with("test result:") {
            within = false;
        }
        if within && !line.is_empty() && !line.starts_with("note: run with `RUST_BACKTRACE") {
            found.push(line);
        }
    }
    if found.is_empty() { compiler(said) } else { found }
}

/// How many tests passed and failed, over all programs.
fn tests_run(said: &str) -> Option<(u32, u32)> {
    let mut all = None;
    for line in said.lines().filter(|it| it.starts_with("test result:")) {
        let before = |what: &str| -> u32 {
            let words = line.split(what).next().unwrap_or_default();
            words.rsplit(' ').find(|it| !it.is_empty()).and_then(|it| it.parse().ok()).unwrap_or_default()
        };
        let (passed, failed) = all.unwrap_or_default();
        all = Some((passed + before(" passed"), failed + before(" failed")));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    const TESTS: &str = "\
   Compiling crucible-kit v0.0.1
test one ... ok
test two ... FAILED

failures:

---- two stdout ----

thread 'two' panicked at src/lib.rs:4:5:
left is not right
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    two

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s

test result: ok. 12 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.02s
";

    #[test]
    fn a_failed_test_says_what_it_said_and_nothing_else() {
        let said = ["---- two stdout ----", "thread 'two' panicked at src/lib.rs:4:5:", "left is not right"];
        assert_eq!(failures(TESTS), said);
        assert_eq!(tests_run(TESTS), Some((13, 1)));
        assert_eq!(tests_run("nothing"), None);
    }

    #[test]
    fn what_does_not_compile_is_shown_without_what_was_built() {
        let said = "\
    Checking crucible-kit v0.0.1
error[E0425]: cannot find value `a` in this scope
 --> src/lib.rs:1:1

error: could not compile `crucible-kit` (lib) due to 1 previous error
";
        let message = ["error[E0425]: cannot find value `a` in this scope", " --> src/lib.rs:1:1"];
        assert_eq!(compiler(said), message);
        assert_eq!(failures(said), message);
    }

    #[test]
    fn a_file_that_is_not_formatted_is_named_once() {
        let said = "Diff in src/a.rs:4:\n-a\n+b\nDiff in src/a.rs:19:\n-a\nDiff in src/b.rs:1:\n";
        assert_eq!(unformatted(said), ["Diff in src/a.rs:4:", "Diff in src/b.rs:1:"]);
    }
}
