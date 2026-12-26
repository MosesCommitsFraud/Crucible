//! Signing in to MCP servers. The daemon does it, and the user brings back the address their browser ended at, since the
//! browser may be on another computer than the daemon.

use std::collections::{HashMap, HashSet};

use crucible_proto::{Call, Failure, McpSign, McpState, ProjectId, Reason, Reply};
use rune::TextEdit;

use super::Which;
use crate::app::App;

#[derive(Default)]
pub struct Signs {
    /// How the user stands with each server over HTTP, once the daemon has asked them.
    pub known: HashMap<Which, McpSign>,
    pub checking: bool,
    pub leaving: HashSet<Which>,
    pub open: Option<Signing>,
    /// What is typed there.
    pub address: TextEdit,
    /// The server that the user wants to sign in to from a conversation, with its project and the account there.
    pub wanted: Option<(Which, String)>,
    /// It was just added. If it wants a sign-in, that begins by itself.
    pub next: Option<Which>,
    /// There may be more servers since the check began that is under way.
    again: bool,
    asked: u64,
}

/// The dialog of a sign-in.
pub struct Signing {
    pub which: Which,
    pub step: Step,
    /// The page where the user says yes, once the server named it.
    pub page: Option<String>,
    pub copied: bool,
    asked: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Starting,
    Ready,
    Finishing,
    Failed(Failure),
}

impl Signing {
    /// One that waits for the user to come back from `page`.
    pub fn at(which: Which, page: &str) -> Self {
        Self { which, step: Step::Ready, page: Some(page.to_owned()), copied: false, asked: 0 }
    }
}

impl Signs {
    pub fn can_finish(&self) -> bool {
        let ready = self.open.as_ref().is_some_and(|it| it.page.is_some() && it.step != Step::Finishing);
        ready && !self.address.text.trim().is_empty()
    }
}

impl App {
    fn ask_signs(&mut self, call: Call) -> Option<u64> {
        let link = self.link.as_ref()?;
        self.set_up.signs.asked += 1;
        link.mcp_sign(self.set_up.signs.asked, call);
        Some(self.set_up.signs.asked)
    }

    /// Asks how the user stands with those over HTTP, if there are any.
    pub fn look_at_signs(&mut self, fresh: bool) {
        let wanted = self.set_up.list.iter().flatten().any(|it| it.url.is_some() && !it.off);
        self.set_up.signs.again = wanted && self.set_up.signs.checking;
        if wanted && !self.set_up.signs.checking {
            self.set_up.signs.checking = self.ask_signs(Call::McpStates { fresh }).is_some();
        }
    }

    pub fn sign_in_mcp(&mut self, which: &Which) {
        let (name, project) = which.clone();
        let Some(asked) = self.ask_signs(Call::McpSignIn { name, project }) else { return };
        self.set_up.signs.address = TextEdit::default();
        self.set_up.signs.open =
            Some(Signing { which: which.clone(), step: Step::Starting, page: None, copied: false, asked });
    }

    pub fn sign_in_from_chat(&mut self, server: &str) {
        if let Some((project, account)) = self.thread().map(|it| (it.project, it.account.clone())) {
            self.sign_in_as(server, project, &account);
        }
    }

    /// Who signs in depends on whose server it is, so what is set up is asked for first.
    pub fn sign_in_as(&mut self, server: &str, project: Option<ProjectId>, account: &str) {
        self.set_up.signs.wanted = Some(((server.to_owned(), project), account.to_owned()));
        self.look_at_mcp();
    }

    /// Crucible signs in to those set up in it, and the agent to its own.
    pub fn sign_in_wanted(&mut self) {
        let Some(((name, project), account)) = self.set_up.signs.wanted.take() else { return };
        let of = |project| {
            let mut all = self.set_up.list.iter().flatten();
            all.any(|it| it.name == name && it.project == project && it.url.is_some() && !it.off)
        };
        match [project, None].into_iter().find(|it| of(*it)) {
            Some(project) => self.sign_in_mcp(&(name, project)),
            None => self.sign_in_server(&account, &name),
        }
    }

    pub fn sign_in_mcp_again(&mut self) {
        if let Some(which) = self.set_up.signs.open.as_ref().map(|it| it.which.clone()) {
            self.sign_in_mcp(&which);
        }
    }

    pub fn finish_mcp_sign_in(&mut self) {
        let signs = &self.set_up.signs;
        let Some(open) = signs.open.as_ref().filter(|_| signs.can_finish()) else { return };
        let ((name, project), address) = (open.which.clone(), signs.address.text.trim().to_owned());
        let Some(asked) = self.ask_signs(Call::McpSignedIn { name, project, address }) else { return };
        if let Some(open) = &mut self.set_up.signs.open {
            (open.step, open.asked) = (Step::Finishing, asked);
        }
    }

    pub fn sign_out_of_mcp(&mut self, which: &Which) {
        let (name, project) = which.clone();
        if self.ask_signs(Call::McpSignOut { name, project }).is_some() {
            self.set_up.signs.leaving.insert(which.clone());
        }
    }

    pub fn mcp_signs_said(&mut self, number: u64, answer: Result<Reply, Failure>) {
        let signs = &mut self.set_up.signs;
        // A dialog that was closed or began anew waits for another answer.
        let open = signs.open.as_mut().filter(|it| it.asked == number);
        match (answer, open) {
            (Ok(Reply::McpPage { url }), Some(open)) => (open.page, open.step) = (Some(url), Step::Ready),
            (Ok(Reply::McpPage { .. }), None) => {}
            (Ok(Reply::McpStates { states }), open) => {
                if open.is_some() {
                    signs.open = None;
                }
                (signs.checking, signs.leaving) = (false, HashSet::new());
                let known =
                    states.into_iter().map(|McpState { name, project, sign }| ((name, project), sign));
                signs.known = known.collect();
                let known = &signs.known;
                let next = signs.next.take_if(|it| known.contains_key(it));
                let next = next.filter(|it| known.get(it) == Some(&McpSign::Out));
                let again = std::mem::take(&mut signs.again);
                if let Some(next) = next {
                    self.sign_in_mcp(&next);
                }
                if again {
                    self.look_at_signs(true);
                }
            }
            (Ok(_), Some(open)) => open.step = Step::Failed(Reason::Unknown.into()),
            (Err(failure), Some(open)) => open.step = Step::Failed(failure),
            (Ok(_), None) => signs.checking = false,
            (Err(failure), None) => {
                (signs.checking, signs.leaving) = (false, HashSet::new());
                self.set_up.failed = Some(failure);
            }
        }
    }
}
