use crucible_proto::{Failure, Reason, Release, ReleaseDetail, ReleaseDraft};
use serde_json::{Value, json};

use super::{Forgejo, MOST};
use crate::read::{instant, list, long, part, text};

impl Forgejo {
    pub async fn releases(&self) -> Result<Vec<Release>, Failure> {
        let said = self.ask(&self.at(&format!("releases?{MOST}"))).await?;
        let mut all: Vec<Release> = list(&said).iter().filter_map(release).collect();
        if let Some(it) = all.iter_mut().find(|it| !it.draft && !it.prerelease) {
            it.latest = true;
        }
        Ok(all)
    }

    /// A draft is only in the list, an old one only under its tag.
    async fn tagged(&self, tag: &str) -> Result<Value, Failure> {
        let mut all = self.ask(&self.at(&format!("releases?{MOST}"))).await?;
        let found = all.as_array_mut().and_then(|all| all.iter_mut().find(|it| it["tag_name"] == tag));
        match found {
            Some(it) => Ok(it.take()),
            None => self.ask(&self.at(&format!("releases/tags/{}", part(tag)))).await,
        }
    }

    pub async fn release(&self, tag: &str) -> Result<ReleaseDetail, Failure> {
        let said = self.tagged(tag).await?;
        Ok(ReleaseDetail {
            body: long(&said["body"]),
            url: self.address(&said["html_url"]).unwrap_or_default(),
            author: text(&said["author"]["login"]),
            target: text(&said["target_commitish"]),
        })
    }

    async fn numbered(&self, tag: &str) -> Result<String, Failure> {
        let id = self.tagged(tag).await?["id"].as_u64().ok_or(Reason::Unknown)?;
        Ok(self.at(&format!("releases/{id}")))
    }

    pub async fn save_release(&self, was: Option<&str>, release: &ReleaseDraft) -> Result<(), Failure> {
        let mut asked = json!({
            "tag_name": release.tag, "name": release.name, "body": release.body,
            "draft": release.draft, "prerelease": release.prerelease,
        });
        if !release.target.is_empty() {
            asked["target_commitish"] = release.target.as_str().into();
        }
        match was {
            Some(was) => self.send("PATCH", &self.numbered(was).await?, &asked).await,
            None => self.send("POST", &self.at("releases"), &asked).await,
        }
        .map(drop)
    }

    /// The tag stays.
    pub async fn delete_release(&self, tag: &str) -> Result<(), Failure> {
        self.say("DELETE", &self.numbered(tag).await?, None).await.map(drop)
    }
}

fn release(said: &Value) -> Option<Release> {
    Some(Release {
        tag: said["tag_name"].as_str().filter(|it| !it.is_empty())?.to_owned(),
        name: text(&said["name"]),
        draft: said["draft"] == true,
        prerelease: said["prerelease"] == true,
        latest: false,
        at: instant(&said["published_at"]).or_else(|| instant(&said["created_at"])),
    })
}
