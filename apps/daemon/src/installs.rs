//! The programs of the agents: which versions there are, and their updates. An update goes on without a window.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crucible_agent::process::find;
use crucible_install::{Found, PROGRAMS, Program};
use crucible_proto::{Account, Failure, Install, Reason, Reply, Way};
use tokio::task::JoinSet;

use crate::engine::Engine;

/// Their makers are asked again after this.
const KNOWN: Duration = Duration::from_secs(60 * 60);
/// The same if there was no answer.
const UNKNOWN: Duration = Duration::from_secs(60);

#[derive(Clone, Default)]
pub struct Installs(Arc<Inner>);

#[derive(Default)]
struct Inner {
    notes: Mutex<BTreeMap<&'static str, Notes>>,
    /// Tools such as npm must not work twice at the same time.
    turn: tokio::sync::Mutex<()>,
}

/// What is known of one program besides what is on the disk.
#[derive(Default)]
struct Notes {
    newest: Option<(Instant, Option<String>)>,
    /// The last line of what installs it right now.
    running: Option<String>,
    problem: Option<String>,
}

/// One whose update was begun. It counts as running until this is gone.
pub struct Begun {
    installs: Installs,
    program: &'static Program,
}

impl Installs {
    /// With `fresh`, asks for the newest versions even if it did so a short while ago.
    pub async fn list(&self, engine: &Engine, fresh: bool) -> Result<Reply, Failure> {
        let accounts = engine.programs().await?;
        let Reply::Upkeep { upkeep, .. } = engine.upkeep(None).await? else { unreachable!() };
        let mut looks = JoinSet::new();
        for (at, program) in PROGRAMS.iter().enumerate() {
            let account = accounts.iter().find(|it| it.id == program.provider).cloned();
            let installs = self.clone();
            looks.spawn(async move {
                (at, installs.one(program, account, upkeep.updates.then_some(fresh)).await)
            });
        }
        let mut installs = looks.join_all().await;
        installs.sort_by_key(|it| it.0);
        Ok(Reply::Installs { installs: installs.into_iter().map(|it| it.1).collect() })
    }

    /// Without `asks`, its makers are not asked for the newest version.
    async fn one(&self, program: &'static Program, account: Option<Account>, asks: Option<bool>) -> Install {
        let version = account.and_then(|it| it.version);
        let (place, found) = place(program, version.clone()).await;
        let broken = match place.clone().filter(|_| version.is_none()) {
            Some(place) => tokio::task::spawn_blocking(move || is_broken(&place)).await.unwrap_or_default(),
            None => false,
        };
        let newest = match found.as_ref().zip(asks) {
            Some((found, fresh)) => self.newest(program, found, version.as_deref(), fresh).await,
            None => None,
        };
        let install = program.install().filter(|_| place.is_none());
        let line = match &found {
            Some(found) => found.line.clone(),
            None => install.as_ref().map(|it| it.shown.clone()),
        };
        let notes = self.notes();
        let notes = notes.get(program.provider);
        Install {
            provider: program.provider.into(),
            name: program.name.into(),
            outdated: newer(newest.as_deref(), version.as_deref()),
            version,
            newest,
            broken,
            way: found.as_ref().map_or(Way::Unknown, |it| it.way),
            place: place.map(|it| it.to_string_lossy().into_owned()),
            runs: install.is_some() || found.is_some_and(|it| it.update.is_some()),
            line,
            running: notes.and_then(|it| it.running.clone()),
            problem: notes.and_then(|it| it.problem.clone()),
        }
    }

    async fn newest(
        &self,
        program: &'static Program,
        found: &Found,
        version: Option<&str>,
        fresh: bool,
    ) -> Option<String> {
        let known = self.notes().get(program.provider).and_then(|it| it.newest.clone());
        if let Some((at, known)) = known.filter(|_| !fresh)
            && at.elapsed() < if known.is_some() { KNOWN } else { UNKNOWN }
        {
            return known;
        }
        let newest = crucible_install::newest(program, found, version).await;
        self.note(program, |it| it.newest = Some((Instant::now(), newest.clone())));
        newest
    }

    /// From now on it counts as running.
    pub fn begin(&self, provider: &str) -> Result<Begun, Failure> {
        let program = crucible_install::program(provider).ok_or(Reason::NoAccount)?;
        let mut notes = self.notes();
        let notes = notes.entry(program.provider).or_default();
        if notes.running.is_some() {
            return Err(Reason::Updating.into());
        }
        (notes.running, notes.problem) = (Some(String::new()), None);
        Ok(Begun { installs: self.clone(), program })
    }

    fn note(&self, program: &Program, change: impl FnOnce(&mut Notes)) {
        change(self.notes().entry(program.provider).or_default());
    }

    fn notes(&self) -> MutexGuard<'_, BTreeMap<&'static str, Notes>> {
        self.0.notes.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Begun {
    /// Updates the program, or installs it if it is not there. Ends once its account was looked at again.
    pub async fn run(self, engine: Engine) -> Result<Reply, Failure> {
        let (installs, program) = (self.installs.clone(), self.program);
        {
            let _turn = installs.0.turn.lock().await;
            // Windows cannot replace a program that runs, and elsewhere a session would mix two versions.
            engine.hold(program.provider, true).await?;
            let version = engine.programs().await?.into_iter().find(|it| it.id == program.provider);
            let version = version.and_then(|it| it.version);
            let (_, found) = place(program, version).await;
            let run = match found {
                Some(found) => found.update,
                None => program.install(),
            };
            let done = match &run {
                Some(run) => {
                    log::info!("running {}", run.shown);
                    let said = |line: &str| installs.note(program, |it| it.running = Some(line.into()));
                    crucible_install::run(run, said).await
                }
                None => Err(Failure::from(Reason::NotUpdated).message),
            };
            if let Err(problem) = &done {
                log::warn!("{}: {problem}", program.name);
            }
            installs.note(program, |it| (it.problem, it.newest) = (done.err(), None));
            // Before the look, because that starts the program too.
            engine.hold(program.provider, false).await?;
        }
        engine.check_accounts().await?;
        drop(self);
        installs.list(&engine, false).await
    }
}

impl Drop for Begun {
    fn drop(&mut self) {
        self.installs.note(self.program, |it| it.running = None);
    }
}

fn newer(newest: Option<&str>, version: Option<&str>) -> bool {
    newest.zip(version).is_some_and(|(newest, version)| crucible_install::newer(newest, version))
}

/// Where the program is, and how it came there.
async fn place(program: &'static Program, version: Option<String>) -> (Option<PathBuf>, Option<Found>) {
    let look = move || {
        let path = find(program.command);
        let found = path.as_ref().map(|it| crucible_install::look(program, it, version.as_deref()));
        (path, found)
    };
    tokio::task::spawn_blocking(look).await.unwrap_or_default()
}

/// Whether the program lacks the part for this system. Its launcher says so in these words.
fn is_broken(program: &Path) -> bool {
    let mut command = std::process::Command::new(program);
    crucible_agent::process::quiet(&mut command);
    command.arg("--version").current_dir(std::env::temp_dir()).stdin(std::process::Stdio::null());
    let said = command.output().map(|it| it.stderr).unwrap_or_default();
    String::from_utf8_lossy(&said).contains("Missing optional dependency")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launcher_without_its_program_is_told_from_one_that_fails_otherwise() {
        let folder = tempfile::tempdir().unwrap();
        let launcher = |name: &str, said: &str| {
            let (file, script) = if cfg!(windows) {
                (format!("{name}.cmd"), format!("@echo {said} 1>&2\r\n@exit /b 1\r\n"))
            } else {
                (name.to_owned(), format!("#!/bin/sh\necho '{said}' >&2\nexit 1\n"))
            };
            let file = folder.path().join(file);
            std::fs::write(&file, script).unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
            file
        };
        assert!(is_broken(&launcher("codex", "Error: Missing optional dependency @openai/codex-win32-x64.")));
        assert!(!is_broken(&launcher("other", "Error: no such option")));
        assert!(!is_broken(&folder.path().join("gone")));
    }

    #[test]
    fn a_program_is_only_updated_once_at_a_time() {
        let installs = Installs::default();
        assert_eq!(installs.begin("scripted").err(), Some(Reason::NoAccount.into()));
        let begun = installs.begin("codex").unwrap();
        assert_eq!(installs.begin("codex").err(), Some(Reason::Updating.into()));
        assert!(installs.begin("claude").is_ok());
        drop(begun);
        assert!(installs.begin("codex").is_ok());
    }

    #[test]
    fn a_program_is_old_only_if_both_versions_are_known() {
        assert!(newer(Some("1.2.0"), Some("1.1.0")));
        assert!(!newer(Some("1.2.0"), Some("1.2.0")));
        assert!(!newer(None, Some("1.2.0")) && !newer(Some("1.2.0"), None));
    }
}
