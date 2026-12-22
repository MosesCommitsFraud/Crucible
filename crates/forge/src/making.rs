//! Makes a repository on a server, for a folder that is on none yet. GitHub is asked elsewhere.

use crucible_proto::{Failure, FailureKind, ForgeHost, HostKind, Service};
use serde_json::{Value, json};
use tokio::process::Command;

use crate::forgejo::{self, SignIn};
use crate::read::{list, part, text};
use crate::remote::{Remote, Way};
use crate::run::run;
use crate::{Azure, Bitbucket, Forgejo, GitLab, keys};

/// A repository that was just made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    /// With its owner, as the server writes it.
    pub name: String,
    pub page: String,
    pub ssh: String,
    pub https: String,
}

const GITLAB: &str = "gitlab.com";
const AZURE: &str = "dev.azure.com";

/// The servers a repository can be made on, and who is signed in there.
pub async fn hosts() -> Vec<ForgeHost> {
    let (gitlab, bitbucket, forgejo, azure) = tokio::join!(gitlab(), bitbucket(), forgejo(), azure());
    vec![gitlab, bitbucket, forgejo, azure]
}

/// Makes `repository`, such as `team/app`, on one of the [`hosts`].
pub async fn make(host: &ForgeHost, repository: &str, private: bool) -> Result<Made, Failure> {
    let folder = std::env::temp_dir();
    let remote = Remote { host: host.name.clone(), path: repository.to_owned(), way: Way::Https };
    match host.kind {
        HostKind::Gitlab => GitLab::new(&folder, &remote).make(private).await,
        HostKind::Forgejo => {
            // Somebody may have signed in elsewhere meanwhile.
            let sign_in = forgejo::any().await.filter(|it| server(it) == host.name);
            Forgejo::new(&folder, &remote, sign_in).make(private).await
        }
        HostKind::Bitbucket => match Bitbucket::new(&remote) {
            Some(it) => it.make(private).await,
            None => Err(no_name()),
        },
        HostKind::Azure => {
            let parts: Vec<_> = repository.split('/').map(str::trim).filter(|it| !it.is_empty()).collect();
            let [organization, project, name] = parts[..] else { return Err(no_name()) };
            let path = format!("{}/{}/_git/{}", part(organization), part(project), part(name));
            let remote = Remote { host: AZURE.into(), path, way: Way::Https };
            Azure::new(&folder, &remote).ok_or_else(no_name)?.make().await
        }
        HostKind::Github => Err(crucible_proto::Reason::NotOffered.into()),
    }
}

fn no_name() -> Failure {
    Failure::new(FailureKind::Invalid, "a repository is called like owner/name")
}

/// Its own server may be the one `glab` asks by itself.
async fn gitlab() -> ForgeHost {
    let folder = std::env::temp_dir();
    let mut command = Command::new("glab");
    command.args(["config", "get", "host"]);
    let said = run(command, &folder, "").await.ok().filter(|it| it.fine).map(|it| it.out);
    let said = said.map(|it| it.trim().trim_start_matches("https://").to_owned());
    let name = said.filter(|it| !it.is_empty()).unwrap_or_else(|| GITLAB.into());
    let remote = Remote { host: name.clone(), path: String::new(), way: Way::Https };
    ForgeHost { kind: HostKind::Gitlab, account: GitLab::new(&folder, &remote).account().await, name }
}

async fn bitbucket() -> ForgeHost {
    let account = match keys::key(Service::Bitbucket, "") {
        // One that may not say whose it is can still make a repository.
        Some(key) => keys::owner(&key).await.ok(),
        None => None,
    };
    ForgeHost { kind: HostKind::Bitbucket, name: "bitbucket.org".into(), account }
}

async fn azure() -> ForgeHost {
    ForgeHost { kind: HostKind::Azure, name: AZURE.into(), account: Azure::account().await }
}

async fn forgejo() -> ForgeHost {
    let sign_in = forgejo::any().await;
    let name = sign_in.as_ref().map(|it| server(it).to_owned()).unwrap_or_default();
    let account = match sign_in {
        Some(_) => {
            let remote = Remote { host: name.clone(), path: String::new(), way: Way::Https };
            Forgejo::new(&std::env::temp_dir(), &remote, sign_in).account().await
        }
        None => None,
    };
    ForgeHost { kind: HostKind::Forgejo, name, account }
}

/// Its address as it is read, without `https://`.
fn server(sign_in: &SignIn) -> &str {
    sign_in.base.split_once("://").map_or(sign_in.base.as_str(), |it| it.1)
}

impl GitLab {
    async fn account(&self) -> Option<String> {
        self.ask("user").await.ok()?["username"].as_str().map(str::to_owned)
    }

    /// Makes the project this is about.
    pub async fn make(&self, private: bool) -> Result<Made, Failure> {
        let (group, name) = self.project.rsplit_once('/').ok_or_else(no_name)?;
        let space = self.ask(&format!("namespaces/{}", part(group))).await?;
        let seen = if private { "private" } else { "public" };
        let body = json!({ "name": name, "path": name, "namespace_id": space["id"], "visibility": seen });
        let said = self.send("POST", "projects", &body).await?;
        Ok(Made {
            name: text(&said["path_with_namespace"]),
            page: text(&said["web_url"]),
            ssh: text(&said["ssh_url_to_repo"]),
            https: text(&said["http_url_to_repo"]),
        })
    }
}

impl Forgejo {
    async fn account(&self) -> Option<String> {
        self.ask("user").await.ok()?["login"].as_str().map(str::to_owned)
    }

    /// Makes the repository this is about, for the user or for a group of theirs.
    pub async fn make(&self, private: bool) -> Result<Made, Failure> {
        let (owner, name) = self.project.split_once('/').ok_or_else(no_name)?;
        let me = text(&self.ask("user").await?["login"]);
        let own = me.eq_ignore_ascii_case(owner);
        let place = if own { "user/repos".into() } else { format!("orgs/{}/repos", part(owner)) };
        let said = self.send("POST", &place, &json!({ "name": name, "private": private })).await?;
        Ok(Made {
            name: text(&said["full_name"]),
            page: text(&said["html_url"]),
            ssh: text(&said["ssh_url"]),
            https: text(&said["clone_url"]),
        })
    }
}

impl Bitbucket {
    /// Makes the repository this is about.
    pub async fn make(&self, private: bool) -> Result<Made, Failure> {
        let body = json!({ "scm": "git", "is_private": private });
        let said = self.send("POST", self.at("").trim_end_matches('/'), &body).await?;
        let way = |name: &str| {
            let all = list(&said["links"]["clone"]).iter();
            all.clone().find(|it| it["name"] == name).map(|it: &Value| text(&it["href"])).unwrap_or_default()
        };
        Ok(Made {
            name: text(&said["full_name"]),
            page: text(&said["links"]["html"]["href"]),
            ssh: way("ssh"),
            https: way("https"),
        })
    }
}

impl Azure {
    /// Makes the repository this is about. The project says who sees it.
    pub async fn make(&self) -> Result<Made, Failure> {
        let body = json!({ "name": self.repository });
        let said = self.send("POST", &self.at("git/repositories"), &body).await?;
        let (project, name) = (text(&said["project"]["name"]), text(&said["name"]));
        Ok(Made {
            name: format!("{project}/{name}"),
            page: text(&said["webUrl"]),
            ssh: text(&said["sshUrl"]),
            https: text(&said["remoteUrl"]),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::Who;

    #[test]
    fn a_server_is_named_without_how_it_is_reached() {
        let sign_in = |base: &str| SignIn { base: base.into(), who: Who::Token(String::new()) };
        assert_eq!(server(&sign_in("https://codeberg.org")), "codeberg.org");
        assert_eq!(server(&sign_in("http://home:3000/git")), "home:3000/git");
    }

    #[tokio::test]
    async fn a_repository_needs_an_owner() {
        let gitlab =
            GitLab::new(Path::new("."), &Remote { host: GITLAB.into(), path: "app".into(), way: Way::Https });
        assert_eq!(gitlab.make(true).await.unwrap_err().kind, FailureKind::Invalid);
        let azure = ForgeHost { kind: HostKind::Azure, name: AZURE.into(), account: Some("anna".into()) };
        assert_eq!(make(&azure, "tools/app", true).await.unwrap_err().kind, FailureKind::Invalid);
    }
}
