//! The found projects as the page lists them: the folders of one repository together, the latest first, and the
//! folders without one below. The rules are those of DevBench, see THIRD_PARTY_NOTICES.md.

use std::collections::BTreeSet;
use std::path::Path;

use crucible_proto::{KnownProject, Time};

/// What nobody worked on for so long is not suggested.
const RECENT: Time = 30 * 24 * 3_600_000;
const FEW: u32 = 3;

pub struct Group<'a> {
    pub key: String,
    pub name: String,
    pub projects: Vec<&'a KnownProject>,
}

impl Group<'_> {
    pub fn threads(&self) -> u32 {
        self.projects.iter().map(|it| it.threads).sum()
    }

    pub fn latest(&self) -> Option<Time> {
        self.projects.iter().filter_map(|it| it.latest).max()
    }
}

/// The last part of a path, and what is before it.
pub fn split(root: &str) -> (&str, &str) {
    root.split_at(root.trim_end_matches(['/', '\\']).rfind(['/', '\\']).map_or(0, |it| it + 1))
}

/// The repositories, and the folders that are none.
pub fn groups(known: &[KnownProject]) -> (Vec<Group<'_>>, Vec<&KnownProject>) {
    let mut groups: Vec<Group> = Vec::new();
    for project in known.iter().filter(|it| it.git) {
        let key = project.repository.as_deref().map_or_else(|| project.root.clone(), str::to_lowercase);
        if let Some(group) = groups.iter_mut().find(|it| it.key == key) {
            group.projects.push(project);
            continue;
        }
        let of = project.repository.as_ref().and_then(|it| it.split_once('/'));
        let name = of.map_or(split(&project.root).1, |it| it.1).to_owned();
        groups.push(Group { key, name, projects: vec![project] });
    }
    groups.sort_by(|a, b| {
        b.latest().cmp(&a.latest()).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    (groups, known.iter().filter(|it| !it.git).collect())
}

/// What is chosen before the user chooses: the repositories with several conversations lately.
pub fn recent(known: &[KnownProject], here: impl Fn(&str) -> bool, now: Time) -> BTreeSet<String> {
    let lately = |it: &KnownProject| it.latest.is_some_and(|it| it >= now.saturating_sub(RECENT));
    let fit = known.iter().filter(|it| it.git && it.threads >= FEW && lately(it) && !here(&it.root));
    fit.map(|it| it.root.clone()).collect()
}

/// What one click chooses: these, or else all that are not here yet, or else all.
pub fn usual(known: &[KnownProject], here: impl Fn(&str) -> bool, now: Time) -> BTreeSet<String> {
    let recent = recent(known, &here, now);
    if !recent.is_empty() {
        return recent;
    }
    let all = || known.iter().map(|it| it.root.clone());
    let new: BTreeSet<String> = all().filter(|it| !here(it)).collect();
    if new.is_empty() { all().collect() } else { new }
}

/// Whether both paths are the same folder, as far as one sees it.
pub fn same(one: &str, other: &str) -> bool {
    let plain = |it: &str| {
        let it = it.replace('\\', "/");
        let it = it.trim_end_matches('/');
        if cfg!(windows) { it.to_lowercase() } else { it.to_owned() }
    };
    Path::new(one) == Path::new(other) || plain(one) == plain(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Time = 24 * 3_600_000;
    const NOW: Time = 100 * DAY;

    fn project(root: &str, repository: Option<&str>, threads: u32, days: Time) -> KnownProject {
        KnownProject {
            root: root.into(),
            threads,
            latest: Some(NOW - days * DAY),
            git: root.starts_with("/code"),
            repository: repository.map(Into::into),
            ..KnownProject::default()
        }
    }

    #[test]
    fn folders_of_one_repository_stand_together() {
        let known = [
            project("/code/a", None, 1, 9),
            project("/code/b", Some("github.com/team/Tool"), 2, 5),
            project("/notes", None, 4, 1),
            project("/code/c", Some("github.com/team/tool"), 3, 2),
        ];
        let (repositories, other) = groups(&known);
        let told: Vec<_> =
            repositories.iter().map(|it| (&*it.name, it.projects.len(), it.threads())).collect();
        assert_eq!(told, [("team/Tool", 2, 5), ("a", 1, 1)]);
        assert_eq!(other.iter().map(|it| &*it.root).collect::<Vec<_>>(), ["/notes"]);
    }

    #[test]
    fn what_was_worked_on_lately_is_suggested() {
        let known = [
            project("/code/old", None, 9, 40),
            project("/code/few", None, 2, 1),
            project("/code/busy", None, 3, 1),
            project("/notes", None, 9, 1),
        ];
        let set = |it: &[&str]| it.iter().map(|it| it.to_string()).collect::<BTreeSet<_>>();
        assert_eq!(usual(&known, |_| false, NOW), set(&["/code/busy"]));
        // It is a project already.
        let here = |it: &str| it == "/code/busy";
        assert_eq!(recent(&known, here, NOW), set(&[]));
        assert_eq!(usual(&known, here, NOW), set(&["/code/old", "/code/few", "/notes"]));
        assert_eq!(usual(&known, |_| true, NOW).len(), 4);
    }

    #[test]
    fn a_path_is_told_from_its_name() {
        assert_eq!(split("/code/idea"), ("/code/", "idea"));
        assert_eq!(split("C:\\code\\idea\\"), ("C:\\code\\", "idea\\"));
        assert!(same("/code/idea/", "/code/idea"));
        assert_eq!(same("C:\\Code", "c:/code"), cfg!(windows));
    }
}
