//! Projects that are being cloned. They go on without a window.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crucible_proto::{Cloning, Command, CommandId, Failure, ProjectId, Reason, Reply};
use tokio::sync::Notify;

use crate::engine::Engine;
use crate::storage::refused;

#[derive(Clone, Default)]
pub struct Clones(Arc<Mutex<BTreeMap<ProjectId, Running>>>);

struct Running {
    about: Cloning,
    stop: Arc<Notify>,
}

/// One that was begun, but does not run yet.
pub struct Begun {
    clones: Clones,
    project: ProjectId,
    name: String,
    folder: PathBuf,
    /// The project itself, which is the folder or one in it.
    root: PathBuf,
    stop: Arc<Notify>,
}

impl Clones {
    /// From now on, it is in the list.
    pub fn begin(&self, project: ProjectId, folder: String, within: &str) -> Result<Begun, Failure> {
        if !Path::new(within).components().all(|it| matches!(it, Component::Normal(_))) {
            return Err(Reason::NoFolder.into());
        }
        let stop = Arc::new(Notify::new());
        let path = PathBuf::from(&folder);
        let root = if within.is_empty() { path.clone() } else { path.join(within) };
        let name = name(&root);
        let mut running = self.running();
        if running.values().any(|it| it.about.folder == folder) {
            return Err(Reason::FolderTaken.into());
        }
        let about = Cloning { project, name: name.clone(), folder, percent: 0 };
        running.insert(project, Running { about, stop: stop.clone() });
        Ok(Begun { clones: self.clone(), project, name, folder: path, root, stop })
    }

    pub fn stop(&self, project: ProjectId) -> Result<Reply, Failure> {
        let running = self.running();
        let running = running.get(&project).ok_or(Reason::NothingRuns)?;
        running.stop.notify_one();
        Ok(Reply::Done)
    }

    pub fn list(&self) -> Reply {
        Reply::Clones { clones: self.running().values().map(|it| it.about.clone()).collect() }
    }

    fn running(&self) -> MutexGuard<'_, BTreeMap<ProjectId, Running>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Begun {
    /// Ends once the project is there.
    pub async fn run(self, engine: Engine, address: &str) -> Result<Reply, Failure> {
        let report = |percent| {
            if let Some(it) = self.clones.running().get_mut(&self.project) {
                it.about.percent = percent;
            }
        };
        let cloned = crucible_git::clone(address, &self.folder, report, self.stop.notified()).await;
        // It leaves the list last, so that it is never missing from both.
        match cloned {
            // What is checked out may not have that folder.
            Ok(()) if !self.root.is_dir() => Err(Reason::NoFolder.into()),
            Ok(()) => add(&engine, self.project, self.name.clone(), &self.root).await,
            Err(error) => Err(refused(error)),
        }
    }
}

impl Drop for Begun {
    fn drop(&mut self) {
        self.clones.running().remove(&self.project);
    }
}

/// Makes a folder with an empty repository, and a project of it.
pub async fn create(engine: Engine, project: ProjectId, folder: PathBuf) -> Result<Reply, Failure> {
    crucible_git::create(&folder).await.map_err(refused)?;
    add(&engine, project, name(&folder), &folder).await
}

async fn add(engine: &Engine, id: ProjectId, name: String, root: &Path) -> Result<Reply, Failure> {
    let root = root.to_string_lossy().into_owned();
    engine.run(CommandId::new(), Command::AddProject { id, name, root }).await
}

fn name(folder: &Path) -> String {
    folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned()
}
