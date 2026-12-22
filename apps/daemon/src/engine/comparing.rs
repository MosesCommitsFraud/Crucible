//! What the changes of a thread are compared to, and which of them can be looked at by themselves.

use crucible_proto::{Compared, Logged, Reply, ThreadId};

use super::{Answered, Engine, Message, PREFIX, refused};

/// Nobody looks through more commits than this in a menu.
const MOST: usize = 100;

impl Engine {
    pub async fn compared(&self, thread: ThreadId, against: Option<&str>) -> Answered {
        let place = self.ask(|reply| Message::Place { thread, turn: None, reply }).await?;
        let folder = &place.folder;
        if !folder.exists() || crucible_git::repository(folder).await.map_err(refused)?.is_none() {
            return Ok(Reply::Compared { compared: None });
        }
        let base = place.base(against).await.map_err(refused)?;
        let beyond = crucible_git::beyond_base(folder, &base, MOST).await.map_err(refused)?;
        let of = format!("{PREFIX}{thread}/");
        let kept = crucible_git::checkpoints(folder, &of).await.map_err(refused)?;
        // One that still runs has no end yet.
        let ended = kept.iter().filter_map(|it| it.name.strip_prefix(&of)?.strip_suffix("/end"));
        let commits = beyond.commits.into_iter().map(|it| Logged {
            id: it.id,
            title: it.title,
            author: it.author,
            at: it.at * 1000,
            refs: it.refs,
            parents: it.parents,
        });
        let compared = Compared {
            head: crucible_git::branch(folder).await.map_err(refused)?,
            base: base.name,
            commits: commits.collect(),
            more: beyond.more,
            turns: ended.filter_map(|it| it.parse().ok()).collect(),
        };
        Ok(Reply::Compared { compared: Some(compared) })
    }
}
