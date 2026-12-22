//! What the agents did here before Crucible, found and brought in. See [`crate::past`].

use std::path::PathBuf;

use crucible_core::Input;
use crucible_forge::Remote;
use crucible_proto::{KnownProject, ProjectId, Reply};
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
