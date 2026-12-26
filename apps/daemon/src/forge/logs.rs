//! The logs of checks, cut down to what says why one failed.

use std::path::Path;

use crucible_forge::Forge;
use crucible_proto::{Failure, FailureKind, Reason};

use super::{gh, refusal};

/// How many lines of a log anybody gets, the last ones.
const LINES: usize = 400;
/// What `gh` calls the step of a line where it cannot tell which one it is. It then takes every line for one of a
/// step that failed.
const NO_STEP: &str = "UNKNOWN STEP";
/// Begins the lines of a step.
const STEP: &str = "##[group]Run ";
/// What comes after that belongs to no step that failed by itself.
const CLEANUP: &str = "Post job cleanup.";
const ERROR: &str = "##[error]";

/// Who reads a log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    User,
    /// Pays for every line, so it does not get the tests that passed.
    Agent,
}

/// The failed steps of a job of GitHub Actions, or all of it if none failed.
pub async fn log(folder: &Path, url: &str, reader: Reader) -> Result<String, Failure> {
    if let Some(it) = Forge::of(folder).await {
        let said = it.log(url).await?;
        return Ok(match reader {
            Reader::User => said,
            Reader::Agent => last(without_passed(said.lines().map(str::to_owned).collect())),
        });
    }
    let job = job(url).ok_or(Reason::NoLog)?;
    let failed = match told(folder, &["run", "view", "--job", job, "--log-failed"]).await? {
        // Other jobs of the run are not done yet. This one may be, and its own log is there then.
        Err(why) if why.contains("still in progress") => {
            let said = whole(folder, job).await?.map_err(|_| refusal(&why))?;
            return Ok(last(readable(&said, Lines::Bare, reader)));
        }
        said => said.map_err(|why| refusal(&why))?,
    };
    if !failed.trim().is_empty() {
        return Ok(last(readable(&failed, Lines::Failed, reader)));
    }
    let all = told(folder, &["run", "view", "--job", job, "--log"]).await?.map_err(|why| refusal(&why))?;
    Ok(last(readable(&all, Lines::All, reader)))
}

/// What `gh` prints, or why it does not.
async fn told(folder: &Path, arguments: &[&str]) -> Result<Result<String, String>, Failure> {
    let failed = |error: anyhow::Error| Failure::new(FailureKind::Internal, format!("{error:#}"));
    let output = gh(folder, arguments, "").await.map_err(failed)?;
    let words = |it: &[u8]| String::from_utf8_lossy(it).into_owned();
    Ok(if output.status.success() { Ok(words(&output.stdout)) } else { Err(words(&output.stderr)) })
}

/// The log of a job as the server keeps it.
async fn whole(folder: &Path, job: &str) -> Result<Result<String, String>, Failure> {
    let path = format!("repos/{{owner}}/{{repo}}/actions/jobs/{job}/logs");
    // Newer versions refuse to print colours without it, and older ones do not know it.
    match told(folder, &["api", "--allow-escape-sequences", &path]).await? {
        Err(why) if why.contains("unknown flag") => told(folder, &["api", &path]).await,
        said => Ok(said),
    }
}

/// The number of the job in the address of a check.
pub(super) fn job(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?.split_once("/actions/runs/")?.1;
    let job = rest.split_once("/job/")?.1.split(['/', '?', '#']).next()?;
    (!job.is_empty() && job.bytes().all(|it| it.is_ascii_digit())).then_some(job)
}

/// Where the lines come from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lines {
    /// With the names of job and step, only of steps that failed.
    Failed,
    /// The same of all steps.
    All,
    /// Without names, of a whole job.
    Bare,
}

/// Each line without the name of its job, its time and colours, as it is read. A step is named once, above its lines.
fn readable(said: &str, from: Lines, reader: Reader) -> Vec<String> {
    let mut current: Option<&str> = None;
    let mut lines = Vec::new();
    let mut unknown = from == Lines::Bare;
    for line in said.lines() {
        let line = line.trim_start_matches('\u{feff}');
        let (step, rest) = match from {
            Lines::Bare => (None, line),
            Lines::Failed | Lines::All => {
                let mut parts = line.splitn(3, '\t');
                let (_, step, rest) = (parts.next(), parts.next(), parts.next());
                (step, rest.unwrap_or(line).trim_start_matches('\u{feff}'))
            }
        };
        // The time GitHub put in front, such as `2026-12-20T19:19:26.9796161Z `.
        let rest = match rest.split_once(' ') {
            Some((time, after)) if time.ends_with('Z') && time.contains('T') => after,
            _ => rest,
        };
        unknown |= from == Lines::Failed && step == Some(NO_STEP);
        if let Some(step) = step.filter(|it| !it.is_empty() && *it != NO_STEP && current != Some(*it)) {
            lines.push(format!("── {step}"));
            current = Some(step);
        }
        lines.push(plain(rest));
    }
    let lines = if unknown { failed_steps(lines) } else { lines };
    if reader == Reader::Agent { without_passed(lines) } else { lines }
}

/// Only the steps that tell of an error, each as a whole. All lines if there is none, or if one is outside of every
/// step: then nobody can say which of them the job failed for.
fn failed_steps(lines: Vec<String>) -> Vec<String> {
    let mut steps: Vec<Vec<String>> = Vec::new();
    let mut open: Option<(usize, bool)> = None;
    let mut close = |open: Option<(usize, bool)>, until: usize| {
        if let Some((from, true)) = open {
            steps.push(lines[from..until].to_vec());
        }
    };
    for (at, line) in lines.iter().enumerate() {
        if line.starts_with(STEP) {
            close(open.replace((at, false)), at);
        } else if line.starts_with(CLEANUP) {
            close(open.take(), at);
        } else if line.starts_with(ERROR) {
            match &mut open {
                Some((_, failed)) => *failed = true,
                None => return lines,
            }
        }
    }
    close(open, lines.len());
    if steps.is_empty() { lines } else { steps.concat() }
}

/// Leaves out the tests that passed where a result below them counts them. Without one the program ended before its
/// time, and the last test it names says where.
fn without_passed(lines: Vec<String>) -> Vec<String> {
    let mut passed = Vec::new();
    let mut out = vec![false; lines.len()];
    for (at, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.starts_with("running ") && (line.ends_with(" tests") || line.ends_with(" test")) {
            passed.clear();
        } else if line.starts_with("test result: ") {
            passed.drain(..).for_each(|it: usize| out[it] = true);
        } else if line.starts_with("test ") && (line.ends_with(" ... ok") || line.contains(" ... ignored")) {
            passed.push(at);
        }
    }
    lines.into_iter().zip(out).filter(|it| !it.1).map(|it| it.0).collect()
}

fn last(lines: Vec<String>) -> String {
    lines[lines.len().saturating_sub(LINES)..].join("\n")
}

/// Without the signs that colour a terminal.
fn plain(line: &str) -> String {
    let mut said = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(it) = chars.next() {
        if it == '\u{1b}' {
            // Up to and with the letter that ends it.
            for it in chars.by_ref() {
                if it.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            said.push(it);
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(said: &str, from: Lines, reader: Reader) -> String {
        last(readable(said, from, reader))
    }

    #[test]
    fn the_log_of_a_job_is_read_without_time_and_colours() {
        assert_eq!(
            job("https://github.com/o/r/actions/runs/50668635320/job/156347374770"),
            Some("156347374770")
        );
        assert_eq!(job("https://github.com/o/r/actions/runs/5/job/7?pr=3"), Some("7"));
        for other in [
            "https://github.com/o/r/pull/3",
            "http://x/actions/runs/1/job/2",
            "https://x/actions/runs/1/job/a",
        ] {
            assert_eq!(job(other), None, "{other}");
        }
        let failed = |said: &str| read(said, Lines::Failed, Reader::User);
        let said =
            "Rules\tRun cargo\t2026-12-20T19:19:26.9796161Z \u{1b}[31merror\u{1b}[0m: 2 problems\nplain line";
        assert_eq!(failed(said), "── Run cargo\nerror: 2 problems\nplain line");
        assert_eq!(failed("j\ts\ta\nj\ts\tb\nj\tt\tc"), "── s\na\nb\n── t\nc");
        let long: String = (0..1000).map(|it| format!("{it}\n")).collect();
        let kept = failed(&long);
        assert!(kept.starts_with("600\n") && kept.ends_with("999"));
    }

    const JOB: &str = "Runner\n##[group]Run actions/checkout\n##[endgroup]\nfetched\n\
                       ##[group]Run cargo test\n##[endgroup]\nboom\n##[error]exit code 1\nhint\n\
                       ##[group]Run upload\ndone\nPost job cleanup.\nbye";
    const STEP: &str = "##[group]Run cargo test\n##[endgroup]\nboom\n##[error]exit code 1\nhint";

    #[test]
    fn only_the_step_that_failed_is_read_where_nobody_names_the_steps() {
        let named = |said: &str, step: &str| -> String {
            said.lines().map(|it| format!("j\t{step}\t2026-12-20T19:19:26Z {it}\n")).collect()
        };
        assert_eq!(read(&named(JOB, NO_STEP), Lines::Failed, Reader::User), STEP);
        assert_eq!(read(&format!("\u{feff}2026-12-20T19:19:26Z {JOB}"), Lines::Bare, Reader::User), STEP);
        // Named steps are the right ones already, and of a job where none failed all is wanted.
        assert_eq!(read(&named(JOB, "s"), Lines::Failed, Reader::User), format!("── s\n{JOB}"));
        assert_eq!(read(&named(JOB, NO_STEP), Lines::All, Reader::User), JOB);
        // One outside of every step may be the reason.
        for more in [format!("{JOB}\n##[error]post"), "no\nerror".to_owned()] {
            assert_eq!(read(&more, Lines::Bare, Reader::User), more);
        }
    }

    #[test]
    fn an_agent_does_not_get_the_tests_that_passed() {
        let said = "running 3 tests\ntest a ... ok\ntest b ... FAILED\ntest c ... ignored, slow\n\
                    test result: FAILED. 1 passed\nrunning 2 tests\ntest d ... ok";
        // The last program ended without a result, so what it did last is worth knowing.
        let left = "running 3 tests\ntest b ... FAILED\ntest result: FAILED. 1 passed\nrunning 2 tests\ntest d ... ok";
        assert_eq!(read(said, Lines::Bare, Reader::Agent), left);
        assert_eq!(read(said, Lines::Bare, Reader::User), said);
        // They do not take the room of what failed either.
        let many: String = (0..500).map(|it| format!("test t{it} ... ok\n")).collect();
        let kept = read(&format!("why\n{many}test result: ok"), Lines::Bare, Reader::Agent);
        assert_eq!(kept, "why\ntest result: ok");
    }
}
