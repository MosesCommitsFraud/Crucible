//! Into which folders the threads had Cargo build, as their commands say. Several of them often work in the same folder
//! and each puts its builds in one of its own, which nobody could tell apart later.

use std::collections::BTreeMap;
use std::path::Path;

use crucible_proto::{ThreadId, Time};

use crate::created::without_texts;

const VARIABLE: &str = "CARGO_TARGET_DIR";
/// What Cargo builds for.
const BUILDS: [&str; 13] =
    ["b", "bench", "build", "c", "check", "clippy", "doc", "nextest", "r", "run", "rustc", "t", "test"];
/// What may stand before a command.
const BEFORE: [&str; 11] =
    ["do", "then", "else", "env", "time", "nohup", "sudo", "command", "export", "{", "!"];

/// Where a command had Cargo build.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Built {
    /// Into this folder, for this profile.
    Into(String, String),
    /// From this folder, into the usual one of the workspace that it is in.
    From(String, String),
}

/// Who built where, and when for the last time.
#[derive(Default)]
pub struct Builders(BTreeMap<Built, BTreeMap<ThreadId, Time>>);

impl Builders {
    /// `workdir` says where the commands of a thread begin.
    pub fn new<'a>(
        commands: Vec<(ThreadId, Time, String)>,
        workdir: impl Fn(ThreadId) -> Option<&'a str>,
    ) -> Self {
        let mut all: BTreeMap<Built, BTreeMap<ThreadId, Time>> = BTreeMap::new();
        for (thread, at, command) in commands {
            for built in workdir(thread).map(|it| built(&command, it)).unwrap_or_default() {
                let last = all.entry(built).or_default().entry(thread).or_default();
                *last = at.max(*last);
            }
        }
        Self(all)
    }

    /// Who built into `part`, the latest first. It is in the build folder `target`, one of `targets`.
    pub fn of(&self, part: &Path, target: &Path, targets: &[impl AsRef<Path>]) -> Vec<ThreadId> {
        let (part, target) = (key(part), key(target));
        let targets: Vec<_> = targets.iter().map(|it| key(it.as_ref())).collect();
        let into = |folder: &str, profile: &str| {
            is_in(folder, &part) || part.strip_prefix(folder).is_some_and(|it| it == format!("/{profile}"))
        };
        let mut found: BTreeMap<ThreadId, Time> = BTreeMap::new();
        for (built, threads) in &self.0 {
            let fits = match built {
                Built::Into(folder, profile) => into(folder, profile),
                Built::From(folder, profile) => {
                    let usual = targets.iter().filter_map(|it| it.strip_suffix("/target"));
                    let nearest = usual.filter(|it| is_in(folder, it)).max_by_key(|it| it.len());
                    nearest.is_some_and(|it| target == format!("{it}/target") && into(&target, profile))
                }
            };
            for (thread, at) in threads.iter().filter(|_| fits) {
                let last = found.entry(*thread).or_default();
                *last = (*at).max(*last);
            }
        }
        let mut found: Vec<_> = found.into_iter().collect();
        found.sort_by_key(|it| std::cmp::Reverse((it.1, it.0)));
        found.into_iter().map(|it| it.0).collect()
    }
}

fn key(path: &Path) -> String {
    plain(&path.to_string_lossy())
}

fn is_in(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|it| it.is_empty() || it.starts_with('/'))
}

/// The same place written in one way only, also as Git Bash writes it.
fn plain(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = path.strip_prefix("//?/").unwrap_or(&path);
    let mut names: Vec<&str> = Vec::new();
    for name in path.split('/') {
        match name {
            "" | "." => {}
            ".." => drop(names.pop()),
            _ => names.push(name),
        }
    }
    let plain = names.join("/");
    if !cfg!(windows) {
        return format!("/{plain}");
    }
    let plain = plain.to_lowercase();
    let drive = names.first().filter(|it| path.starts_with('/') && it.len() == 1);
    match drive {
        Some(_) => format!("{}:{}", &plain[..1], &plain[1..]),
        None if path.starts_with('/') => format!("/{plain}"),
        None => plain,
    }
}

/// Where `path` leads from `here`. None if only the shell knows.
fn joined(here: Option<&str>, path: &str) -> Option<String> {
    let path = ["$PWD", "${PWD}"]
        .iter()
        .find_map(|it| path.strip_prefix(it))
        .map_or(path.to_owned(), |it| format!(".{it}"));
    if path.is_empty() || path.starts_with('~') || path.contains(['$', '%', '*', '?', '`']) {
        return None;
    }
    let drive = path.as_bytes().get(1) == Some(&b':');
    if path.starts_with('/') || drive {
        Some(plain(&path))
    } else {
        Some(plain(&format!("{}/{path}", here?)))
    }
}

/// The words of every command of a script. What is quoted belongs to one word, unless it is a script itself.
fn commands(script: &str) -> Vec<Vec<String>> {
    let mut commands = vec![Vec::new()];
    let mut word = String::new();
    let mut rest = script;
    while let Some(letter) = rest.chars().next() {
        rest = &rest[letter.len_utf8()..];
        if letter == '"' || letter == '\'' {
            let inner = rest.split_once(letter).filter(|it| !it.0.contains([';', '&', '|', '\n', '(']));
            if let Some((inner, after)) = inner {
                word.push_str(inner);
                rest = after;
            }
            continue;
        }
        let ends = matches!(letter, ';' | '&' | '|' | '\n' | '(' | ')');
        if (ends || letter.is_ascii_whitespace()) && !word.is_empty() {
            commands.last_mut().expect("there is one").push(std::mem::take(&mut word));
        }
        if ends {
            commands.push(Vec::new());
        } else if !letter.is_ascii_whitespace() {
            word.push(letter);
        }
    }
    commands.last_mut().expect("there is one").push(word);
    commands.iter_mut().for_each(|it| it.retain(|it| !it.is_empty()));
    commands
}

/// The value behind an option, as in `--name it` or `--name=it`.
fn option<'a>(words: &'a [String], name: &str) -> Option<&'a str> {
    let at = words.iter().position(|it| it.split('=').next() == Some(name))?;
    words[at].split_once('=').map(|it| it.1).or_else(|| words.get(at + 1).map(String::as_str))
}

/// Where a script had Cargo build that began in `workdir`.
fn built(script: &str, workdir: &str) -> Vec<Built> {
    let script = script.replace("\r\n", "\n").replace("\\\n", " ");
    let script = without_texts(&script).replace('\\', "/");
    let mut here = Some(plain(workdir));
    // What the variable says from now on. `Some(None)` is a place that only the shell knows.
    let mut kept: Option<Option<String>> = None;
    let mut found = Vec::new();
    for words in commands(&script) {
        let mut told = kept.clone();
        let mut at = 0;
        let mut set = None;
        let sets =
            words.first().and_then(|it| it.strip_prefix("$env:")).and_then(|it| it.strip_prefix(VARIABLE));
        if let Some(value) = sets {
            // PowerShell may have blanks around the sign.
            let value = std::iter::once(value).chain(words[1..].iter().map(String::as_str));
            set = value.map(|it| it.trim_start_matches('=')).find(|it| !it.is_empty());
            at = words.len();
        }
        while let Some(word) = words.get(at) {
            let name = word.split_once('=').filter(|it| {
                !it.0.is_empty() && it.0.bytes().all(|it| it.is_ascii_alphanumeric() || it == b'_')
            });
            match name {
                Some((VARIABLE, value)) => set = Some(value),
                None if !BEFORE.contains(&word.as_str()) => break,
                _ => {}
            }
            at += 1;
        }
        let words = &words[at..];
        if let Some(value) = set {
            told = Some(joined(here.as_deref(), value));
            if words.is_empty() {
                kept.clone_from(&told);
            }
        }
        if words.first().is_some_and(|it| ["cd", "pushd", "Set-Location"].contains(&it.as_str())) {
            let to = words[1..].iter().find(|it| !it.starts_with('-'));
            here = to.and_then(|it| joined(here.as_deref(), it));
            continue;
        }
        let cargo = words.iter().position(|it| {
            let name = it.rsplit('/').next().unwrap_or(it);
            name.strip_suffix(".exe").unwrap_or(name) == "cargo"
        });
        let options = cargo.map(|it| &words[it + 1..]).unwrap_or_default();
        let options = &options[options.first().is_some_and(|it| it.starts_with('+')).into()..];
        let builds = options.first().filter(|it| BUILDS.contains(&it.as_str()) || *it == "xtask");
        let Some(builds) = builds else {
            // A script or a program that builds may have been told so.
            if let Some(Some(folder)) = told.filter(|_| set.is_some()) {
                found.push(Built::Into(folder, "debug".into()));
            }
            continue;
        };
        // What comes behind it is for the program.
        let options = options.split(|it| it == "--").next().unwrap_or_default();
        let release = builds == "bench" || options.iter().any(|it| it == "--release" || it == "-r");
        let profile = match option(options, "--profile") {
            Some("dev" | "test") => "debug",
            Some("bench") => "release",
            Some(named) => named,
            None if release => "release",
            None => "debug",
        };
        if let Some(folder) = option(options, "--target-dir") {
            told = Some(joined(here.as_deref(), folder));
        }
        found.extend(match told {
            Some(folder) => folder.map(|it| Built::Into(it, profile.into())),
            None => here.clone().map(|it| Built::From(it, profile.into())),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn into(folder: &str, profile: &str) -> Built {
        Built::Into(folder.into(), profile.into())
    }

    fn from(folder: &str, profile: &str) -> Built {
        Built::From(folder.into(), profile.into())
    }

    #[test]
    fn commands_say_where_they_build() {
        let cases = [
            ("cargo build", from("/srv/one", "debug")),
            (
                "cd apps/web && cargo +nightly test -p it --release | tail -3",
                from("/srv/one/apps/web", "release"),
            ),
            ("CARGO_TARGET_DIR=target/alt cargo check", into("/srv/one/target/alt", "debug")),
            ("cd /srv/two; CARGO_TARGET_DIR=\"$PWD/target\" cargo t", into("/srv/two/target", "debug")),
            ("export CARGO_TARGET_DIR=../far", into("/srv/far", "debug")),
            ("$env:CARGO_TARGET_DIR = 'target\\alt'", into("/srv/one/target/alt", "debug")),
            (
                "RUST_LOG=x cargo run --target-dir '/srv/my builds' -- --release",
                into("/srv/my builds", "debug"),
            ),
            ("time cargo.exe build --profile=small \\\n --target-dir=out", into("/srv/one/out", "small")),
            ("CARGO_TARGET_DIR=/srv/out python build.py", into("/srv/out", "debug")),
        ];
        for (command, expected) in cases {
            assert_eq!(built(command, "/srv/one"), [expected], "{command}");
        }
        let kept = "export CARGO_TARGET_DIR=/srv/out\ncargo build --release";
        assert_eq!(built(kept, "/srv/one"), [into("/srv/out", "debug"), into("/srv/out", "release")]);
    }

    #[test]
    fn what_is_not_known_or_builds_nothing_is_left_out() {
        for command in [
            "ls target/alt",
            "du -sh target/alt; rm -r target/alt",
            "cargo fmt --all",
            "grep 'cargo build' notes.txt",
            "CARGO_TARGET_DIR=$T cargo build",
            "cd $SOMEWHERE && cargo build",
            "cd ~/it && cargo build",
            "cat <<EOF\ncargo build\nEOF",
        ] {
            assert_eq!(built(command, "/srv/one"), [], "{command}");
        }
    }

    #[test]
    fn parts_know_who_built_them_the_latest_first() {
        let [a, b, c] = std::array::from_fn(|_| ThreadId::new());
        let command = |thread, at, it: &str| (thread, at, it.to_owned());
        let commands = vec![
            command(a, 1, "CARGO_TARGET_DIR=target/alt cargo build"),
            command(b, 2, "cargo build --target-dir target/alt/inner"),
            command(a, 3, "cargo test"),
            command(c, 4, "cd web && cargo build --release"),
            command(c, 5, "CARGO_TARGET_DIR=target cargo test"),
        ];
        let builders = Builders::new(commands, |_| Some("/srv/one"));
        let targets = ["/srv/one/target", "/srv/one/web/target"].map(Path::new);
        let of =
            |part: &str, target: usize| builders.of(&targets[target].join(part), targets[target], &targets);
        assert_eq!(of("alt", 0), [b, a]);
        assert_eq!(of("debug", 0), [c, a]);
        assert_eq!(of("release", 0), []);
        assert_eq!(of("release", 1), [c]);
        assert_eq!(of("al", 0), []);
    }

    #[cfg(windows)]
    #[test]
    fn every_shell_means_the_same_folder() {
        for path in ["C:\\DEV\\It", "/c/DEV/it", "c:/dev/x/../it/", "\\\\?\\C:\\DEV\\it"] {
            assert_eq!(plain(path), "c:/dev/it");
        }
    }
}
