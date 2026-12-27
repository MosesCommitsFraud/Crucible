//! Commands and files on a machine or in a guest, for agents that the user lets do that.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use crucible_proto::{Failure, FailureKind, Reason};
use serde::Deserialize;

use super::ways::{Way, powershell, quoted};
use super::{no_ssh, ssh, unreachable};

/// How much of what a command prints is told, of either kind.
pub const TOLD: usize = 100 * 1024;
const FILE: usize = 2 * 1024 * 1024;
const FILE_TIME: Duration = Duration::from_secs(60);
const EXIT: &str = "crucible-exit:";

/// Where the commands of an agent go.
pub struct Place {
    pub way: Way,
    pub windows: bool,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct Edit {
    pub old: String,
    pub new: String,
}

fn wrong(said: impl Into<String>) -> Failure {
    Failure::new(FailureKind::Invalid, said)
}

/// In single quotes for PowerShell.
pub(super) fn single(it: &str) -> String {
    format!("'{}'", it.replace('\'', "''"))
}

/// A path for a shell on Linux. In quotes, `~` would not be the home folder.
fn path_there(path: &str) -> String {
    match path.strip_prefix('~') {
        Some("") => "\"$HOME\"".into(),
        Some(rest) if rest.starts_with('/') => format!("\"$HOME\"{}", quoted(rest)),
        _ => quoted(path),
    }
}

/// The same for Windows, where .NET has a current folder of its own.
fn path_on_windows(path: &str) -> String {
    format!("$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath({})", single(path))
}

/// Runs the script it reads, so that neither its length nor its quotes meet a shell. The PowerShell around it makes 1 of
/// every code but 0, so the real one is told among the errors.
fn windows_runner() -> String {
    powershell(&format!(
        r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$OutputEncoding=[Console]::OutputEncoding
$env:PYTHONIOENCODING='utf-8'
$crucibleScript=[IO.StreamReader]::new([Console]::OpenStandardInput(),[Text.UTF8Encoding]::new($false)).ReadToEnd()
$global:LASTEXITCODE=0
try{{. ([scriptblock]::Create($crucibleScript))}}catch{{[Console]::Error.WriteLine(($_|Out-String));$global:LASTEXITCODE=1}}
[Console]::Error.WriteLine("{EXIT}$LASTEXITCODE")
exit $LASTEXITCODE"#
    ))
}

/// The errors without the code told among them, and that code.
fn windows_exit(errors: &str) -> (String, Option<i32>) {
    let told = errors.trim_end().rsplit_once(EXIT);
    match told.and_then(|(before, code)| Some((before, code.parse().ok()?))) {
        Some((before, code)) => (before.trim_end().to_owned(), Some(code)),
        None => (errors.to_owned(), None),
    }
}

fn shown(bytes: &[u8]) -> String {
    let cut = bytes.len() > TOLD;
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(TOLD)]).trim_end().to_owned();
    if cut { format!("{text}\n[cut after {} KiB]", TOLD / 1024) } else { text }
}

impl Place {
    /// Runs a command and tells how it ended and what it printed.
    pub async fn run(
        &self,
        command: &str,
        folder: Option<&str>,
        patience: Duration,
    ) -> Result<String, Failure> {
        let (line, input) = if self.windows {
            let folder =
                folder.map(|it| format!("Set-Location -LiteralPath {} -ErrorAction Stop\n", single(it)));
            (windows_runner(), Some(folder.unwrap_or_default() + command))
        } else {
            let folder = folder.map(|it| format!("cd -- {} || exit 1\n", path_there(it)));
            (folder.unwrap_or_default() + command, None)
        };
        let input = input.as_ref().map(|it| it.as_bytes());
        let said = ssh::run(&self.way, &line, input, patience, TOLD + 1).await.map_err(|it| no_ssh(&it))?;
        if said.code == Some(ssh::NO_WAY) && said.out.is_empty() {
            return Err(unreachable(&said.complaint()));
        }
        let (errors, code) =
            if self.windows { windows_exit(&shown(&said.err)) } else { (shown(&said.err), None) };
        let ended = match code.or(said.code) {
            Some(code) if said.code.is_some() => format!("Exit code {code}."),
            _ => format!("Stopped after {} seconds. What it started there may go on.", patience.as_secs()),
        };
        let part = |name: &str, said: String| (!said.is_empty()).then(|| format!("{name}:\n{said}"));
        let parts = [Some(ended), part("Output", shown(&said.out)), part("Errors", errors)];
        Ok(parts.into_iter().flatten().collect::<Vec<_>>().join("\n\n"))
    }

    async fn file(&self, path: &str, line: &str, input: Option<&[u8]>) -> Result<Vec<u8>, Failure> {
        let said = ssh::run(&self.way, line, input, FILE_TIME, FILE + 1).await.map_err(|it| no_ssh(&it))?;
        match said.code {
            Some(0) => Ok(said.out),
            Some(ssh::NO_WAY) => Err(unreachable(&said.complaint())),
            Some(_) => {
                let why = said.complaint();
                Err(wrong(format!(
                    "{path} on {}: {}",
                    self.name,
                    why.trim().chars().take(500).collect::<String>()
                )))
            }
            None => Err(Reason::NoAnswer.into()),
        }
    }

    async fn text(&self, path: &str) -> Result<String, Failure> {
        // The shells of Windows write text anew, but leave Base64 alone.
        let line = if self.windows {
            let path = path_on_windows(path);
            powershell(&format!(
                "$ErrorActionPreference='Stop'\n[Convert]::ToBase64String([IO.File]::ReadAllBytes({path}))"
            ))
        } else {
            format!("cat -- {}", path_there(path))
        };
        let bytes = self.file(path, &line, None).await?;
        if bytes.len() > FILE {
            return Err(wrong(format!("{path} on {} is too large", self.name)));
        }
        let not_text = || wrong(format!("{path} on {} is not text in UTF-8", self.name));
        let bytes = if self.windows {
            let bytes: Vec<u8> = bytes.into_iter().filter(|it| !it.is_ascii_whitespace()).collect();
            STANDARD.decode(bytes).map_err(|_| not_text())?
        } else {
            bytes
        };
        String::from_utf8(bytes).map_err(|_| not_text())
    }

    pub async fn read(&self, path: &str, from: usize, count: Option<usize>) -> Result<String, Failure> {
        Ok(lines(&self.text(path).await?, from, count))
    }

    pub async fn write(&self, path: &str, text: &str) -> Result<String, Failure> {
        let line = if self.windows {
            powershell(&format!(
                "$ErrorActionPreference='Stop'\n$p={}\n[void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($p))\n$f=[IO.File]::Create($p)\ntry{{[Console]::OpenStandardInput().CopyTo($f)}}finally{{$f.Close()}}",
                path_on_windows(path)
            ))
        } else {
            format!("p={}; mkdir -p -- \"$(dirname -- \"$p\")\" && cat > \"$p\"", path_there(path))
        };
        self.file(path, &line, Some(text.as_bytes())).await?;
        Ok(format!("Wrote {} bytes to {path} on {}.", text.len(), self.name))
    }

    pub async fn edit(&self, path: &str, edits: &[Edit]) -> Result<String, Failure> {
        let text = edited(&self.text(path).await?, edits).map_err(|it| wrong(format!("{path}: {it}")))?;
        self.write(path, &text).await
    }
}

/// The lines asked for, the first is 1, and which of how many they are.
fn lines(text: &str, from: usize, count: Option<usize>) -> String {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let all: Vec<&str> = text.lines().collect();
    let first = from.max(1);
    let wanted: Vec<&str> = all.iter().skip(first - 1).take(count.unwrap_or(usize::MAX)).copied().collect();
    let (mut told, mut room) = (0, TOLD);
    for line in &wanted {
        let Some(left) = room.checked_sub(line.len() + 1) else { break };
        (told, room) = (told + 1, left);
    }
    if wanted.is_empty() {
        return format!("[no lines from {first} on, the file has {}]", all.len());
    }
    if told == 0 {
        return format!("[line {first} is longer than {} KiB]", TOLD / 1024);
    }
    let said = wanted[..told].join("\n");
    if first == 1 && told == all.len() {
        return said;
    }
    format!("{said}\n[lines {first} to {} of {}]", first + told - 1, all.len())
}

/// Each `old` must be there exactly once. The line ends stay those of the file.
fn edited(text: &str, edits: &[Edit]) -> Result<String, String> {
    let windows = text.contains("\r\n");
    let fit = |it: &str| {
        let it = it.replace("\r\n", "\n");
        if windows { it.replace('\n', "\r\n") } else { it }
    };
    let mut text = text.to_owned();
    for (at, edit) in edits.iter().enumerate() {
        let old = fit(&edit.old);
        let times = if old.is_empty() { 0 } else { text.matches(&old).count() };
        if times != 1 {
            let times = if times == 0 { "nowhere" } else { "more than once" };
            return Err(format!("the old text of edit {} is there {times}, so nothing was written", at + 1));
        }
        text = text.replacen(&old, &fit(&edit.new), 1);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_means_the_same_there() {
        assert_eq!(path_there("~"), "\"$HOME\"");
        assert_eq!(path_there("~/a b"), "\"$HOME\"'/a b'");
        assert_eq!(path_there("~anna"), "'~anna'");
        assert_eq!(path_there("it's; rm"), "'it'\\''s; rm'");
        assert!(path_on_windows("C:\\it's").ends_with("('C:\\it''s')"));
    }

    #[test]
    fn windows_tells_the_real_code() {
        assert_eq!(windows_exit("no such file\r\ncrucible-exit:3\r\n"), ("no such file".into(), Some(3)));
        assert_eq!(windows_exit("crucible-exit:-1"), (String::new(), Some(-1)));
        assert_eq!(windows_exit("crucible-exit:none"), ("crucible-exit:none".into(), None));
    }

    #[test]
    fn a_part_of_a_file_says_which_it_is() {
        let text = "\u{feff}a\r\nb\nc\n";
        assert_eq!(lines(text, 1, None), "a\nb\nc");
        assert_eq!(lines(text, 2, Some(1)), "b\n[lines 2 to 2 of 3]");
        assert_eq!(lines(text, 9, None), "[no lines from 9 on, the file has 3]");
        let long = "x".repeat(TOLD - 1) + "\nmore";
        assert!(lines(&long, 1, None).ends_with("[lines 1 to 1 of 2]"));
        assert!(lines(&"x".repeat(TOLD), 1, None).starts_with("[line 1 is longer"));
    }

    #[test]
    fn an_edit_needs_one_clear_place() {
        let edit = |old: &str, new: &str| Edit { old: old.into(), new: new.into() };
        assert_eq!(edited("a\r\nb\r\n", &[edit("a\nb", "c\nd")]).unwrap(), "c\r\nd\r\n");
        assert_eq!(edited("ab", &[edit("a", "$1"), edit("b", "")]).unwrap(), "$1");
        assert!(edited("aa", &[edit("a", "b")]).unwrap_err().contains("more than once"));
        assert!(edited("a", &[edit("", "b")]).unwrap_err().contains("nowhere"));
    }
}
