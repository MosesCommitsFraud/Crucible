//! Makes a repository on a server, for a folder that is on none yet. GitHub is asked elsewhere.

use crucible_proto::{Failure, FailureKind, ForgeHost, HostKind};
use serde_json::json;
use tokio::process::Command;

use crate::read::{part, text};
use crate::remote::{Remote, Way};
use crate::run::run;
use crate::{Azure, GitLab};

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
    let (gitlab, azure) = tokio::join!(gitlab(), azure());
    vec![gitlab, azure]
}

/// Makes `repository`, such as `team/app`, on one of the [`hosts`].
pub async fn make(host: &ForgeHost, repository: &str, private: bool) -> Result<Made, Failure> {
    let folder = std::env::temp_dir();
    let remote = Remote { host: host.name.clone(), path: repository.to_owned(), way: Way::Https };
    match host.kind {
        HostKind::Gitlab => GitLab::new(&folder, &remote).make(private).await,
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

async fn azure() -> ForgeHost {
    ForgeHost { kind: HostKind::Azure, name: AZURE.into(), account: Azure::account().await }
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

    #[tokio::test]
    async fn a_repository_needs_an_owner() {
        let gitlab =
            GitLab::new(Path::new("."), &Remote { host: GITLAB.into(), path: "app".into(), way: Way::Https });
        assert_eq!(gitlab.make(true).await.unwrap_err().kind, FailureKind::Invalid);
        let azure = ForgeHost { kind: HostKind::Azure, name: AZURE.into(), account: Some("anna".into()) };
        assert_eq!(make(&azure, "tools/app", true).await.unwrap_err().kind, FailureKind::Invalid);
    }
}
