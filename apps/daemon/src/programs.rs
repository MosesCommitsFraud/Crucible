//! What can run in a terminal instead of the user's own shell. Windows only name one of these, so that nobody can
//! start anything else with it.

use std::path::PathBuf;

use crucible_agent::process::find;
use crucible_proto::{Failure, Program, Reason};

pub struct Found {
    pub program: Program,
    pub path: PathBuf,
    pub arguments: &'static [&'static str],
}

/// The shells first, then the agents' own interfaces.
pub fn all() -> Vec<Found> {
    let found = |(id, name, arguments), path, agent| Found {
        program: Program { id: String::from(id), name: String::from(name), agent },
        path,
        arguments,
    };
    let shells = SHELLS.iter().filter_map(|it| Some(found(*it, shell(it.0)?, false)));
    let agents = [
        ("claude", "Claude Code"),
        ("codex", "Codex"),
        ("opencode", "OpenCode"),
        ("fx", "fx"),
        ("grok", "Grok Build"),
        ("kiro-cli", "Kiro"),
        ("agy", "Antigravity"),
        ("muse", "Muse Code"),
        ("pi", "Pi"),
    ];
    let agents = agents.into_iter().filter_map(|(id, name)| Some(found((id, name, &[]), find(id)?, true)));
    shells.chain(agents).collect()
}

/// Looks again, because it may be gone by now.
pub fn named(id: &str) -> Result<Found, Failure> {
    all().into_iter().find(|it| it.program.id == id).ok_or(Reason::NoProgram.into())
}

type Shell = (&'static str, &'static str, &'static [&'static str]);

#[cfg(windows)]
const POWERSHELL: &[&str] = &["-NoLogo", "-NoExit", "-Command", KEYS];

/// Moves in the line and cuts it with the keys of other shells, unless the user has given these a meaning, or all keys.
/// Of those that have one from the start, only the one that selects the line gives way.
#[cfg(windows)]
const KEYS: &str = concat!(
    "if((Get-PSReadLineOption).EditMode -eq 'Windows'){",
    "$b=@{};Get-PSReadLineKeyHandler -Bound|%{$b[$_.Key]=$_.Function};",
    "@{'Ctrl+a'='BeginningOfLine';'Ctrl+e'='EndOfLine';'Ctrl+k'='ForwardDeleteLine';'Ctrl+u'='BackwardDeleteLine';",
    "'Ctrl+b'='BackwardChar';'Ctrl+f'='ForwardChar';'Ctrl+p'='PreviousHistory';'Ctrl+n'='NextHistory';",
    "'Ctrl+d'='DeleteCharOrExit';'Alt+b'='BackwardWord';'Alt+f'='ForwardWord'}.GetEnumerator()|",
    "%{if(!$b[$_.Key]-or$b[$_.Key]-eq'SelectAll'){Set-PSReadLineKeyHandler $_.Key $_.Value}}}",
);

#[cfg(windows)]
const SHELLS: &[Shell] = &[
    ("pwsh", "PowerShell 7", POWERSHELL),
    ("powershell", "Windows PowerShell", POWERSHELL),
    ("cmd", "CMD", &[]),
    ("git-bash", "Git Bash", &["--login", "-i"]),
    ("wsl", "WSL", &[]),
];

#[cfg(windows)]
fn shell(id: &str) -> Option<PathBuf> {
    if id != "git-bash" {
        return find(id);
    }
    // The one on the search path is the one of WSL.
    let everyone = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let mine = std::env::var_os("LOCALAPPDATA").map(|it| PathBuf::from(it).join("Programs"));
    let places = everyone.into_iter().chain(mine).map(|it| it.join(r"Git\bin\bash.exe"));
    places.into_iter().find(|it| it.is_file())
}

/// As login shells, like the user's own.
#[cfg(not(windows))]
const SHELLS: &[Shell] = &[
    ("zsh", "Zsh", &["-l"]),
    ("bash", "Bash", &["-l"]),
    ("fish", "Fish", &["-l"]),
    ("nu", "Nushell", &["-l"]),
    ("pwsh", "PowerShell", &["-NoLogo"]),
];

#[cfg(not(windows))]
fn shell(id: &str) -> Option<PathBuf> {
    find(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn powershell_knows_the_keys_of_other_shells() {
        use std::time::Duration;

        use crucible_pty::{Event, Size, Spec, Terminal};

        let Ok(found) = named("powershell") else { return };
        let (report, events) = std::sync::mpsc::channel();
        // Without what the user has set, which goes first.
        let arguments = ["-NoProfile"].iter().chain(found.arguments).map(|it| (*it).to_owned()).collect();
        let spec = Spec {
            program: Some(found.path),
            arguments,
            environment: Vec::new(),
            folder: std::env::temp_dir(),
            size: Size { columns: 80, rows: 24 },
        };
        let terminal = Terminal::open(&spec, move |it| drop(report.send(it))).unwrap();
        terminal.write(b"\x1b[1;1R");
        let mut said = String::new();
        let mut until = |text: &str| {
            while !said.contains(text) {
                match events.recv_timeout(Duration::from_secs(60)) {
                    Ok(Event::Output(bytes)) => said.push_str(&String::from_utf8_lossy(&bytes)),
                    other => panic!("{other:?} instead of {text:?} after {said:?}"),
                }
            }
        };
        until("PS ");
        // To the start, to the end, and all behind the caret is cut.
        terminal.write(b"+40)\x01(1+1\x05*1000 junk\x1bb\x0b\r");
        until("42000");
    }

    #[test]
    fn only_known_programs_are_started() {
        assert!(all().iter().any(|it| !it.program.agent), "every system has a shell");
        for found in all() {
            assert_eq!(named(&found.program.id).unwrap().path, found.path);
        }
        for id in ["", "rm", "/bin/sh", "../bin/sh"] {
            assert_eq!(named(id).err(), Some(Reason::NoProgram.into()), "{id}");
        }
    }
}
