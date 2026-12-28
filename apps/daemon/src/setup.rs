//! Makes a new worktree ready to work in, the way the project says in [`FILE`], and tidies up before it goes.
//! Commands only run as the user agreed to them, since anyone who works on the project can change the file.

use std::ffi::OsString;
use std::io::{ErrorKind, Read as _};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, bail, ensure};
use crucible_agent::ProviderEvent;
use crucible_agent::port::{self, PORT};
use crucible_agent::process::Shell;
use crucible_git::Keeping;
use crucible_proto::{FoundSetup, ItemId, ItemKind, Submodules, Tool, ToolClass, ToolState, WorktreeSetup};
use tokio::sync::{Notify, mpsc};

use crate::engine::Report;

/// Within the project.
const FILE: &str = ".crucible/worktree.json";
const LONGEST_FILE: u64 = 64 * 1024;
/// How much of what the command says is shown. The end matters most.
const LONGEST_OUTPUT: usize = 64 * 1024;
/// Nobody sees the command that tidies up, so it may not take forever.
const LONGEST_CLEANUP: Duration = Duration::from_secs(120);
/// In Git's own folder for the worktree, until it is ready.
const PENDING: &str = "crucible-setup";
/// Tells the commands where the project is.
const PROJECT: &str = "CRUCIBLE_PROJECT";
/// Tells them which worktree they run in, unless it is the project itself.
const WORKTREE: &str = "CRUCIBLE_WORKTREE";

/// What everything that starts in `folder` is told, terminals too.
pub fn variables(project: &Path, folder: &Path) -> Vec<(OsString, OsString)> {
    let mut all = vec![(PROJECT.into(), project.into())];
    all.extend((project != folder).then(|| (WORKTREE.into(), folder.into())));
    all.push((PORT.into(), port::of(folder).to_string().into()));
    all
}

/// What the project's file says now, or `None` without one that says anything.
pub fn read(repository: &Path) -> Result<Option<WorktreeSetup>> {
    let file = match std::fs::File::open(repository.join(FILE)) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error).context(format!("could not read {FILE}")),
    };
    let mut content = String::new();
    file.take(LONGEST_FILE + 1).read_to_string(&mut content)?;
    ensure!(content.len() as u64 <= LONGEST_FILE, "{FILE} is too large");
    let setup: WorktreeSetup =
        serde_json::from_str(&content).with_context(|| format!("{FILE} cannot be read"))?;
    Ok((!setup.is_empty()).then_some(setup))
}

pub fn write(repository: &Path, setup: &WorktreeSetup) -> Result<()> {
    let path = repository.join(FILE);
    let folder = path.parent().context("it is in a folder")?;
    if setup.is_empty() && !path.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    ensure!(!is_link(folder) && !is_link(&path), "{FILE} leads somewhere else");
    let mut content = serde_json::to_string_pretty(setup)?;
    content.push('\n');
    std::fs::write(&path, content).with_context(|| format!("could not write {FILE}"))
}

/// What the project has for other programs that make worktrees.
pub fn find(repository: &Path) -> Option<FoundSetup> {
    let read = |file: &str| {
        let path = repository.join(file);
        let small = path.metadata().is_ok_and(|it| it.is_file() && it.len() <= LONGEST_FILE);
        if small { std::fs::read_to_string(path).ok() } else { None }
    };
    let ways: [(&str, &[&str], &str); 3] = [
        ("conductor.json", &["/scripts/setup"], "/scripts/archive"),
        (".superset/config.json", &["/setup"], "/teardown"),
        (
            ".cursor/worktrees.json",
            if cfg!(windows) {
                &["/setup-worktree-windows", "/setup-worktree"]
            } else {
                &["/setup-worktree-unix", "/setup-worktree"]
            },
            "",
        ),
    ];
    let mut copy: Vec<String> = Vec::new();
    let include = ".worktreeinclude";
    if let Some(content) = read(include) {
        let lines = content.lines().map(str::trim);
        // Patterns would need Git to say what they mean.
        let plain = lines.filter(|it| !it.is_empty() && !it.contains(['*', '?', '[', '!', '#']));
        copy =
            plain.map(|it| it.trim_start_matches('/').to_owned()).filter(|it| !it.ends_with('/')).collect();
    }
    let programs = ways.into_iter().find_map(|(file, setup, cleanup)| {
        let said: serde_json::Value = serde_json::from_str(&read(file)?).ok()?;
        let command = |at: &str| match said.pointer(at)? {
            serde_json::Value::String(line) => Some(line.clone()),
            serde_json::Value::Array(lines) => {
                Some(lines.iter().filter_map(|it| it.as_str()).collect::<Vec<_>>().join(" && "))
            }
            _ => None,
        };
        // They tell their commands under other names where the project is.
        let own = |line: String| {
            let names = ["CONDUCTOR_ROOT_PATH", "SUPERSET_ROOT_PATH", "ROOT_WORKTREE_PATH"];
            let line = names.into_iter().fold(line, |line, name| line.replace(name, PROJECT));
            line.replace("CONDUCTOR_PORT", PORT)
        };
        let setup = setup.iter().find_map(|it| command(it)).map(own).unwrap_or_default();
        let cleanup = command(cleanup).map(own).unwrap_or_default();
        let found = WorktreeSetup { setup, copy: Vec::new(), cleanup };
        (!found.is_empty()).then_some((file, found))
    });
    match programs {
        Some((file, setup)) => Some(FoundSetup { file: file.into(), setup: WorktreeSetup { copy, ..setup } }),
        None if copy.is_empty() => None,
        None => {
            Some(FoundSetup { file: include.into(), setup: WorktreeSetup { copy, ..Default::default() } })
        }
    }
}

fn is_link(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|it| it.is_symlink())
}

fn pending(folder: &Path) -> Option<PathBuf> {
    Some(crucible_git::own_folder(folder)?.join(PENDING))
}

/// Whether the worktree was made but is not ready yet.
pub fn is_pending(folder: &Path) -> bool {
    pending(folder).is_some_and(|it| it.exists())
}

/// Until [`finish`], the worktree is not ready.
pub fn begin(folder: &Path) -> Result<()> {
    let path = pending(folder).context("it is no worktree")?;
    std::fs::write(path, "").context("could not write into the repository")
}

pub fn finish(folder: &Path) {
    if let Some(Err(error)) = pending(folder).map(std::fs::remove_file)
        && error.kind() != ErrorKind::NotFound
    {
        log::warn!("a worktree stays unfinished: {error}");
    }
}

/// The command ended badly, which the user has seen as a step of the turn.
#[derive(Debug)]
pub struct Failed;

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(crucible_proto::SETUP_FAILED)
    }
}

impl std::error::Error for Failed {}

/// Copies files and runs the command, if the user agreed to them as they are now. Shows it as a step.
pub async fn run(
    repository: &Path,
    folder: &Path,
    agreed: Option<&WorktreeSetup>,
    report: &Report,
    stop: &Notify,
) -> Result<()> {
    let Some(setup) = read(repository)? else { return Ok(()) };
    let line = if setup.setup.is_empty() { FILE } else { &setup.setup };
    let step = Step { id: ItemId::new(), name: "setup", line, report };
    if agreed != Some(&setup) {
        step.say(ToolState::Cancelled, "").await;
        return Ok(());
    }
    for name in &setup.copy {
        if let Err(error) = copy(repository, folder, name) {
            log::warn!("{name} was not copied into a worktree: {error:#}");
        }
    }
    if setup.setup.is_empty() {
        return Ok(());
    }
    step.run(folder, &variables(repository, folder), stop).await
}

/// Runs an action of the project before the agent begins. Shows it as a step.
pub async fn action(
    repository: &Path,
    folder: &Path,
    line: &str,
    report: &Report,
    stop: &Notify,
) -> Result<()> {
    let step = Step { id: ItemId::new(), name: "setup", line, report };
    step.run(folder, &variables(repository, folder), stop).await
}

/// Gets the repositories that belong into this one, as the user wants it. Shows it as a step.
pub async fn submodules(folder: &Path, which: Submodules, report: &Report, stop: &Notify) -> Result<()> {
    let line = match which {
        Submodules::All => "git submodule update --init --recursive",
        Submodules::Top => "git submodule update --init",
        Submodules::None => return Ok(()),
    };
    if !folder.join(".gitmodules").exists() {
        return Ok(());
    }
    let step = Step { id: ItemId::new(), name: "submodules", line, report };
    // Nobody could answer.
    step.run(folder, &[("GIT_TERMINAL_PROMPT".into(), "0".into())], stop).await
}

/// A command in a new worktree that the user sees as a step of the turn.
struct Step<'a> {
    id: ItemId,
    name: &'a str,
    line: &'a str,
    report: &'a Report,
}

impl Step<'_> {
    async fn say(&self, state: ToolState, output: &str) {
        let kind = ItemKind::Tool(Tool {
            call: self.id.to_string(),
            name: self.name.into(),
            class: ToolClass::Command,
            title: self.line.into(),
            input: serde_json::Value::Null,
            output: output.into(),
            diff: None,
            state,
            parent: None,
            images: Vec::new(),
        });
        self.report.say(ProviderEvent::Item { id: self.id, kind }).await;
    }

    async fn run(&self, folder: &Path, variables: &[(OsString, OsString)], stop: &Notify) -> Result<()> {
        self.say(ToolState::Running, "").await;
        let (said, mut heard) = mpsc::channel(64);
        let mut shell = Shell::start(self.line, folder, variables, said)?;
        let mut output = String::new();
        let mut shown = 0;
        let listen = async {
            while let Some(mut text) = heard.recv().await {
                while let Ok(more) = heard.try_recv() {
                    text.push_str(&more);
                }
                output.push_str(&text);
                if shown + text.len() <= LONGEST_OUTPUT {
                    shown += text.len();
                    self.report.say(ProviderEvent::Append { id: self.id, text }).await;
                } else {
                    // What comes later would seem to follow on what was shown.
                    shown = LONGEST_OUTPUT;
                }
                shorten(&mut output, 2 * LONGEST_OUTPUT);
            }
        };
        let status = tokio::select! {
            (status, ()) = async { tokio::join!(shell.wait(), listen) } => status,
            () = stop.notified() => bail!(Failed),
        };
        shorten(&mut output, LONGEST_OUTPUT);
        let good = status.is_ok_and(|it| it.success());
        self.say(if good { ToolState::Done } else { ToolState::Failed }, &output).await;
        if good { Ok(()) } else { Err(Failed.into()) }
    }
}

/// Keeps the end.
fn shorten(text: &mut String, longest: usize) {
    if let Some(mut start) = text.len().checked_sub(longest) {
        while !text.is_char_boundary(start) {
            start += 1;
        }
        text.drain(..start);
    }
}

/// Where a file named in the setup is, in the project and in the worktree. Neither may lead out of there.
fn both(repository: &Path, folder: &Path, name: &str) -> Result<(PathBuf, PathBuf)> {
    let path = Path::new(name);
    let plain = path.components().all(|it| matches!(it, Component::Normal(_) | Component::CurDir));
    ensure!(plain && !name.trim().is_empty(), "it is not inside the project");
    for root in [repository, folder] {
        let mut at = root.to_owned();
        for part in path.components() {
            at.push(part);
            ensure!(!is_link(&at), "it leads somewhere else");
        }
    }
    Ok((repository.join(path), folder.join(path)))
}

/// What is there already stays.
fn copy(repository: &Path, folder: &Path, name: &str) -> Result<()> {
    let (from, to) = both(repository, folder, name)?;
    if !from.exists() {
        return Ok(());
    }
    ensure!(from.is_file(), "it is not a file");
    if to.exists() {
        return Ok(());
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::copy(from, to)?;
    Ok(())
}

/// What would be lost with the worktree, besides files that are still the same in the project.
/// With `keeping`, only what is lost of that.
pub async fn unsaved(
    repository: &Path,
    folder: &Path,
    setup: Option<&WorktreeSetup>,
    keeping: Option<Keeping>,
) -> Result<Vec<String>> {
    let mut unsaved = match keeping {
        Some(it) => crucible_git::unsaved_but(folder, it).await?,
        None => crucible_git::unsaved(folder).await?,
    };
    let copies = copies(repository, folder, setup);
    unsaved.retain(|name| !copies.contains(&folder.join(name)));
    Ok(unsaved)
}

/// The files in the worktree that are still as they were copied.
fn copies(repository: &Path, folder: &Path, setup: Option<&WorktreeSetup>) -> Vec<PathBuf> {
    let names = setup.map_or(&[][..], |it| &it.copy);
    let same = |from: &Path, to: &Path| Some(std::fs::read(from).ok()? == std::fs::read(to).ok()?);
    let found = names.iter().filter_map(|name| both(repository, folder, name).ok());
    found.filter(|(from, to)| same(from, to) == Some(true)).map(|(_, to)| to).collect()
}

/// Deletes them, so that they do not keep Git from removing the worktree.
pub fn remove_copies(repository: &Path, folder: &Path, setup: Option<&WorktreeSetup>) {
    for copy in copies(repository, folder, setup) {
        if let Err(error) = std::fs::remove_file(copy) {
            log::warn!("a copied file stays in a worktree: {error}");
        }
    }
}

/// Runs what the user wants done before a worktree goes. It goes whatever comes of that.
pub async fn clean_up(repository: &Path, folder: &Path, agreed: Option<&WorktreeSetup>) {
    let Ok(Some(setup)) = read(repository) else { return };
    if setup.cleanup.is_empty() || agreed != Some(&setup) {
        return;
    }
    let (said, mut heard) = mpsc::channel(64);
    let run = async {
        let mut shell = Shell::start(&setup.cleanup, folder, &variables(repository, folder), said)?;
        let listen = async { while heard.recv().await.is_some() {} };
        let (status, ()) =
            tokio::time::timeout(LONGEST_CLEANUP, async { tokio::join!(shell.wait(), listen) }).await?;
        anyhow::Ok(status?)
    };
    match run.await {
        Ok(status) if status.success() => {}
        Ok(status) => log::warn!("the cleanup of a worktree ended with {status}"),
        Err(error) => log::warn!("the cleanup of a worktree did not run: {error:#}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_inside_the_project_are_copied() {
        let dir = tempfile::tempdir().unwrap();
        let (project, tree) = (dir.path().join("project"), dir.path().join("tree"));
        for folder in [&project.join("app"), &tree] {
            std::fs::create_dir_all(folder).unwrap();
        }
        std::fs::write(dir.path().join("secret"), "no").unwrap();
        std::fs::write(project.join("app/.env"), "A=1").unwrap();
        copy(&project, &tree, "app/.env").unwrap();
        assert_eq!(std::fs::read_to_string(tree.join("app/.env")).unwrap(), "A=1");
        // What was changed there stays, and what is missing is no mistake.
        std::fs::write(project.join("app/.env"), "A=2").unwrap();
        copy(&project, &tree, "app/.env").unwrap();
        assert_eq!(std::fs::read_to_string(tree.join("app/.env")).unwrap(), "A=1");
        copy(&project, &tree, "missing").unwrap();

        let absolute = dir.path().join("secret").to_string_lossy().into_owned();
        for name in ["", "../secret", "app/../../secret", "app", absolute.as_str()] {
            assert!(copy(&project, &tree, name).is_err(), "{name}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.path(), project.join("out")).unwrap();
            assert!(copy(&project, &tree, "out/secret").is_err());
            std::os::unix::fs::symlink(dir.path(), tree.join("deep")).unwrap();
            std::fs::create_dir(project.join("deep")).unwrap();
            std::fs::write(project.join("deep/file"), "x").unwrap();
            assert!(copy(&project, &tree, "deep/file").is_err());
        }
    }

    #[test]
    fn a_terminal_knows_its_project_and_its_worktree() {
        let names = |project: &str, folder: &str| {
            let all = variables(Path::new(project), Path::new(folder)).into_iter();
            all.map(|(name, value)| format!("{}={}", name.display(), value.display())).collect::<Vec<_>>()
        };
        let port = |of: &str| format!("CRUCIBLE_PORT={}", port::of(Path::new(of)));
        assert_eq!(names("/work/a", "/work/a"), ["CRUCIBLE_PROJECT=/work/a", &port("/work/a")]);
        let both = ["CRUCIBLE_PROJECT=/work/a", "CRUCIBLE_WORKTREE=/trees/one", &port("/trees/one")];
        assert_eq!(names("/work/a", "/trees/one"), both);
    }

    #[test]
    fn the_file_is_read_as_it_was_written() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()).unwrap(), None);
        write(dir.path(), &WorktreeSetup::default()).unwrap();
        assert!(!dir.path().join(FILE).exists());
        let setup = WorktreeSetup { setup: "make".into(), copy: vec![".env".into()], cleanup: String::new() };
        write(dir.path(), &setup).unwrap();
        assert_eq!(read(dir.path()).unwrap(), Some(setup));
        std::fs::write(dir.path().join(FILE), "{").unwrap();
        assert!(read(dir.path()).is_err());
        std::fs::write(dir.path().join(FILE), "{}").unwrap();
        assert_eq!(read(dir.path()).unwrap(), None);
    }

    #[test]
    fn what_other_programs_have_is_found() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(find(dir.path()), None);
        std::fs::write(dir.path().join(".worktreeinclude"), "# keys\n.env\n*.pem\n/app/.env\n").unwrap();
        let found = find(dir.path()).unwrap();
        assert_eq!(
            (found.file.as_str(), found.setup.copy),
            (".worktreeinclude", vec![".env".into(), "app/.env".into()])
        );
        std::fs::create_dir(dir.path().join(".cursor")).unwrap();
        let said = r#"{ "setup-worktree": ["npm ci", "cp $ROOT_WORKTREE_PATH/.key ."] }"#;
        std::fs::write(dir.path().join(".cursor/worktrees.json"), said).unwrap();
        let found = find(dir.path()).unwrap();
        assert_eq!(found.file, ".cursor/worktrees.json");
        assert_eq!(found.setup.setup, "npm ci && cp $CRUCIBLE_PROJECT/.key .");
        assert_eq!(found.setup.copy.len(), 2);
        let said = r#"{ "scripts": { "setup": "make", "archive": "make clean", "run": "x" } }"#;
        std::fs::write(dir.path().join("conductor.json"), said).unwrap();
        let found = find(dir.path()).unwrap();
        assert_eq!((found.setup.setup.as_str(), found.setup.cleanup.as_str()), ("make", "make clean"));
    }

    #[test]
    fn the_end_of_long_output_is_kept() {
        let mut text = "aäb".repeat(3);
        shorten(&mut text, 5);
        assert_eq!(text, "baäb");
    }
}
