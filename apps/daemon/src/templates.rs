//! Team templates of the user's own, for all projects or one, and which thread works with which.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, ProjectId, TeamTemplate, ThreadId};
use serde::{Deserialize, Serialize};

const FILE: &str = "team-templates.json";

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    #[serde(default)]
    templates: Vec<TeamTemplate>,
    #[serde(default)]
    threads: BTreeMap<ThreadId, String>,
}

#[derive(Default)]
pub struct Templates {
    path: Option<PathBuf>,
    kept: Kept,
}

impl Templates {
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let kept = crate::private::load(&path).unwrap_or_default();
        Self { path: Some(path), kept }
    }

    pub fn all(&self) -> &[TeamTemplate] {
        &self.kept.templates
    }

    /// The one of that name for `project`: the project's own before the one for every project.
    pub fn find(&self, name: &str, project: Option<ProjectId>) -> Option<&TeamTemplate> {
        let named = || self.kept.templates.iter().filter(move |it| it.name == name);
        named()
            .find(|it| it.project.is_some() && it.project == project)
            .or_else(|| named().find(|it| it.project.is_none()))
    }

    /// The threads that work with a template, with its name.
    pub fn threads(&self) -> &BTreeMap<ThreadId, String> {
        &self.kept.threads
    }

    pub fn choose(&mut self, thread: ThreadId, name: Option<String>) -> Result<(), Failure> {
        match name {
            Some(name) => self.kept.threads.insert(thread, name),
            None => self.kept.threads.remove(&thread),
        };
        self.write()
    }

    /// Adds the template, or replaces the one of the same name for the same place.
    pub fn set(&mut self, template: TeamTemplate) -> Result<(), Failure> {
        let template = TeamTemplate { name: template.name.trim().to_owned(), ..template };
        if template.name.is_empty() {
            return Err(Failure::new(FailureKind::Invalid, "a template needs a name"));
        }
        let at = self
            .kept
            .templates
            .iter()
            .position(|it| it.name == template.name && it.project == template.project);
        match at {
            Some(at) => self.kept.templates[at] = template,
            None => self.kept.templates.push(template),
        }
        self.write()
    }

    /// Threads that worked with it and find no other of that name keep its base, which the caller keeps. `of` says in
    /// which project a thread is.
    pub fn remove(
        &mut self,
        name: &str,
        project: Option<ProjectId>,
        of: impl Fn(ThreadId) -> Option<ProjectId>,
    ) -> Result<(), Failure> {
        self.kept.templates.retain(|it| !(it.name == name && it.project == project));
        let mut threads = std::mem::take(&mut self.kept.threads);
        threads.retain(|thread, it| it != name || self.find(name, of(*thread)).is_some());
        self.kept.threads = threads;
        self.write()
    }

    fn write(&self) -> Result<(), Failure> {
        let Some(path) = &self.path else { return Ok(()) };
        let internal = |error: String| Failure::new(FailureKind::Internal, error);
        let written = serde_json::to_vec_pretty(&self.kept).map_err(|error| internal(error.to_string()))?;
        crate::private::write(path, &written).map_err(|error| internal(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crucible_proto::{ModelClass, Team};

    fn template(name: &str, project: Option<ProjectId>) -> TeamTemplate {
        TeamTemplate {
            name: name.into(),
            project,
            base: Team::Balanced,
            workers: [ModelClass::Cheap; 4],
            advisor_elsewhere: false,
        }
    }

    #[test]
    fn a_project_has_its_own_before_the_one_for_all() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        let project = ProjectId::new();
        let mut templates = Templates::open(&profile);
        templates.set(template("careful", None)).unwrap();
        templates.set(template(" careful ", Some(project))).unwrap();
        assert!(templates.set(template(" ", None)).is_err());
        assert_eq!(templates.find("careful", Some(project)).unwrap().project, Some(project));
        assert_eq!(templates.find("careful", None).unwrap().project, None);
        let thread = ThreadId::new();
        templates.choose(thread, Some("careful".into())).unwrap();
        // One of another project does not find the one that is left.
        let other = ThreadId::new();
        templates.choose(other, Some("careful".into())).unwrap();
        let of = |it| (it == thread).then_some(project);
        templates.remove("careful", None, of).unwrap();
        assert!(!templates.threads().contains_key(&other));
        let again = Templates::open(&profile);
        assert_eq!(again.all().len(), 1);
        assert_eq!(again.threads().get(&thread).map(String::as_str), Some("careful"));
        let mut again = again;
        again.remove("careful", Some(project), of).unwrap();
        assert!(again.threads().is_empty());
    }

    #[test]
    fn templates_that_cannot_be_read_are_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let cut = r#"{ "templates": [{ "name": "careful" "#;
        std::fs::write(dir.path().join(FILE), cut).unwrap();
        let mut templates = Templates::open(&Profile::new(dir.path()));
        templates.set(template("quick", None)).unwrap();
        let mut files = std::fs::read_dir(dir.path()).unwrap().map(|it| it.unwrap().path());
        assert!(files.any(|it| std::fs::read_to_string(it).unwrap() == cut));
        assert_eq!(Templates::open(&Profile::new(dir.path())).all(), [template("quick", None)]);
    }
}
