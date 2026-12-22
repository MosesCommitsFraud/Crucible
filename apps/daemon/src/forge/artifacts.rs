//! What people and programs put beside a pull request on GitHub.

use std::path::Path;

use crucible_forge::Forge;
use crucible_proto::{ArtifactBody, Failure, FailureKind, PullArtifact, PullArtifacts, Reason};
use serde_json::Value;

use super::told;

/// Longer ones are read on the server.
const MOST: usize = 65_536;

pub async fn artifacts(folder: &Path, number: u64, head: &str, page: u32) -> Result<PullArtifacts, Failure> {
    if Forge::of(folder).await.is_some() || !head.bytes().all(|it| it.is_ascii_hexdigit()) {
        return Err(Reason::Unknown.into());
    }
    let mut path =
        format!("repos/{{owner}}/{{repo}}/pulls/{number}/artifacts?per_page=5&page={}", page.max(1));
    if !head.is_empty() {
        path.push_str("&commit_oid=");
        path.push_str(head);
    }
    let said = told(folder, &["api", "--include", &path]).await?;
    read(&String::from_utf8_lossy(&said))
        .ok_or_else(|| Failure::new(FailureKind::Internal, "gh: no list of artifacts"))
}

/// Whether there is another page only stands in the head of the answer.
fn read(said: &str) -> Option<PullArtifacts> {
    let (head, body) = said.split_once("\r\n\r\n").or_else(|| said.split_once("\n\n"))?;
    let more = head.lines().any(|it| {
        let (name, value) = it.split_once(':').unwrap_or_default();
        name.eq_ignore_ascii_case("link") && value.contains("rel=\"next\"")
    });
    let all: Vec<Value> = serde_json::from_str(body).ok()?;
    Some(PullArtifacts { all: all.iter().filter_map(one).collect(), more })
}

fn one(said: &Value) -> Option<PullArtifact> {
    let words = |it: &Value| it.as_str().unwrap_or_default().to_owned();
    let body = said["body"].as_str().filter(|it| it.len() <= MOST).map(str::to_owned);
    Some(PullArtifact {
        number: said["number"].as_u64()?,
        name: words(&said["name"]),
        author: words(&said["updated_by_actor"]["login"]),
        commit: words(&said["commit_oid"]),
        body: match said["type"].as_str() {
            Some("generic") => body.map(ArtifactBody::Markdown),
            Some("embedded_html") => body.map(ArtifactBody::Html),
            _ => None,
        },
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn what_is_too_long_or_of_another_kind_is_read_on_the_server() {
        let one = |number: u64, kind: &str, body: &str| {
            json!({
                "number": number, "name": "Report", "type": kind, "body": body, "commit_oid": "c0ffee",
                "updated_at": "2026-12-20T10:00:00Z", "updated_by_actor": { "login": "mia" },
            })
        };
        let all = json!([
            one(1, "generic", "# Fine"),
            one(2, "embedded_html", "<b>Fine</b>"),
            one(3, "generic", &"a".repeat(MOST + 1)),
            one(4, "archive", "no"),
        ]);
        let link = "Link: <https://api.github.com/next>; rel=\"next\"";
        let page = read(&format!("HTTP/2.0 200 OK\r\n{link}\r\n\r\n{all}")).unwrap();
        let bodies: Vec<_> = page.all.iter().map(|it| it.body.clone()).collect();
        let (words, html) =
            (ArtifactBody::Markdown("# Fine".into()), ArtifactBody::Html("<b>Fine</b>".into()));
        assert_eq!(bodies, [Some(words), Some(html), None, None]);
        assert_eq!((&*page.all[0].author, &*page.all[0].commit, page.more), ("mia", "c0ffee", true));

        let last = read("HTTP/2.0 200 OK\nContent-Type: application/json\n\n[]").unwrap();
        assert_eq!(last, PullArtifacts::default());
        assert_eq!(read("HTTP/2.0 200 OK\n\n{}"), None);
    }
}
