//! The releases of a project on its forge, read and changed through `gh` like everything else there.

use std::path::Path;

use crucible_forge::Forge;
use crucible_proto::{Failure, Reason, Release, ReleaseDetail, ReleaseDraft};
use serde_json::Value;

use crate::forge::{act, ask, instant};

/// More than anybody scrolls through. The rest is on the forge.
const MOST: &str = "50";

pub async fn list(folder: &Path) -> Result<Vec<Release>, Failure> {
    if let Some(it) = Forge::of(folder).await {
        return it.releases().await;
    }
    let fields = "tagName,name,isDraft,isPrerelease,isLatest,publishedAt,createdAt";
    let said = ask(folder, &["release", "list", "--limit", MOST, "--json", fields]).await?;
    Ok(said.as_array().map_or(&[][..], Vec::as_slice).iter().filter_map(read).collect())
}

fn read(said: &Value) -> Option<Release> {
    let text = |name: &str| said[name].as_str().unwrap_or_default().to_owned();
    let tag = said["tagName"].as_str().filter(|it| !it.is_empty())?.to_owned();
    // A draft is not published, and GitHub writes a moment of long ago for it then.
    let draft = said["isDraft"].as_bool().unwrap_or(false);
    let at = if draft { "createdAt" } else { "publishedAt" };
    Some(Release {
        tag,
        name: text("name"),
        draft,
        prerelease: said["isPrerelease"].as_bool().unwrap_or(false),
        latest: said["isLatest"].as_bool().unwrap_or(false),
        at: said[at].as_str().and_then(instant),
    })
}

pub async fn detail(folder: &Path, tag: &str) -> Result<ReleaseDetail, Failure> {
    let tag = named(tag)?;
    if let Some(it) = Forge::of(folder).await {
        return it.release(tag).await;
    }
    let said = ask(folder, &["release", "view", tag, "--json", "body,url,author,targetCommitish"]).await?;
    let text = |it: &Value| it.as_str().unwrap_or_default().to_owned();
    Ok(ReleaseDetail {
        body: text(&said["body"]),
        url: text(&said["url"]),
        author: text(&said["author"]["login"]),
        target: text(&said["targetCommitish"]),
    })
}

/// Makes it, or changes the one that had the tag `was`.
pub async fn save(folder: &Path, was: Option<&str>, release: &ReleaseDraft) -> Result<(), Failure> {
    let tag = named(&release.tag)?;
    if let Some(it) = Forge::of(folder).await {
        return it.save_release(was, release).await;
    }
    let flag = |name: &str, on: bool| format!("--{name}={on}");
    let (draft, prerelease) = (flag("draft", release.draft), flag("prerelease", release.prerelease));
    let mut arguments = match was {
        Some(was) => vec!["release", "edit", named(was)?, "--tag", tag],
        None => vec!["release", "create", tag],
    };
    arguments.extend(["--title", release.name.as_str(), "--notes-file", "-", &draft, &prerelease]);
    let target = release.target.trim();
    if !target.is_empty() {
        arguments.extend(["--target", named(target)?]);
    }
    act(folder, &arguments, &release.body).await.map_err(|error| refused(&error))
}

/// The tag stays, since other things may point to it.
pub async fn delete(folder: &Path, tag: &str) -> Result<(), Failure> {
    let tag = named(tag)?;
    if let Some(it) = Forge::of(folder).await {
        return it.delete_release(tag).await;
    }
    act(folder, &["release", "delete", tag, "--yes"], "").await.map_err(|error| refused(&error))
}

/// What the forge writes about the pull requests since the release before.
pub async fn notes(folder: &Path, tag: &str, target: &str) -> Result<(String, String), Failure> {
    if Forge::of(folder).await.is_some() {
        return Err(Reason::NotOffered.into());
    }
    let tag = format!("tag_name={}", named(tag)?);
    let mut arguments =
        vec!["api", "repos/{owner}/{repo}/releases/generate-notes", "--method", "POST", "-f", &tag];
    let target = format!("target_commitish={}", target.trim());
    if !target.ends_with('=') {
        arguments.extend(["-f", &target]);
    }
    let said = ask(folder, &arguments).await?;
    let text = |name: &str| said[name].as_str().unwrap_or_default().to_owned();
    Ok((text("name"), text("body")))
}

/// A tag or branch, and nothing `gh` would take as an option.
fn named(said: &str) -> Result<&str, Failure> {
    let said = said.trim();
    if said.is_empty() || said.starts_with('-') || said.chars().any(char::is_whitespace) {
        return Err(Reason::Unknown.into());
    }
    Ok(said)
}

fn refused(error: &anyhow::Error) -> Failure {
    Failure::new(crucible_proto::FailureKind::Internal, format!("{error:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_is_read_as_the_forge_lists_it() {
        let said = serde_json::json!([
            { "tagName": "v2", "name": "Two", "isDraft": true, "isPrerelease": false, "isLatest": false,
              "createdAt": "2026-12-20T09:00:00Z", "publishedAt": "0001-01-01T00:00:00Z" },
            { "tagName": "v1", "name": "", "isDraft": false, "isPrerelease": true, "isLatest": true,
              "createdAt": "2026-12-01T09:00:00Z", "publishedAt": "2026-12-02T09:00:00Z" },
            { "tagName": "" },
        ]);
        let read: Vec<Release> = said.as_array().unwrap().iter().filter_map(read).collect();
        assert_eq!(read.len(), 2);
        assert!(read[0].draft && read[0].at == instant("2026-12-20T09:00:00Z"));
        assert!(read[1].prerelease && read[1].latest && read[1].at == instant("2026-12-02T09:00:00Z"));
    }

    #[test]
    fn nothing_is_taken_as_an_option() {
        for said in ["", " ", "--repo=other/one", "-R", "two words"] {
            assert!(named(said).is_err(), "{said}");
        }
        assert_eq!(named(" v1.2.0 ").unwrap(), "v1.2.0");
    }
}
