//! Which files of a pull request the user marked as viewed on GitHub.

use std::path::Path;

use crucible_proto::{Failure, Reason};
use serde_json::Value;

use super::acts::answered;
use super::ask;

/// GitHub tells of a hundred files at a time. Of a pull request with more than this many of them, only the first ones
/// are looked at.
const PAGES: usize = 10;

const QUERY: &str = "query=query($owner: String!, $name: String!, $number: Int!, $after: String) { \
    repository(owner: $owner, name: $name) { pullRequest(number: $number) { files(first: 100, after: $after) { \
    nodes { path viewerViewedState } pageInfo { hasNextPage endCursor } } } } }";

/// `None` if GitHub does not say. One that was changed since it was viewed counts as not viewed.
pub async fn seen(folder: &Path, number: u64) -> Option<Vec<String>> {
    let number = format!("number={number}");
    let (mut all, mut after) = (Vec::new(), None);
    for _ in 0..PAGES {
        let which =
            ["api", "graphql", "-F", "owner={owner}", "-F", "name={repo}", "-F", &number, "-f", QUERY];
        let next = after.map(|it: String| format!("after={it}"));
        let more = next.iter().flat_map(|it| ["-f", it.as_str()]);
        let said = ask(folder, &which.into_iter().chain(more).collect::<Vec<_>>()).await.ok()?;
        let files = &said["data"]["repository"]["pullRequest"]["files"];
        all.extend(viewed(files)?);
        after = files["pageInfo"]["endCursor"].as_str().map(str::to_owned);
        if files["pageInfo"]["hasNextPage"] != true || after.is_none() {
            break;
        }
    }
    Some(all)
}

fn viewed(files: &Value) -> Option<Vec<String>> {
    let files = files["nodes"].as_array()?.iter().filter(|it| it["viewerViewedState"] == "VIEWED");
    Some(files.filter_map(|it| it["path"].as_str()).map(str::to_owned).collect())
}

pub async fn mark(folder: &Path, number: u64, path: &str, seen: bool) -> Result<(), Failure> {
    let said = ask(folder, &["pr", "view", &number.to_string(), "--json", "id"]).await?;
    let id = said["id"].as_str().ok_or(Reason::Unknown)?;
    let what = if seen { "markFileAsViewed" } else { "unmarkFileAsViewed" };
    let query = format!(
        "query=mutation($id: ID!, $path: String!) {{ {what}(input: {{pullRequestId: $id, path: $path}}) \
         {{ clientMutationId }} }}"
    );
    let (id, path) = (format!("id={id}"), format!("path={path}"));
    answered(&ask(folder, &["api", "graphql", "-f", &id, "-f", &path, "-f", &query]).await?)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_file_that_changed_since_counts_as_not_viewed() {
        let file = |path: &str, state: &str| json!({ "path": path, "viewerViewedState": state });
        let files = json!({ "nodes": [file("a", "VIEWED"), file("b", "DISMISSED"), file("c", "UNVIEWED")] });
        assert_eq!(viewed(&files), Some(vec!["a".to_owned()]));
        assert_eq!(viewed(&Value::Null), None);
    }
}
