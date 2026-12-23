//! The MCP servers that do not work for an agent, and those of the agents' own settings that none of them gets.

use crucible_proto::{Call, Failure, McpTrouble};

use crate::app::App;

#[derive(Default)]
pub struct Troubles {
    all: Vec<McpTrouble>,
    /// The names of the servers that no agent gets.
    pub barred: Vec<String>,
    /// The one the user is asked about.
    pub asked: Option<String>,
    /// Asked to go, or to come back, and not answered yet.
    asking: Option<(String, bool)>,
}

impl App {
    pub fn look_at_troubles(&self) {
        if let Some(link) = &self.link {
            link.mcp(Call::McpTroubles);
        }
    }

    /// Those for the project whose settings are shown, or all of them.
    pub fn mcp_troubles(&self) -> impl Iterator<Item = &McpTrouble> {
        let scope = self.scope();
        let shown = move |it: &&McpTrouble| scope.is_none() || it.project.is_none() || it.project == scope;
        self.set_up.troubles.all.iter().filter(shown)
    }

    /// Whether no agent gets the server of its own settings with this name. One set up in Crucible is another one.
    pub fn is_barred(&self, name: &str) -> bool {
        let own = self.set_up.list.iter().flatten().any(|it| it.name == name && it.project.is_none());
        !own && self.set_up.troubles.barred.iter().any(|it| it == name)
    }

    pub fn bar_server(&mut self, name: &str, barred: bool) {
        self.set_up.troubles.asked = None;
        if let Some(link) = &self.link {
            self.set_up.troubles.asking = Some((name.to_owned(), barred));
            link.mcp(Call::BarServer { name: name.to_owned(), barred });
        }
    }

    pub fn troubles_known(&mut self, answer: Result<(Vec<String>, Vec<McpTrouble>), Failure>) {
        let asked = self.set_up.troubles.asking.take();
        match answer {
            Ok((barred, all)) => {
                (self.set_up.troubles.barred, self.set_up.troubles.all) = (barred, all);
                if let Some((name, true)) = asked {
                    self.say_done(self.texts(self.language.as_deref()).server_removed, &name);
                }
            }
            // A daemon that knows nothing of them has none to show.
            Err(failure) if asked.is_some() => self.set_up.failed = Some(failure),
            Err(_) => {}
        }
    }
}
