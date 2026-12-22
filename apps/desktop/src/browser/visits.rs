//! The pages the user looked at last, for each project. They stay on this computer. After DevBench, see
//! THIRD_PARTY_NOTICES.md.

use crucible_proto::{ProjectId, Time};
use serde::{Deserialize, Serialize};

/// So many pages are kept of a project, and of so many projects.
const PAGES: usize = 50;
const PROJECTS: usize = 20;
/// Longer addresses carry something no one wants to find again.
const LONGEST: usize = 2048;
const LONGEST_TITLE: usize = 512;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Visit {
    pub url: String,
    #[serde(default)]
    pub title: String,
    pub at: Time,
}

/// Newest first, the projects too.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Visits(Vec<(Option<ProjectId>, Vec<Visit>)>);

impl Visits {
    pub fn of(&self, project: Option<ProjectId>) -> &[Visit] {
        self.0.iter().find(|it| it.0 == project).map_or(&[], |it| it.1.as_slice())
    }

    /// The page was gone to. One that is known already comes to the top.
    pub fn note(&mut self, project: Option<ProjectId>, url: &str, title: &str, at: Time) {
        let Some(url) = clean(url) else { return };
        let mut pages = match self.0.iter().position(|it| it.0 == project) {
            Some(at) => self.0.remove(at).1,
            None => Vec::new(),
        };
        pages.retain(|it| it.url != url);
        let title = title.chars().take(LONGEST_TITLE).collect();
        pages.insert(0, Visit { url, title, at });
        pages.truncate(PAGES);
        self.0.insert(0, (project, pages));
        self.0.truncate(PROJECTS);
    }

    /// The page that was gone to last says its title only later, or changes it.
    pub fn name(&mut self, project: Option<ProjectId>, url: &str, title: &str) {
        let Some(url) = clean(url) else { return };
        let of = self.0.iter_mut().find(|it| it.0 == project);
        if let Some(it) = of.and_then(|it| it.1.first_mut()).filter(|it| it.url == url && it.title != title) {
            it.title = title.chars().take(LONGEST_TITLE).collect();
        }
    }

    pub fn forget(&mut self, project: Option<ProjectId>, url: &str) {
        if let Some((_, pages)) = self.0.iter_mut().find(|it| it.0 == project) {
            pages.retain(|it| it.url != url);
        }
    }
}

/// Without a name and password in it. `None` for what is no page of the web.
fn clean(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://").filter(|it| matches!(it.0, "http" | "https"))?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (place, path) = rest.split_at(end);
    let host = place.rsplit_once('@').map_or(place, |it| it.1);
    let url = format!("{scheme}://{host}{path}");
    (!host.is_empty() && url.len() <= LONGEST).then_some(url)
}

/// The address as a person reads it: without the scheme, and without a lone slash.
pub fn short(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |it| it.1);
    match rest.strip_suffix('/') {
        Some(host) if !host.contains('/') => host,
        _ => rest,
    }
}

/// The host and port of an address.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |it| it.1);
    let place = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    if place.is_empty() { url } else { place }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_of_a_project_are_kept_newest_first() {
        let (mut visits, project) = (Visits::default(), Some(ProjectId::new()));
        visits.note(project, "http://localhost:5173/", "", 1);
        visits.note(project, "https://anna:secret@example.com/a?b", "Example", 2);
        visits.note(None, "https://example.com/", "", 3);
        let urls = |visits: &Visits| visits.of(project).iter().map(|it| it.url.clone()).collect::<Vec<_>>();
        assert_eq!(urls(&visits), ["https://example.com/a?b", "http://localhost:5173/"]);
        visits.note(project, "http://localhost:5173/", "", 4);
        visits.name(project, "http://localhost:5173/", "Writer");
        assert_eq!(
            visits.of(project)[0],
            Visit { url: "http://localhost:5173/".into(), title: "Writer".into(), at: 4 }
        );
        // No page of the web.
        for url in ["about:blank", "data:text/html,x", "file:///etc/passwd"] {
            visits.note(project, url, "", 5);
        }
        assert_eq!(urls(&visits).len(), 2);
        visits.forget(project, "http://localhost:5173/");
        assert_eq!(urls(&visits), ["https://example.com/a?b"]);
        for at in 0..70 {
            visits.note(project, &format!("http://localhost/{at}"), "", at);
        }
        assert_eq!(visits.of(project).len(), PAGES);
        let read: Visits = serde_json::from_str(&serde_json::to_string(&visits).unwrap()).unwrap();
        assert_eq!(read, visits);
    }

    #[test]
    fn addresses_are_shortened_for_reading() {
        assert_eq!(short("http://localhost:5173/"), "localhost:5173");
        assert_eq!(short("https://example.com/a/?b#c"), "example.com/a/?b#c");
        assert_eq!(host("https://example.com:8080/a"), "example.com:8080");
    }
}
