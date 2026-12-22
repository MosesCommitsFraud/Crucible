//! Azure DevOps has an address of its own for each way to get there.

use crate::remote::{Remote, Way};

#[derive(Debug, PartialEq, Eq)]
pub struct Place {
    pub organization: String,
    pub project: String,
    pub repository: String,
}

pub fn read(remote: &Remote) -> Option<Place> {
    let parts: Option<Vec<String>> = remote.path.split('/').map(decoded).collect();
    let mut parts = parts?.into_iter().peekable();
    let old = remote.name().strip_suffix(".visualstudio.com");
    if remote.way == Way::Shell {
        // `v3/organization/project/repository`
        parts.next().filter(|it| it == "v3")?;
        let found = Place { organization: parts.next()?, project: parts.next()?, repository: parts.next()? };
        return parts.next().is_none().then_some(found);
    }
    // `organization/project/_git/repository`, where the older name of the server has the organization.
    let organization = match old {
        Some(organization) => organization.to_owned(),
        None => parts.next()?,
    };
    parts.next_if(|it| old.is_some() && it.eq_ignore_ascii_case("DefaultCollection"));
    let project = parts.next()?;
    let place = if project == "_git" {
        // The first repository of a project has its name.
        let project = parts.next()?;
        Place { organization, repository: project.clone(), project }
    } else {
        parts.next().filter(|it| it == "_git")?;
        Place { organization, project, repository: parts.next()? }
    };
    parts.next().is_none().then_some(place)
}

/// A part of an address as it is written, `My%20Project`.
fn decoded(said: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(said.len());
    let mut rest = said.bytes();
    while let Some(it) = rest.next() {
        if it == b'%' {
            let digits = [rest.next()?, rest.next()?];
            bytes.push(u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?);
        } else {
            bytes.push(it);
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_addresses_of_a_repository_lead_to_it() {
        let place = |address: &str| read(&Remote::read(address).unwrap());
        let wanted = |project: &str, repository: &str| {
            Some(Place {
                organization: "work".into(),
                project: project.into(),
                repository: repository.into(),
            })
        };
        assert_eq!(
            place("https://work@dev.azure.com/work/My%20Project/_git/app"),
            wanted("My Project", "app")
        );
        assert_eq!(place("https://dev.azure.com/work/_git/app"), wanted("app", "app"));
        assert_eq!(place("git@ssh.dev.azure.com:v3/work/My%20Project/app"), wanted("My Project", "app"));
        assert_eq!(place("work@vs-ssh.visualstudio.com:v3/work/tools/app"), wanted("tools", "app"));
        assert_eq!(
            place("https://work.visualstudio.com/DefaultCollection/tools/_git/app"),
            wanted("tools", "app")
        );
        assert_eq!(place("https://work.visualstudio.com/tools/_git/app"), wanted("tools", "app"));
        assert_eq!(place("https://dev.azure.com/work/tools/_wiki/app"), None);
        assert_eq!(place("https://dev.azure.com/work/tools"), None);
    }
}
