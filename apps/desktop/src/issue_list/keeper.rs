//! The server that keeps issues.

use crucible_theme::{icons, programs};
use rune::Icon;

/// Without a name nothing is known of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Keeper {
    pub name: String,
    pub host: String,
}

/// What stands between the address of a repository or a project and one of its issues.
const BETWEEN: [&str; 5] = ["/-/issues/", "/-/work_items/", "/_workitems/edit/", "/_workitems/", "/issues/"];

/// The host and the repository, such as `github.com` and `owner/name`.
pub fn place(url: &str) -> (&str, &str) {
    let rest = url.split_once("://").map_or(url, |it| it.1);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    (host, BETWEEN.into_iter().find_map(|it| path.rsplit_once(it)).map_or(path, |it| it.0))
}

/// The number in the address of an issue.
pub fn number(url: &str) -> Option<u64> {
    let ends = BETWEEN.into_iter().find_map(|it| url.rsplit_once(it))?.1;
    ends.split(['/', '?', '#']).next()?.parse().ok()
}

impl Keeper {
    /// By the address of an issue or of a repository.
    pub fn of(url: &str) -> Self {
        let host = place(url).0.to_lowercase();
        let has = |part: &str| host.split('.').any(|it| it == part);
        let name = if has("github") || host.ends_with(".ghe.com") {
            "GitHub"
        } else if has("gitlab") || url.contains("/-/") {
            "GitLab"
        } else if host == "dev.azure.com" || host.ends_with(".visualstudio.com") {
            "Azure DevOps"
        } else {
            &host
        };
        Self { name: name.to_owned(), host: host.clone() }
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
        let of = |url: &str| {
            let it = Keeper::of(url);
            (it.name, it.host)
        };
        let named = |name: &str, host: &str| (name.to_owned(), host.to_owned());
        assert_eq!(of("https://github.com/o/r/issues/7"), named("GitHub", "github.com"));
        assert_eq!(of("github.example.org/o/r"), named("GitHub", "github.example.org"));
        assert_eq!(of("https://git.example.org/a/b/-/issues/1"), named("GitLab", "git.example.org"));
        assert_eq!(
            of("https://code.example.org/a/b/issues/1"),
            named("code.example.org", "code.example.org")
        );
        assert_eq!(place("https://git.example.org/a/b/c/-/issues/12#note_3").1, "a/b/c");
        for (url, repository) in [
            ("https://dev.azure.com/o/p/_workitems/edit/9", "o/p"),
            ("https://github.com/o/issues/issues/9", "o/issues"),
            ("https://github.com/o/r/issues/9#issuecomment-1", "o/r"),
        ] {
            assert_eq!((place(url).1, number(url)), (repository, Some(9)));
        }
    }
}
