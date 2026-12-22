//! What the user may mean while they write. Forgejo gives all at once, so the window narrows them.

use crucible_proto::{Failure, Person, Reason, Suggest, Suggested};
use serde_json::Value;

use super::Forgejo;
use crate::read::{label, list, text};

impl Forgejo {
    pub async fn suggest(&self, what: Suggest) -> Result<Suggested, Failure> {
        match what {
            Suggest::People => {
                let people = self.ask(&self.at("assignees")).await?;
                let people = list(&people).iter().filter_map(person).collect();
                Ok(Suggested { people, ..Suggested::default() })
            }
            Suggest::Labels => {
                let labels = self.labels().await?.iter().filter_map(|it| label(it, "name")).collect();
                Ok(Suggested { labels, ..Suggested::default() })
            }
            Suggest::References(_) => Err(Reason::NotOffered.into()),
        }
    }
}

fn person(it: &Value) -> Option<Person> {
    Some(Person { login: it["login"].as_str()?.to_owned(), name: text(&it["full_name"]) })
}
