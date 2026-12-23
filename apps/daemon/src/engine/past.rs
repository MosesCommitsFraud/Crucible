//! What the agents did here before Crucible, found and brought in. See [`crate::past`].

use std::path::PathBuf;

use crucible_agent::Keeper;
use crucible_core::Input;
use crucible_forge::Remote;
use crucible_proto::{Account, AgentSession, Failure, KnownProject, ProjectId, Reason, Reply};
use tokio::task::JoinSet;

use super::{Answered, Engine, Message, now};
use crate::files::{blocking, internal};
use crate::known::{self, Worked};
use crate::past::{self, Source, Story};

/// So many times Git is asked at once.
const ASKED: usize = 8;

impl Engine {
    pub async fn known_projects(&self) -> Answered {
        let providers = self.ask(|reply| Message::Providers { reply }).await?;
        let (written, database) = (crate::writing::folder(&self.profile), self.profile.database());
        let look = move || {
            // An account that Crucible keeps has only worked in its projects.
            let others = providers.into_values().map(|it| (it.account(), it)).filter(|it| !it.0.own);
            let (mut worked, mut sources) = (Vec::new(), Vec::new());
            for (account, provider) in others {
                let folders = provider.projects().into_iter();
                worked.extend(folders.map(|it| Worked { agent: account.name.clone(), folder: it, at: None }));
                sources.extend(provider.history().map(|history| Source { account, history }));
            }
            let own = crucible_store::natives(&database).map_err(|it| internal(&it.into()))?;
            worked.extend(past::found(&sources, &own, 0).into_iter().map(|it| Worked {
                agent: sources[it.source].account.name.clone(),
                folder: it.folder,
                at: Some(it.changed),
            }));
            let mut elsewhere = known::temporary();
            // Some agents also note the folder where they only write texts.
            elsewhere.push(written);
            Ok(known::projects(worked, std::env::home_dir().as_deref(), &elsewhere))
        };
        Ok(Reply::KnownProjects { projects: named(blocking(look).await?).await })
    }

    /// Reads the conversations of the project's folder and makes threads of them, which stay settled until the user
    /// goes on with one. Those that are there already do not come again.
    pub async fn bring_threads(&self, project: ProjectId) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let providers = self.ask(|reply| Message::Providers { reply }).await?;
        let database = self.profile.database();
        let read = move || {
            let others = providers.into_values().map(|it| (it.account(), it));
            let others = others.filter(|(account, _)| !account.own && !account.missing);
            let sources = others.filter_map(|(account, it)| Some(Source { account, history: it.history()? }));
            let sources: Vec<_> = sources.collect();
            let own = crucible_store::natives(&database).map_err(|it| internal(&it.into()))?;
            Ok(past::stories(&sources, &own, (project, &root), now()))
        };
        let (stories, failed) = blocking(read).await?;
        let mut threads = 0;
        for Story { thread, turns, items } in stories {
            let input = Input::Brought { thread: Box::new(thread), turns, items };
            self.ask(|reply| Message::Hand { input, reply }).await?;
            threads += 1;
        }
        Ok(Reply::Brought { threads, failed })
    }
}

impl Engine {
    /// The agent of an account that keeps its sessions itself, and the project's folder.
    async fn keeper(
        &self,
        account: &str,
        project: ProjectId,
    ) -> Result<(Account, Box<dyn Keeper>, PathBuf), Failure> {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let mut providers = self.ask(|reply| Message::Providers { reply }).await?;
        let provider = providers.remove(account).ok_or(Reason::NoAccount)?;
        let account = provider.account();
        let keeper = provider.keeper().filter(|_| account.capabilities.lists).ok_or(Reason::NoAccount)?;
        Ok((account, keeper, root))
    }

    /// The sessions the agent keeps for the project's folder. See [`Keeper`].
    pub async fn agent_sessions(&self, account: &str, project: ProjectId, after: Option<String>) -> Answered {
        let (_, keeper, root) = self.keeper(account, project).await?;
        let database = self.profile.database();
        let list = move || {
            let mut listed = keeper.list(&root, after.as_deref()).map_err(|it| internal(&it))?;
            let own = crucible_store::natives(&database).map_err(|it| internal(&it.into()))?;
            listed.sessions.iter_mut().for_each(|it| it.here = own.contains_key(&it.session));
            Ok(listed)
        };
        Ok(Reply::AgentSessions(blocking(list).await?))
    }

    /// Makes a thread of one of them, with what was said in it.
    pub async fn bring_session(&self, account: &str, project: ProjectId, session: AgentSession) -> Answered {
        let (account, keeper, root) = self.keeper(account, project).await?;
        let database = self.profile.database();
        let tell = move || {
            let own = crucible_store::natives(&database).map_err(|it| internal(&it.into()))?;
            if own.contains_key(&session.session) {
                return Ok(None);
            }
            let past = keeper.tell(&root, &session.session).map_err(|it| internal(&it))?;
            Ok(Some(past::picked(&account, session, past, (project, &root), now())))
        };
        let Some(Story { thread, turns, items }) = blocking(tell).await? else {
            return Ok(Reply::Brought { threads: 0, failed: 0 });
        };
        let input = Input::Brought { thread: Box::new(thread), turns, items };
        self.ask(|reply| Message::Hand { input, reply }).await?;
        Ok(Reply::Brought { threads: 1, failed: 0 })
    }

    /// Has the agent delete one for good.
    pub async fn forget_session(&self, account: &str, project: ProjectId, session: String) -> Answered {
        let (_, keeper, root) = self.keeper(account, project).await?;
        let database = self.profile.database();
        let forget = move || {
            let own = crucible_store::natives(&database).map_err(|it| internal(&it.into()))?;
            if own.contains_key(&session) {
                return Err(Reason::SessionInUse.into());
            }
            keeper.forget(&root, &session).map_err(|it| internal(&it))
        };
        blocking(forget).await?;
        Ok(Reply::Done)
    }
}

/// Says of each project whether it is a repository, and where that comes from.
async fn named(projects: Vec<KnownProject>) -> Vec<KnownProject> {
    let mut named = Vec::with_capacity(projects.len());
    let mut asked = JoinSet::new();
    for (at, mut project) in projects.into_iter().enumerate() {
        if asked.len() >= ASKED {
            named.extend(asked.join_next().await.and_then(Result::ok));
        }
        asked.spawn(async move {
            let root = PathBuf::from(&project.root);
            project.git = root.ancestors().any(|it| it.join(".git").exists());
            if project.git {
                let origin = crucible_git::origin(&root).await.ok().flatten();
                let origin = origin.and_then(|it| Remote::read(&it));
                project.repository = origin.map(|it| format!("{}/{}", it.host, it.path));
            }
            (at, project)
        });
    }
    named.extend(asked.join_all().await);
    named.sort_by_key(|it| it.0);
    named.into_iter().map(|it| it.1).collect()
}
