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
        // Nobody knows on which of them it is.
        HostKind::Forgejo => "host/owner/repo",
        HostKind::Bitbucket => "workspace/repository",
        HostKind::Azure => "organization/project/repository",
    }
}

pub fn mark(host: HostKind, look: &Look) -> El {
    let mark = match host {
        HostKind::Github => {
            return icon(&programs::GITHUB, size::ICON).color(look.theme.t.muted_foreground).a11y_hidden();
        }
        HostKind::Gitlab => &marks::GITLAB,
        HostKind::Forgejo => &marks::FORGEJO,
        HostKind::Bitbucket => &marks::BITBUCKET,
        HostKind::Azure => &marks::AZURE,
    };
    mark.build(size::ICON)
}

/// The address behind a short name. Anything else stays as it is.
pub fn address(host: HostKind, said: &str) -> String {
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
        (HostKind::Forgejo, [server, _, _]) if server.contains('.') => format!("https://{short}.git"),
        (HostKind::Bitbucket, [_, _]) => format!("https://bitbucket.org/{short}.git"),
        (HostKind::Azure, [organization, project, repository]) => {
            format!("https://dev.azure.com/{organization}/{project}/_git/{repository}")
        }
        _ => said.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_name_is_enough_for_a_known_server() {
        for (host, said, whole) in [
            (HostKind::Github, "team/tool", "https://github.com/team/tool.git"),
            (HostKind::Github, "team/tool.git", "https://github.com/team/tool.git"),
            (HostKind::Gitlab, "team/inner/tool", "https://gitlab.com/team/inner/tool.git"),
            (HostKind::Forgejo, "code.example.org/team/tool", "https://code.example.org/team/tool.git"),
            (HostKind::Bitbucket, "team/tool", "https://bitbucket.org/team/tool.git"),
            (HostKind::Azure, "team/idea/tool", "https://dev.azure.com/team/idea/_git/tool"),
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
