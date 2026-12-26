//! The kinds of servers that a repository can be cloned from by a short name.

use crucible_kit::Look;
use crucible_proto::HostKind;
use crucible_theme::{marks, programs, size};
use rune::{El, icon};

/// What of an address is enough, which nobody has to translate.
pub fn hint(host: HostKind) -> &'static str {
    match host {
        HostKind::Github => "owner/repo",
        HostKind::Gitlab => "group/project",
        HostKind::Azure => "organization/project/repository",
    }
}

pub fn mark(host: HostKind, look: &Look) -> El {
    let mark = match host {
        HostKind::Github => {
            return icon(&programs::GITHUB, size::ICON).color(look.theme.t.muted_foreground).a11y_hidden();
        }
        HostKind::Gitlab => &marks::GITLAB,
        HostKind::Azure => &marks::AZURE,
    };
    mark.build(size::ICON)
}

/// The address behind a short name. Anything else stays as it is.
pub fn address(host: HostKind, said: &str) -> String {
    let server = match host {
        HostKind::Github => "github.com/",
        HostKind::Gitlab => "gitlab.com/",
        HostKind::Azure => "dev.azure.com/",
    };
    if let Some(short) = said.strip_prefix(server) {
        let whole = address(host, short);
        return if whole == short { format!("https://{said}") } else { whole };
    }
    let short = said.trim_matches('/');
    let parts: Vec<&str> = short.split('/').collect();
    if said.contains([':', '\\']) || said.starts_with(['/', '~', '.']) || parts.contains(&"") {
        return said.to_owned();
    }
    let short = short.strip_suffix(".git").unwrap_or(short);
    match (host, &parts[..]) {
        (HostKind::Github, [_, _]) => format!("https://github.com/{short}.git"),
        // Groups may stand in groups.
        (HostKind::Gitlab, [_, _, ..]) => format!("https://gitlab.com/{short}.git"),
        (HostKind::Azure, [organization, project, repository]) => {
            format!("https://dev.azure.com/{organization}/{project}/_git/{repository}")
        }
        _ => said.to_owned(),
    }
}

/// Whether it is still too little of a name to ask the server for it.
pub fn lacks_parts(host: HostKind, said: &str) -> bool {
    let whole = said.contains([':', '\\']) || said.starts_with(['/', '~', '.']);
    !whole && address(host, said) == said
}

/// The address behind an owner and a name, which most people mean on GitHub.
pub fn address_of_two(said: &str) -> String {
    let plain = |it: char| it.is_ascii_alphanumeric() || "-_./".contains(it);
    let first = said.chars().next().is_some_and(|it| it.is_ascii_alphanumeric());
    if first && said.chars().all(plain) { address(HostKind::Github, said) } else { said.to_owned() }
}

/// The address of the repository that a page belongs to, such as one of a file or a pull request. Anything else
/// stays as it is.
pub fn of_page(address: &str) -> String {
    let whole = || address.to_owned();
    let Some((scheme, rest)) = address.split_once("://").filter(|it| it.0.starts_with("http")) else {
        return whole();
    };
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    // Only GitLab has this in its addresses, and on every server.
    if let Some((repository, _)) = path.split_once("/-/") {
        return format!("{scheme}://{repository}");
    }
    let parts: Vec<&str> = path.split('/').filter(|it| !it.is_empty()).collect();
    // The user may stand before the name of the server.
    let server = parts.first().map(|it| it.rsplit('@').next().unwrap_or(it));
    match (server, &parts[..]) {
        (Some("github.com"), [server, owner, name, _, ..]) => {
            format!("{scheme}://{server}/{owner}/{name}")
        }
        _ => whole(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_leads_to_its_repository() {
        for (page, repository) in [
            ("https://github.com/team/tool/pull/3#issue", "https://github.com/team/tool"),
            ("https://github.com/team/tool/tree/main?tab=readme", "https://github.com/team/tool"),
            ("https://git.example.org/a/b/c/-/blob/main/x", "https://git.example.org/a/b/c"),
            ("https://anna@github.com/team/tool/tree/main/", "https://anna@github.com/team/tool"),
        ] {
            assert_eq!(of_page(page), repository);
        }
        for other in ["https://github.com/team/tool.git", "git@github.com:a/b.git", "https://x.org/a/b/c", ""]
        {
            assert_eq!(of_page(other), other);
        }
        assert_eq!(address_of_two("team/tool"), "https://github.com/team/tool.git");
        for other in ["../tool", "tool", "a/b/c", "git@host:a/b", "/srv/tool"] {
            assert_eq!(address_of_two(other), other);
        }
    }

    #[test]
    fn half_a_name_is_not_asked_for() {
        assert!(lacks_parts(HostKind::Github, "team/"));
        for whole in ["team/tool", "https://github.com/team", "git@github.com:team/tool.git"] {
            assert!(!lacks_parts(HostKind::Github, whole));
        }
    }

    #[test]
    fn a_short_name_is_enough_for_a_known_server() {
        for (host, said, whole) in [
            (HostKind::Github, "team/tool", "https://github.com/team/tool.git"),
            (HostKind::Github, "team/tool.git", "https://github.com/team/tool.git"),
            (HostKind::Gitlab, "team/inner/tool", "https://gitlab.com/team/inner/tool.git"),
            (HostKind::Azure, "team/idea/tool", "https://dev.azure.com/team/idea/_git/tool"),
            // The server may be written as well, as it stands in a browser.
            (HostKind::Github, "github.com/team/tool", "https://github.com/team/tool.git"),
            (HostKind::Gitlab, "gitlab.com/team/tool", "https://gitlab.com/team/tool.git"),
            (HostKind::Azure, "dev.azure.com/team/idea/tool", "https://dev.azure.com/team/idea/_git/tool"),
            (HostKind::Azure, "dev.azure.com/a/b/_git/c", "https://dev.azure.com/a/b/_git/c"),
        ] {
            assert_eq!(address(host, said), whole);
        }
        for whole in
            ["https://github.com/team/tool", "git@github.com:team/tool.git", "tool", "team/", "~/a/b"]
        {
            HostKind::ALL.into_iter().for_each(|it| assert_eq!(address(it, whole), whole));
        }
    }
}
