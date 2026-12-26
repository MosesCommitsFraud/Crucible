//! Where a repository is on a server, read from its address.

/// `owner/name` on GitHub. GitLab puts groups in groups, so there may be more parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    /// With the port, if a page of it has one.
    pub host: String,
    pub path: String,
    pub way: Way,
}

/// How Git gets there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Https,
    /// `http`, as servers at home often have it.
    Plain,
    Shell,
}

impl Remote {
    /// Takes what Git takes: `https://host/path.git`, `ssh://git@host:22/path` and `git@host:path`.
    pub fn read(address: &str) -> Option<Self> {
        let address = address.trim();
        let (host, path, way) = match address.split_once("://") {
            Some((scheme, rest)) => {
                let (host, path) = rest.split_once('/')?;
                let host = host.rsplit('@').next()?;
                match scheme {
                    "https" => (host, path, Way::Https),
                    "http" => (host, path, Way::Plain),
                    // The port is that of the shell, not of the pages.
                    "ssh" | "git+ssh" => (host.split(':').next()?, path, Way::Shell),
                    _ => return None,
                }
            }
            None => {
                let (host, path) = address.split_once(':')?;
                // `C:\work` is a folder.
                if host.len() < 2 || host.contains(['/', '\\']) || path.starts_with('\\') {
                    return None;
                }
                (host.rsplit('@').next()?, path, Way::Shell)
            }
        };
        let path = path.trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        let host = host.to_lowercase();
        // Where a firewall lets only pages through, both also take the shell under another name.
        let host = match host.as_str() {
            "altssh.gitlab.com" => "gitlab.com".into(),
            "ssh.github.com" => "github.com".into(),
            _ => host,
        };
        (!host.is_empty() && path.contains('/')).then(|| Self { host, path: path.to_owned(), way })
    }

    /// The host without its port.
    pub fn name(&self) -> &str {
        self.host.split(':').next().unwrap_or_default()
    }
}

/// An address as it can be told to others: without a password, and without a token in the place of a name. `ssh` needs
/// the name of the user.
pub fn without_login(address: &str) -> String {
    let address = address.trim();
    let Some((scheme, rest)) = address.split_once("://") else { return address.to_owned() };
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let (login, host) = host.rsplit_once('@').map_or((None, host), |(login, host)| (Some(login), host));
    let shell = matches!(scheme, "ssh" | "git+ssh" | "ssh+git");
    let name = login.and_then(|it| it.split(':').next()).filter(|it| shell && !it.is_empty());
    let path = if shell { path } else { path.split(['?', '#']).next().unwrap_or_default() };
    match name {
        Some(name) => format!("{scheme}://{name}@{host}/{path}"),
        None => format!("{scheme}://{host}/{path}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_is_left_out_of_an_address() {
        for (address, said) in [
            ("https://me:secret@a.b/c/d.git", "https://a.b/c/d.git"),
            ("https://token@a.b:8443/c/d?private_token=x", "https://a.b:8443/c/d"),
            ("https://odd@name:se@a.b/c/d", "https://a.b/c/d"),
            ("ssh://git:secret@a.b:22/c/d.git", "ssh://git@a.b:22/c/d.git"),
            ("git@a.b:c/d.git", "git@a.b:c/d.git"),
        ] {
            assert_eq!(without_login(address), said);
        }
    }

    #[test]
    fn an_address_is_read_as_git_takes_it() {
        let read = |it: &str| Remote::read(it).map(|it| (it.host, it.path));
        let work = Some(("git.work.org".to_owned(), "team/app/core".to_owned()));
        assert_eq!(read("git@git.work.org:team/app/core.git"), work);
        assert_eq!(read("ssh://git@git.work.org:2222/team/app/core.git"), work);
        assert_eq!(read("https://me:secret@Git.Work.org/team/app/core/"), work);
        assert_eq!(read("https://git.work.org:8443/a/b").unwrap().0, "git.work.org:8443");
        assert_eq!(read("ssh://git@altssh.gitlab.com:443/a/b.git").unwrap().0, "gitlab.com");
        assert_eq!(read("ssh://git@ssh.github.com:443/a/b.git").unwrap().0, "github.com");
        for none in
            ["C:\\work\\app", "C:/work/app", "/work/app", "../app", "file:///work/app", "https://a.b/c"]
        {
            assert_eq!(read(none), None, "{none}");
        }
    }
}
