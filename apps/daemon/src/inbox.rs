//! The notifications of the forge for the user, through `gh`, with the project here each is about.

use std::path::{Path, PathBuf};

use crucible_proto::{Failure, Notice, NoticeAct, NoticeKind, NoticeWhy, ProjectId, Reason};
use serde_json::Value;

use crate::forge::{act, ask, instant};

/// The forge says no more than this at once.
const PAGE: usize = 50;
/// The pages that are asked for at the same time, each lot only if the one before was full. These are more than
/// anybody reads through, and the rest is on the forge.
const PAGES: [std::ops::RangeInclusive<usize>; 3] = [1..=1, 2..=4, 5..=10];

/// `projects` are the folders of the projects here, to know which repository each one is.
pub async fn list(
    folder: &Path,
    all: bool,
    participating: bool,
    projects: &[(ProjectId, PathBuf)],
) -> Result<Vec<Notice>, Failure> {
    let mut notices: Vec<Notice> = Vec::new();
    for pages in PAGES {
        let asked: Vec<_> = pages
            .map(|page| {
                let folder = folder.to_owned();
                let path = format!(
                    "notifications?all={all}&participating={participating}&per_page={PAGE}&page={page}"
                );
                tokio::spawn(async move { ask(&folder, &["api", &path]).await })
            })
            .collect();
        let mut full = true;
        for page in asked {
            let said = page.await.map_err(|_| Failure::from(Reason::Unknown))??;
            let said = said.as_array().map_or(&[][..], Vec::as_slice);
            for notice in said.iter().filter(|it| !is_done(it)).filter_map(read) {
                // A new one in the meantime moves the last of a page to the next.
                if notices.iter().all(|it| it.id != notice.id) {
                    notices.push(notice);
                }
            }
            full &= said.len() >= PAGE;
        }
        if !full {
            break;
        }
    }
    let mut known = Vec::new();
    for (project, root) in projects {
        if let Ok(Some(url)) = crucible_git::origin(root).await
            && let Some(name) = repository(&url)
        {
            known.push((name, *project));
        }
    }
    for notice in &mut notices {
        let name = notice.repository.to_lowercase();
        notice.project = known.iter().find(|it| it.0 == name).map(|it| it.1);
    }
    Ok(notices)
}

/// Among all, GitHub also names those that were marked done. They are not unread, but were never read either.
fn is_done(said: &Value) -> bool {
    said["unread"] == false && said["last_read_at"].is_null()
}

fn read(said: &Value) -> Option<Notice> {
    let text = |it: &Value| it.as_str().unwrap_or_default().to_owned();
    let subject = &said["subject"];
    let kind = match subject["type"].as_str()? {
        "Issue" => NoticeKind::Issue,
        "PullRequest" => NoticeKind::PullRequest,
        "Release" => NoticeKind::Release,
        "Discussion" => NoticeKind::Discussion,
        "Commit" => NoticeKind::Commit,
        _ => NoticeKind::Other,
    };
    let why = match said["reason"].as_str().unwrap_or_default() {
        "review_requested" => NoticeWhy::ReviewRequested,
        "mention" | "team_mention" => NoticeWhy::Mention,
        "assign" => NoticeWhy::Assigned,
        "author" => NoticeWhy::Author,
        "comment" => NoticeWhy::Comment,
        "state_change" => NoticeWhy::StateChange,
        "ci_activity" => NoticeWhy::Checks,
        _ => NoticeWhy::Watching,
    };
    let repository = text(&said["repository"]["full_name"]);
    let api = subject["url"].as_str().unwrap_or_default();
    let number = matches!(kind, NoticeKind::Issue | NoticeKind::PullRequest)
        .then(|| api.rsplit('/').next()?.parse().ok())
        .flatten();
    let page = |it: &str| format!("https://github.com/{repository}/{it}");
    let url = match (kind, number) {
        (NoticeKind::Issue, Some(number)) => page(&format!("issues/{number}")),
        (NoticeKind::PullRequest, Some(number)) => page(&format!("pull/{number}")),
        (NoticeKind::Release, _) => page("releases"),
        (NoticeKind::Discussion, _) => page("discussions"),
        _ => text(&said["repository"]["html_url"]),
    };
    Some(Notice {
        id: text(&said["id"]),
        unread: said["unread"].as_bool().unwrap_or(false),
        why,
        kind,
        title: text(&subject["title"]),
        repository,
        project: None,
        number,
        updated: said["updated_at"].as_str().and_then(instant),
        url,
    })
}

/// `owner/name` of a repository on GitHub, from the address git fetches it from.
fn repository(url: &str) -> Option<String> {
    let (_, path) = url.split_once("github.com")?;
    let path = path.trim_start_matches([':', '/']).trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    (!owner.is_empty() && !name.is_empty() && parts.next().is_none())
        .then(|| format!("{owner}/{name}").to_lowercase())
}

pub async fn change(folder: &Path, id: &str, what: NoticeAct) -> Result<(), Failure> {
    if id.is_empty() || !id.chars().all(|it| it.is_ascii_digit()) {
        return Err(Reason::Unknown.into());
    }
    let path = format!("notifications/threads/{id}");
    let done = match what {
        NoticeAct::Read => act(folder, &["api", &path, "--method", "PATCH", "--silent"], "").await,
        NoticeAct::Done => act(folder, &["api", &path, "--method", "DELETE", "--silent"], "").await,
        NoticeAct::Unsubscribe => {
            let path = format!("{path}/subscription");
            act(folder, &["api", &path, "--method", "DELETE", "--silent"], "").await
        }
    };
    done.map_err(|error| Failure::new(crucible_proto::FailureKind::Internal, format!("{error:#}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notification_says_where_it_leads() {
        let said = serde_json::json!({
            "id": "123", "unread": true, "reason": "review_requested", "updated_at": "2026-12-20T09:00:00Z",
            "subject": { "title": "Fix it", "type": "PullRequest", "url": "https://api.github.com/repos/a/b/pulls/12" },
            "repository": { "full_name": "a/b", "html_url": "https://github.com/a/b" }
        });
        let notice = read(&said).unwrap();
        assert_eq!(
            (notice.why, notice.kind, notice.number),
            (NoticeWhy::ReviewRequested, NoticeKind::PullRequest, Some(12))
        );
        assert_eq!((notice.id.as_str(), notice.url.as_str()), ("123", "https://github.com/a/b/pull/12"));
        assert!(notice.unread);
    }

    #[test]
    fn what_was_marked_done_is_told_from_what_was_read() {
        let said =
            |unread: bool, read: Option<&str>| serde_json::json!({ "unread": unread, "last_read_at": read });
        assert!(is_done(&said(false, None)));
        assert!(!is_done(&said(true, None)));
        assert!(!is_done(&said(false, Some("2026-12-20T09:00:00Z"))));
    }

    #[test]
    fn a_repository_is_known_by_any_address_of_it() {
        for url in [
            "https://github.com/Owner/Name.git",
            "git@github.com:owner/name.git",
            "https://github.com/owner/name/",
        ] {
            assert_eq!(repository(url).as_deref(), Some("owner/name"), "{url}");
        }
        assert_eq!(repository("https://example.invalid/owner/name"), None);
        assert_eq!(repository("https://github.com/owner"), None);
    }
}
