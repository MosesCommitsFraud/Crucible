//! The other way Git gets to the same repository. A computer may only have a key for `ssh`, or only a login for `https`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Shell,
    Https,
}

struct Parts<'a> {
    way: Way,
    host: &'a str,
    path: &'a str,
}

fn read(address: &str) -> Option<Parts<'_>> {
    let address = address.trim();
    let (way, host, path) = match address.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = rest.split_once('/')?;
            let way = match scheme {
                "ssh" => Way::Shell,
                "https" => Way::Https,
                _ => return None,
            };
            (way, host.rsplit('@').next()?, path)
        }
        None => {
            let (host, path) = address.split_once(':')?;
            // `C:\work` is a folder.
            if host.len() < 2 || host.contains(['/', '\\']) {
                return None;
            }
            (Way::Shell, host.rsplit('@').next()?, path)
        }
    };
    (!host.is_empty() && !path.is_empty()).then_some(Parts { way, host, path })
}

pub fn way_of(address: &str) -> Option<Way> {
    read(address).map(|it| it.way)
}

/// `None` where nobody can say what it would be, as with a port of its own.
pub fn over(address: &str, way: Way) -> Option<String> {
    let parts = read(address)?;
    if parts.way == way {
        return Some(address.trim().to_owned());
    }
    // What one of them would write in another way.
    let odd = |it: char| it.is_whitespace() || matches!(it, '%' | '?' | '#' | '\\' | '~');
    if parts.host.contains(':') || parts.path.starts_with('/') || parts.path.contains(odd) {
        return None;
    }
    let host = parts.host.to_ascii_lowercase();
    let steps: Vec<_> = parts.path.trim_end_matches('/').split('/').collect();
    Some(match (way, host.as_str(), steps.as_slice()) {
        // Azure has other hosts and another order for each.
        (Way::Https, "ssh.dev.azure.com", ["v3", owner, project, name]) => {
            format!("https://dev.azure.com/{owner}/{project}/_git/{name}")
        }
        (Way::Shell, "dev.azure.com", [owner, project, "_git", name]) => {
            format!("git@ssh.dev.azure.com:v3/{owner}/{project}/{name}")
        }
        (_, "ssh.dev.azure.com" | "dev.azure.com", _) => return None,
        (_, host, _) if host.ends_with(".visualstudio.com") => return None,
        (Way::Https, "ssh.bitbucket.org" | "altssh.bitbucket.org", _) => {
            format!("https://bitbucket.org/{}", parts.path)
        }
        (Way::Https, "altssh.gitlab.com", _) => format!("https://gitlab.com/{}", parts.path),
        (Way::Https, ..) => format!("https://{}/{}", parts.host, parts.path),
        (Way::Shell, ..) => format!("git@{}:{}", parts.host, parts.path),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_said_the_other_way() {
        let both = [
            ("git@a.b:c/d.git", "https://a.b/c/d.git"),
            ("git@ssh.dev.azure.com:v3/o/p/r", "https://dev.azure.com/o/p/_git/r"),
        ];
        for (shell, https) in both {
            assert_eq!(over(shell, Way::Https).as_deref(), Some(https));
            assert_eq!(over(https, Way::Shell).as_deref(), Some(shell));
            assert_eq!(over(shell, Way::Shell).as_deref(), Some(shell));
        }
        assert_eq!(over("ssh://git@a.b/c/d", Way::Https).as_deref(), Some("https://a.b/c/d"));
        for none in ["ssh://git@a.b:22/c/d", "https://a.b:8443/c/d", "git@a.b:/srv/d", "C:\\work", "/srv/d"] {
            let other = if way_of(none) == Some(Way::Https) { Way::Shell } else { Way::Https };
            assert_eq!(over(none, other), None, "{none}");
        }
    }
}
