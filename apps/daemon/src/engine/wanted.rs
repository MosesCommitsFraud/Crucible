//! Tells in the conversation when an MCP server wants the user to sign in. Otherwise the agent just works without its
//! tools, and nobody knows why.

use std::collections::{BTreeSet, HashMap};

use crucible_agent::ProviderEvent;
use crucible_proto::{ItemId, ItemKind, Server, ServerState, ThreadId, sign_in_wanted};

/// Connections of the user's account at Claude. Each one they never connected wants a sign-in, too.
pub const OF_CLAUDE: &str = "claude.ai ";

/// The servers each thread was told about.
#[derive(Default)]
pub struct Told(HashMap<ThreadId, BTreeSet<String>>);

impl Told {
    /// What to say in the thread now. A server is named again only after it was signed in to.
    pub fn news(&mut self, thread: ThreadId, servers: &[Server]) -> Vec<ProviderEvent> {
        let told = self.0.entry(thread).or_default();
        let signed_in =
            |name: &String| servers.iter().any(|it| it.name == *name && it.state == ServerState::Ready);
        told.retain(|it| !signed_in(it));
        let wants = |it: &&Server| {
            it.state == ServerState::SignIn && !it.switched_off && !it.name.starts_with(OF_CLAUDE)
        };
        let new = servers.iter().filter(wants).filter(|it| told.insert(it.name.clone()));
        let said = new.map(|it| ItemKind::Notice { text: sign_in_wanted(&it.name) });
        said.map(|kind| ProviderEvent::Item { id: ItemId::new(), kind }).collect()
    }

    pub fn forget(&mut self, thread: ThreadId) {
        self.0.remove(&thread);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_named_once_until_it_was_signed_in_to() {
        let server = |name: &str, state| Server {
            name: name.into(),
            state,
            tools: Vec::new(),
            problem: None,
            switched_off: false,
        };
        let (mut told, thread) = (Told::default(), ThreadId::new());
        let mut names = |servers: &[Server]| {
            let said = told.news(thread, servers).into_iter().map(|it| match it {
                ProviderEvent::Item { kind: ItemKind::Notice { text }, .. } => {
                    crucible_proto::wants_sign_in(&text).map(str::to_owned).unwrap()
                }
                other => panic!("{other:?}"),
            });
            said.collect::<Vec<_>>()
        };
        let wants = [
            server("notes", ServerState::SignIn),
            server("claude.ai Drive", ServerState::SignIn),
            Server { switched_off: true, ..server("off", ServerState::SignIn) },
            server("docs", ServerState::Failed),
        ];
        assert_eq!(names(&wants), ["notes"]);
        assert!(names(&wants).is_empty());
        assert!(names(&[server("notes", ServerState::Ready)]).is_empty());
        assert_eq!(names(&wants), ["notes"]);
    }
}
