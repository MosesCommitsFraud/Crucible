//! Maintenance commands for this repository. Run with `cargo xtask <command>`.

mod beitraege;
mod bilder;
mod check;
mod deps;
mod manifest;
mod pakete;
mod platz;

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use anyhow::{Context, Result, bail};

const HELP: &str = "\
cargo xtask check [<arguments>]    all that has to be right before a pull request, showing only what is wrong
    --fast                          without the tests; other arguments go to cargo test instead of --workspace
cargo xtask platz [--loeschen]     show (or delete) the build directories of all worktrees
cargo xtask deps verify            check central versions, pins, hashes, licenses and build boundaries
cargo xtask pakete [<formats>]     build the packages of this system, without publishing them
cargo xtask manifest <track>       write the signed latest.json for the packages, track stable or preview
cargo xtask beitraege [<range>]    check commits and files for agent authors and personal paths
cargo xtask bilder [<filter>]      render every scene of the window, dark and light, onto one page
    --size <WxH>                    the size of the window, 720x480 unless given
    --beside <dir>                  hold the scenes against the pictures of other apps in that folder";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["check", rest @ ..] => check::run(rest),
        ["platz"] => platz::run(false),
        ["platz", "--loeschen"] => platz::run(true),
        ["pakete"] => pakete::run(None),
        ["pakete", formats] => pakete::run(Some(formats)),
        ["manifest", track] => manifest::run(track),
        ["deps", "verify"] => deps::verify(),
        ["beitraege"] => beitraege::run(None),
        ["beitraege", range] => beitraege::run(Some(range)),
        ["bilder", rest @ ..] => bilder::run(rest),
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

/// The root of the checkout this binary was built from.
fn root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().unwrap_or(manifest).to_path_buf()
}

/// Cargo's target folder.
fn target() -> PathBuf {
    let root = root();
    std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| root.join("target"), |it| root.join(it))
}

/// Runs a program in `dir` and returns its stdout.
fn output(dir: &Path, program: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(program)
        .args(args)
        .current_dir(dir)
        .output()
        .with_context(|| format!("could not start {program}"))?;
    if !out.status.success() {
        bail!("{program} {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Prints every problem and fails if there is one.
fn report(what: &str, problems: &[String]) -> Result<()> {
    for problem in problems {
        eprintln!("- {problem}");
    }
    if problems.is_empty() {
        println!("{what}: ok");
        return Ok(());
    }
    bail!("{what}: {} problem(s)", problems.len())
}
