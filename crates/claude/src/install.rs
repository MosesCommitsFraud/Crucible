//! Finding Claude Code and asking it for its version and login. Nothing here opens a project.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

const NAMES: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };

/// The program on the search path, or where its installers put it: a daemon started by the desktop often
/// has a shorter path than a terminal.
pub fn find() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = std::env::split_paths(&path).filter(|it| it.is_absolute()).collect();
    if let Some(home) = std::env::home_dir() {
        folders.push(home.join(".local").join("bin"));
    }
    if cfg!(unix) {
        folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    folders.iter().flat_map(|folder| NAMES.iter().map(|name| folder.join(name))).find(|it| it.is_file())
}

pub struct Found {
    pub version: Option<String>,
    pub problem: Option<String>,
}

pub fn inspect(program: &Path) -> Found {
    let Some(version) = ask(program, &["--version"]) else {
        return Found { version: None, problem: Some("Claude Code does not start".into()) };
    };
    // Older versions cannot tell; then the first turn shows whether the login works. The answer also
    // names the account, which is nobody's business here.
    let login: Option<Value> =
        ask(program, &["auth", "status"]).and_then(|answer| serde_json::from_str(&answer).ok());
    let signed_out = login.is_some_and(|it| it["loggedIn"] == false);
    Found {
        version: version.split_whitespace().next().map(str::to_owned),
        problem: signed_out.then(|| "Claude Code is not signed in".into()),
    }
}

fn ask(program: &Path, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(arguments).current_dir(std::env::temp_dir()).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, crate::process::CREATE_NO_WINDOW);
    let output = command.output().ok()?;
    // `auth status` fails when signed out but still answers.
    let text = String::from_utf8(output.stdout).ok()?;
    (!text.trim().is_empty()).then_some(text)
}
