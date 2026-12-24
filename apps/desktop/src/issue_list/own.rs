//! Which of the names on a forge is the user's.

use std::rc::Rc;

use crucible_proto::{Issue, account_on};

use super::keeper::place;
use crate::app::App;

/// Whoever is signed in, by the server.
#[derive(Clone, Default)]
pub struct Own(Rc<[(String, String)]>);

impl Own {
    pub fn is_assigned(&self, issue: &Issue) -> bool {
        let host = place(&issue.url).0;
        let own = |it: &String| self.0.iter().any(|(at, name)| at == host && it.eq_ignore_ascii_case(name));
        issue.assignees.iter().any(own)
    }
}

impl App {
    /// From what the programs of the forges say, and from the pull requests that are known as the user's.
    pub fn own_names(&self) -> Own {
        let seen = self.forges.known.iter().flat_map(|it| &it.1);
        let signed = seen.flat_map(|seen| {
            let accounts = &seen.accounts;
            accounts.iter().filter_map(|it| account_on(&it.host, accounts, &self.state.repos.hosts))
        });
        let signed = signed.map(|it| (it.host.clone(), it.name.clone()));
        let pulls = self.known_pulls().filter(|it| it.mine && !it.author.is_empty());
        let pulls = pulls.map(|it| (place(&it.url).0.to_owned(), it.author.clone()));
        let mut names: Vec<_> = signed.chain(pulls).collect();
        names.sort();
        names.dedup();
        Own(names.into())
    }
}
