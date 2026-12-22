use crucible_proto::{Failure, Reason, Release, ReleaseDetail, ReleaseDraft};
use serde_json::{Value, json};

use super::{GitLab, MOST};
use crate::read::{instant, list, long, part, text};

impl GitLab {
    pub async fn releases(&self) -> Result<Vec<Release>, Failure> {
        let said = self.ask(&self.at(&format!("releases?per_page={MOST}"))).await?;
        let mut all: Vec<Release> = list(&said).iter().filter_map(release).collect();
        // They come the newest first, those of the future too.
        let newest = list(&said).iter().find(|it| it["upcoming_release"] != true);
        if let Some(it) = newest.and_then(|it| all.iter_mut().find(|release| it["tag_name"] == release.tag)) {
            it.latest = true;
        }
        Ok(all)
    }

    fn release_at(&self, tag: &str) -> String {
        self.at(&format!("releases/{}", part(tag)))
    }

    pub async fn release(&self, tag: &str) -> Result<ReleaseDetail, Failure> {
        let said = self.ask(&self.release_at(tag)).await?;
        Ok(ReleaseDetail {
            body: long(&said["description"]),
            url: text(&said["_links"]["self"]),
            author: text(&said["author"]["username"]),
            target: String::new(),
        })
    }

    pub async fn save_release(&self, was: Option<&str>, release: &ReleaseDraft) -> Result<(), Failure> {
        // GitLab knows neither drafts nor previews, and a tag cannot be changed.
        if release.draft || release.prerelease || was.is_some_and(|it| it != release.tag) {
            return Err(Reason::NotOffered.into());
        }
        let mut asked = json!({ "name": release.name, "description": release.body });
        if was.is_some() {
            return self.send("PUT", &self.release_at(&release.tag), &asked).await.map(drop);
        }
        asked["tag_name"] = release.tag.as_str().into();
        // Without it GitLab takes only a tag that is there.
        asked["ref"] = if release.target.is_empty() {
            self.ask(&self.at("")).await?["default_branch"].take()
        } else {
            release.target.as_str().into()
        };
        self.send("POST", &self.at("releases"), &asked).await.map(drop)
    }

    /// The tag stays.
    pub async fn delete_release(&self, tag: &str) -> Result<(), Failure> {
        self.say("DELETE", &self.release_at(tag), None).await.map(drop)
    }
}

fn release(said: &Value) -> Option<Release> {
    Some(Release {
        tag: said["tag_name"].as_str().filter(|it| !it.is_empty())?.to_owned(),
        name: text(&said["name"]),
        draft: false,
        prerelease: false,
        latest: false,
        at: instant(&said["released_at"]),
    })
}
