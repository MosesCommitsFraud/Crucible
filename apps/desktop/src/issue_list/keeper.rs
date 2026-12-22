//! Who keeps issues: a server with repositories, or a service that has only issues.

use crucible_proto::{IssueSource, Service};
use crucible_theme::{icons, programs};
use rune::Icon;

/// Without a name nothing is known of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keeper {
    pub name: String,
    pub host: String,
}

/// What stands between the address of a repository or a project and one of its issues.
const BETWEEN: [&str; 4] = ["/-/issues/", "/-/work_items/", "/_workitems/", "/issues/"];

/// The host and the repository, such as `github.com` and `owner/name`.
pub fn place(url: &str) -> (&str, &str) {
    let rest = url.split_once("://").map_or(url, |it| it.1);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    (host, BETWEEN.into_iter().find_map(|it| path.split_once(it)).map_or(path, |it| it.0))
}

/// The number in the address of an issue.
pub fn number(url: &str) -> Option<u64> {
    let ends = BETWEEN.into_iter().find_map(|it| url.split_once(it))?.1;
    ends.split(['/', '?', '#']).next()?.parse().ok()
}

impl Keeper {
    /// By where the issues of a project are, and the address of one of them or of its repository.
    pub fn of(source: Option<&IssueSource>, url: Option<&str>) -> Option<Self> {
        let host = url.map(|it| place(it).0.to_lowercase());
        if let Some(source) = source {
            let usual = match source.service {
                Service::Linear => "linear.app",
                Service::Jira => "atlassian.net",
                Service::Bitbucket => "bitbucket.org",
                Service::Github => "github.com",
            };
            let name = crate::services::name(source.service).to_owned();
            return Some(Self { name, host: host.unwrap_or_else(|| usual.to_owned()) });
        }
        let host = host?;
        let has = |part: &str| host.split('.').any(|it| it == part);
        let name = if has("github") || host.ends_with(".ghe.com") {
            "GitHub"
        } else if has("gitlab") || url.is_some_and(|it| it.contains("/-/")) {
            "GitLab"
        } else if host == "bitbucket.org" {
            "Bitbucket"
        } else if host == "dev.azure.com" || host.ends_with(".visualstudio.com") {
            "Azure DevOps"
        } else {
            &host
        };
        Some(Self { name: name.to_owned(), host: host.clone() })
    }

    pub fn sign(&self) -> &'static Icon {
        if self.name == "GitHub" { &programs::GITHUB } else { &icons::PLUG_2 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_says_who_keeps_them() {
        let of = |url: &str| Keeper::of(None, Some(url)).map(|it| (it.name, it.host)).unwrap();
        let named = |name: &str, host: &str| (name.to_owned(), host.to_owned());
        assert_eq!(of("https://github.com/o/r/issues/7"), named("GitHub", "github.com"));
        assert_eq!(of("github.example.org/o/r"), named("GitHub", "github.example.org"));
        assert_eq!(of("https://git.example.org/a/b/-/issues/1"), named("GitLab", "git.example.org"));
        assert_eq!(
            of("https://code.example.org/a/b/issues/1"),
            named("code.example.org", "code.example.org")
        );
        assert_eq!(Keeper::of(None, None), None);
        let linear = IssueSource { service: Service::Linear, account: String::new(), place: "ENG".into() };
        assert_eq!(Keeper::of(Some(&linear), None).unwrap().host, "linear.app");
        assert_eq!(place("https://git.example.org/a/b/c/-/issues/12#note_3").1, "a/b/c");
    }
}
