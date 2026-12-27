//! A thread moves to another computer. The window carries it: this daemon packs it up or unpacks it, and knows of
//! no other daemon. Both sides keep the id of the handover, so a step whose answer got lost can be matched up.

use std::path::PathBuf;
use std::sync::Arc;

use crucible_core::Input;
use crucible_proto::{
    Blob, Came, Conversation, Failure, HandoverId, ItemKind, Mode, Parcel, ProjectId, Reason, Reply, Thread,
    ThreadId, ThreadState, Time, Turn, TurnState, without_quotes,
};
use tokio::sync::Mutex;

use super::{Answered, Engine, now};
use crate::storage::refused;

/// What a story may be long at most, in characters. The agent there reads all of it.
const STORY: usize = 12_000;

pub(super) struct Packing {
    pub thread: Thread,
    pub root: PathBuf,
    pub conversation: Conversation,
}

pub(super) struct Unpacking {
    pub root: PathBuf,
    pub folder: PathBuf,
    /// The thread that already came with this handover.
    pub known: Option<ThreadId>,
    pub placing: Arc<Mutex<()>>,
}

impl Engine {
    pub async fn hand_out(&self, thread: ThreadId, id: HandoverId) -> Answered {
        let Packing { thread: known, root, conversation } =
            self.ask(|reply| super::Message::Packing { thread, reply }).await?;
        if !crucible_git::in_repository(&root) {
            return Err(Failure::from(Reason::NoRepository));
        }
        self.hand(Input::HandOut { thread, id }).await?;
        let packed = async {
            let packed =
                crucible_git::pack(PathBuf::from(&known.workdir).as_path(), known.base.as_deref()).await?;
            let sum = packed.sum().await?;
            let remote = crucible_git::origin(&root).await.ok().flatten();
            anyhow::Ok((packed, sum, remote))
        };
        let (packed, sum, remote) = match packed.await {
            Ok(it) => it,
            Err(error) => {
                // Nothing left, so nothing is locked.
                let _ = self.hand(Input::HandBack { thread, id }).await;
                return Err(refused(error));
            }
        };
        Ok(Reply::Parcel(Box::new(Parcel {
            handover: id,
            thread,
            title: known.title,
            remote,
            branch: known.branch,
            from: known.base,
            base: packed.base,
            head: packed.head,
            bundle: Blob(packed.bundle),
            patch: Blob(packed.patch),
            commits: packed.commits,
            files: packed.files,
            sum,
            story: story(&conversation),
            model: known.model,
            effort: known.effort,
            extras: known.extras,
        })))
    }

    pub async fn hand_back(&self, thread: ThreadId, id: HandoverId) -> Answered {
        self.hand(Input::HandBack { thread, id }).await
    }

    pub async fn handed_over(&self, thread: ThreadId, id: HandoverId, to: String) -> Answered {
        self.hand(Input::HandedOver { thread, id, to }).await
    }

    pub async fn arrived(&self, thread: ThreadId, id: HandoverId) -> Answered {
        self.hand(Input::Arrived { thread, id }).await
    }

    pub async fn take_over(
        &self,
        parcel: Parcel,
        project: ProjectId,
        account: String,
        from: String,
        story: String,
    ) -> Answered {
        let thread = ThreadId::new();
        let found = self
            .ask(|reply| super::Message::Unpacking { project, id: parcel.handover, thread, reply })
            .await?;
        if let Some(thread) = found.known {
            return Ok(Reply::TakenOver { thread });
        }
        let packed = crucible_git::Packed {
            base: parcel.base.clone(),
            head: parcel.head.clone(),
            bundle: parcel.bundle.0,
            patch: parcel.patch.0,
            commits: parcel.commits,
            files: parcel.files,
        };
        if packed.sum().await.map_err(refused)? != parcel.sum {
            return Err(Failure::from(Reason::Damaged));
        }
        let here = crucible_git::origin(&found.root).await.ok().flatten();
        if let (Some(there), Some(here)) = (&parcel.remote, &here)
            && !same_repository(there, here)
        {
            return Err(Failure::from(Reason::OtherRepository));
        }
        let _placing = found.placing.lock().await;
        let short = parcel.handover.to_string();
        let short = &short[short.len() - 8..];
        let wanted = parcel.branch.clone().unwrap_or_else(|| format!("handover-{short}"));
        let mut branch = wanted.clone();
        if let Err(error) = crucible_git::unpack(&found.root, &found.folder, &branch, &packed).await {
            if error.downcast_ref() != Some(&crucible_git::Refusal::Taken) {
                return Err(refused(error));
            }
            // That name is used here for something else.
            branch = format!("{wanted}-{short}");
            crucible_git::unpack(&found.root, &found.folder, &branch, &packed).await.map_err(refused)?;
        }
        let story = Some(story).filter(|it| !it.trim().is_empty());
        let now = now();
        let arrived = Thread {
            id: thread,
            project: Some(project),
            title: parcel.title,
            account,
            model: parcel.model,
            effort: parcel.effort,
            extras: parcel.extras,
            mode: Mode::default(),
            workdir: found.folder.to_string_lossy().into_owned(),
            branch: Some(branch),
            base: parcel.from,
            origin: None,
            remote: None,
            state: ThreadState::Active,
            pinned: false,
            links: Vec::new(),
            watching: None,
            snoozed_until: None,
            resumes: None,
            stays: false,
            revived: None,
            settled: None,
            restored: false,
            moved: false,
            work_on: None,
            onward: None,
            was_away: false,
            lost: false,
            dropped: Vec::new(),
            kept: Vec::new(),
            unread: false,
            queue: Vec::new(),
            background: Vec::new(),
            goal: None,
            native: None,
            from: None,
            rewound: None,
            side: None,
            ahead: false,
            gone: None,
            forked: None,
            merged: Vec::new(),
            came: Some(Came { id: parcel.handover, from, open: false, story }),
            ran_on: None,
            brought: None,
            generation: 0,
            created: now,
            updated: now,
        };
        self.hand(Input::TakenOver { thread: Box::new(arrived) }).await?;
        Ok(Reply::TakenOver { thread })
    }

    async fn hand(&self, input: Input) -> Answered {
        self.ask(|reply| super::Message::Hand { input, reply }).await
    }
}

/// What the user asked and what the agent answered, without its tools and thoughts. The latest part, if it is long.
pub fn story(conversation: &Conversation) -> String {
    told(conversation, &conversation.turns.iter().collect::<Vec<_>>())
}

/// The same without the turn that goes on now.
pub fn story_before(conversation: &Conversation) -> String {
    told(conversation, &conversation.turns.iter().filter(|it| !it.state.is_active()).collect::<Vec<_>>())
}

/// The same for the turns that began since then. Empty as long as none of them was finished.
pub fn story_since(conversation: &Conversation, since: Time) -> String {
    let turns: Vec<_> = conversation.turns.iter().filter(|it| it.started >= since).collect();
    if turns.iter().all(|it| it.state != TurnState::Finished) {
        return String::new();
    }
    told(conversation, &turns)
}

fn told(conversation: &Conversation, turns: &[&Turn]) -> String {
    let mut said = Vec::new();
    for turn in turns {
        let items = conversation.items.iter().filter(|it| it.turn == turn.id);
        let mut answer = None;
        for item in items {
            match &item.kind {
                ItemKind::User { text, .. } => said.push(format!("User: {}", without_quotes(text.trim()))),
                ItemKind::Text { text } if !text.trim().is_empty() => answer = Some(text.trim()),
                _ => {}
            }
        }
        // What the agent said last in a turn is its answer. What came before were steps towards it.
        said.extend(answer.map(|it| format!("Agent: {it}")));
    }
    let all = said.join("\n\n");
    if all.chars().count() <= STORY {
        return all;
    }
    let skip = all.chars().count() - STORY;
    let rest: String = all.chars().skip(skip).collect();
    // Begins at a whole message.
    let start = rest.find("\n\nUser: ").or_else(|| rest.find("\n\nAgent: ")).map_or(0, |it| it + 2);
    format!("…\n\n{}", &rest[start..])
}

/// Whether two addresses of a repository on a server name the same one: `git@host:owner/name.git` is
/// `https://host/owner/name`.
pub fn same_repository(one: &str, other: &str) -> bool {
    let plain = |address: &str| {
        let address = address.trim().trim_end_matches('/').trim_end_matches(".git").to_lowercase();
        let address = address.split_once("://").map_or(address.as_str(), |(_, rest)| rest).to_owned();
        let address = address.split_once('@').map_or(address.as_str(), |(_, rest)| rest).to_owned();
        // `host:owner/name` in the short form of SSH, or `host:port/owner/name`.
        match address.split_once(':') {
            Some((host, rest)) => {
                let rest = rest
                    .split_once('/')
                    .filter(|(port, _)| port.parse::<u16>().is_ok())
                    .map_or(rest, |it| it.1);
                format!("{host}/{rest}")
            }
            None => address,
        }
    };
    plain(one) == plain(other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_has_many_addresses() {
        let names = [
            "git@github.com:owner/Name.git",
            "https://github.com/owner/name",
            "https://user@github.com/owner/name.git/",
            "ssh://git@github.com:22/owner/name.git",
            "ssh://git@github.com/owner/name",
        ];
        for one in names {
            for other in names {
                assert!(same_repository(one, other), "{one} {other}");
            }
        }
        assert!(!same_repository("git@github.com:owner/name.git", "git@github.com:owner/other.git"));
        assert!(!same_repository("git@github.com:owner/name.git", "git@gitlab.com:owner/name.git"));
    }
}
