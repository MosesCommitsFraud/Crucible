//! What the user may mean while they write.

use crucible_proto::{Failure, Person, PullState, Reason, Reference, Suggest, Suggested};
use serde_json::Value;

use super::GitLab;
use crate::read::{label, list, query, text};

/// How many of them GitLab is asked for. The window shows only a few, and narrows them as the user goes on.
const MOST: &str = "50";

impl GitLab {
    pub async fn suggest(&self, what: Suggest, words: &str) -> Result<Suggested, Failure> {
        match what {
            Suggest::People => {
                let path = format!("members/all?{}", query(&[("query", words), ("per_page", MOST)]));
                let people = list(&self.ask(&self.at(&path)).await?).iter().filter_map(person).collect();
                Ok(Suggested { people, ..Suggested::default() })
            }
            Suggest::Labels => {
                let path = format!("labels?{}", query(&[("search", words), ("per_page", MOST)]));
                let labels = self.ask(&self.at(&path)).await?;
                let labels = list(&labels).iter().filter_map(|it| label(it, "name")).collect();
                Ok(Suggested { labels, ..Suggested::default() })
            }
            Suggest::References(sign @ ('#' | '!')) => {
                let pulls = sign == '!';
                let kind = if pulls { "merge_requests" } else { "issues" };
                let found = self.ask(&self.at(&format!("{kind}?{}", searched(words)))).await?;
                let references = list(&found).iter().filter_map(|it| reference(it, pulls)).collect();
                Ok(Suggested { references, ..Suggested::default() })
            }
            Suggest::References(_) => Err(Reason::NotOffered.into()),
        }
    }
}

/// A number means that one, everything else a title.
fn searched(words: &str) -> String {
    let is_number = !words.is_empty() && words.bytes().all(|it| it.is_ascii_digit());
    let (name, more) = if is_number { ("iids[]", "") } else { ("search", "&in=title") };
    let sorted = [("state", "all"), ("order_by", "updated_at"), ("per_page", MOST), (name, words)];
    query(&sorted) + more
}

fn person(it: &Value) -> Option<Person> {
    Some(Person { login: it["username"].as_str()?.to_owned(), name: text(&it["name"]) })
}

fn reference(it: &Value, pull: bool) -> Option<Reference> {
    let state = match it["state"].as_str()? {
        "merged" => PullState::Merged,
        "closed" | "locked" => PullState::Closed,
        _ => PullState::Open,
    };
    Some(Reference { number: it["iid"].as_u64()?, title: text(&it["title"]), pull, state })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_number_is_looked_for_as_one_and_words_in_the_titles() {
        assert!(searched("12").contains("=12") && !searched("12").contains("search"));
        assert!(searched("log in").ends_with("&in=title") && !searched("log in").contains("log in"));
    }

    #[test]
    fn a_merge_request_and_an_issue_are_told_apart() {
        let said = json!({ "iid": 7, "title": "Log in", "state": "merged" });
        let read = reference(&said, true).unwrap();
        assert_eq!((read.number, read.pull, read.state), (7, true, PullState::Merged));
        let said = json!({ "iid": 8, "title": "Log out", "state": "opened" });
        assert_eq!(reference(&said, false).unwrap().state, PullState::Open);
        assert!(reference(&json!({ "title": "x" }), false).is_none());
    }
}
