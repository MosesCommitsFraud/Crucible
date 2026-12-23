//! What agents do with projects, the place of their own thread and MCP servers by Crucible's own tools.

use crucible_proto::{
    Attachment, Command, CommandId, Failure, FailureKind, ItemKind, Mode, ProjectId, Reason, Reply, ThreadId,
};
use serde_json::Value;

use super::threads::Afterwards;
use super::{Engine, McpChange, Message, Worker, refused};
use crate::attachments::Attachments;
use crate::clones;
use crate::own::projects::{self, Change, Place, Servers};

/// How large a file may be that one agent gives another.
const LARGEST: u64 = 20 * 1024 * 1024;

impl Engine {
    pub(super) async fn project_tool(
        &self,
        thread: ThreadId,
        tool: &str,
        arguments: &Value,
    ) -> Result<String, Failure> {
        match tool {
            projects::LIST => self.ask(|reply| Message::Projects { thread, reply }).await,
            projects::CHANGE => self.change_project(thread, arguments).await,
            projects::WORKTREE => self.thread_place(thread, arguments).await,
            projects::MCP => self.servers_tool(thread, arguments).await,
            _ => {
                let kind = ItemKind::Text { text: projects::told(arguments)? };
                self.ask(|reply| Message::Show { thread, kind, reply }).await?;
                Ok("The user sees it.".into())
            }
        }
    }

    async fn change_project(&self, thread: ThreadId, arguments: &Value) -> Result<String, Failure> {
        self.ask(|reply| Message::MayChange { thread, reply }).await?;
        let change = Change::of(arguments)?;
        let name = match change.project() {
            Some(project) => self.ask(|reply| Message::NameOf { project, reply }).await?,
            None => String::new(),
        };
        self.confirmed(thread, projects::CHANGE, change.question(&name), arguments.clone()).await?;
        let project = ProjectId::new();
        let command = match change {
            Change::Add { folder } => {
                if !folder.is_dir() {
                    return Err(Reason::NoFolder.into());
                }
                clones::add(self, project, clones::name(&folder), &folder).await?;
                return Ok(format!("The project is there, id {project}. The user has to trust it first."));
            }
            Change::Create { folder } => {
                clones::create(self.clone(), project, folder).await?;
                return Ok(format!("The project is there, id {project}. The user has to trust it first."));
            }
            Change::Clone { address, folder } => {
                let folder = folder.to_string_lossy().into_owned();
                self.clones.begin(project, folder, "")?.run(self.clone(), &address).await?;
                return Ok(format!("The project is there, id {project}. The user has to trust it first."));
            }
            Change::Rename { project, name } => Command::RenameProject { project, name },
            Change::Archive { project, archived } => Command::ArchiveProject { project, archived },
            Change::Remove { project } => Command::RemoveProject { project },
        };
        self.run(CommandId::new(), command).await?;
        Ok("Done.".into())
    }

    async fn thread_place(&self, thread: ThreadId, arguments: &Value) -> Result<String, Failure> {
        let (branch, carry, then) = match Place::of(arguments)? {
            Place::Status => {
                let place = self.place(thread, None).await?;
                let mut said =
                    self.ask(|reply| Message::Told { thread, tool: crate::own::ABOUT.into(), reply }).await?;
                let trees = crucible_git::worktrees(&place.folder).await.map_err(refused)?;
                said.push_str("\n\nWorktrees of the repository:");
                for (folder, branch) in trees {
                    let branch = branch.map_or_else(|| "no branch".into(), |it| format!("branch {it}"));
                    said.push_str(&format!("\n- {folder} ({branch})"));
                }
                return Ok(said);
            }
            Place::Move { branch, carry, then } => (branch, carry, then),
        };
        let what = Afterwards::Move { branch, carry, then };
        self.ask(|reply| Message::Afterwards { thread, what, reply }).await?;
        Ok("The thread moves as soon as your turn has ended. End it now.".into())
    }

    /// Takes the thread elsewhere once its turn has ended, and goes on there.
    pub(super) async fn move_after(
        self,
        thread: ThreadId,
        branch: Option<String>,
        carry: bool,
        then: Option<String>,
    ) {
        let moved = self.move_thread(thread, branch, carry).await;
        if let Err(failure) = &moved {
            log::warn!("thread {thread}: it could not move: {failure}");
        }
        let Some(then) = then else { return };
        // The agent believes that it moves, so it hears if it does not.
        let text = match moved {
            Ok(_) => crucible_proto::from_crucible(&format!(
                "This thread has moved. You wanted to go on with:\n{then}"
            )),
            Err(failure) => crucible_proto::from_crucible(&format!(
                "This thread could not move ({failure}), so it is where it was. You wanted to go on with:\n{then}"
            )),
        };
        let send = Command::Send {
            thread,
            text,
            attachments: Vec::new(),
            delivery: crucible_proto::Delivery::Queue,
        };
        if let Err(failure) = self.run(CommandId::new(), send).await {
            log::warn!("thread {thread}: it did not go on after its move: {failure}");
        }
    }

    async fn servers_tool(&self, thread: ThreadId, arguments: &Value) -> Result<String, Failure> {
        let project = self.ask(|reply| Message::ProjectOf { thread, reply }).await?;
        let change = match Servers::of(arguments, Some(project))? {
            Servers::List => {
                let Reply::McpSetups { servers } = self.mcp_setups(None).await? else { unreachable!() };
                return Ok(projects::servers(&servers, Some(project)));
            }
            Servers::Set(server) => McpChange::Set(server),
            Servers::Remove(name) => {
                let Reply::McpSetups { servers } = self.mcp_setups(None).await? else { unreachable!() };
                if !servers.iter().any(|it| it.name == name && it.project == Some(project)) {
                    let said = "this project has no such server of its own";
                    return Err(Failure::new(FailureKind::NotFound, said));
                }
                McpChange::Remove(name, Some(project))
            }
        };
        self.ask(|reply| Message::MayChange { thread, reply }).await?;
        // A server is a program that runs without asking, so whoever adds one has to be allowed that much.
        if self.ask(|reply| Message::ModeOf { thread, reply }).await? != Mode::Full {
            let said = "only a thread that may do everything without asking sets up servers";
            return Err(Failure::new(FailureKind::NotAllowed, said));
        }
        let title = match &change {
            McpChange::Set(server) => match &server.url {
                Some(url) => {
                    format!("Give the agents of this project the MCP server {} at {url}", server.name)
                }
                None => {
                    let line = [&[server.command.clone()][..], &server.args].concat().join(" ");
                    format!(
                        "Give the agents of this project the MCP server {}, which runs: {line}",
                        server.name
                    )
                }
            },
            McpChange::Remove(name, _) => format!("Remove the MCP server {name} of this project"),
        };
        self.confirmed(thread, projects::MCP, title, arguments.clone()).await?;
        self.mcp_setups(Some(change)).await?;
        Ok("Done. Agents get to know it with their next session.".into())
    }

    /// Files from the folder of the thread, kept so that another thread can be given them.
    pub(super) async fn enclosed(
        &self,
        thread: ThreadId,
        paths: &[String],
    ) -> Result<Vec<Attachment>, Failure> {
        const MOST: usize = 8;
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        if paths.len() > MOST {
            return Err(Failure::new(FailureKind::Invalid, "at most 8 files"));
        }
        let folder = self.place(thread, None).await?.folder;
        let kept = Attachments::new(self.profile.attachments());
        let mut files = Vec::new();
        for path in paths {
            let path = projects::file(&folder, path)?;
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let bytes = crate::files::blocking(move || {
                let unread = |error: std::io::Error| Failure::new(FailureKind::Invalid, error.to_string());
                if std::fs::metadata(&path).map_err(unread)?.len() > LARGEST {
                    return Err(Failure::new(FailureKind::Invalid, "a file may have at most 20 MiB"));
                }
                std::fs::read(&path).map_err(unread)
            })
            .await?;
            let Reply::Attached { attachment } = kept.keep(name, bytes, false, true).await? else {
                unreachable!()
            };
            files.push(attachment);
        }
        Ok(files)
    }
}

impl Worker {
    pub(super) fn name_of(&self, project: ProjectId) -> Result<String, Failure> {
        let found = self.state.projects.get(&project).ok_or(Failure::from(Reason::NoProject))?;
        Ok(found.name.clone())
    }

    pub(super) fn mode_of(&self, thread: ThreadId) -> Result<Mode, Failure> {
        let found = self.state.threads.get(&thread).ok_or(Failure::from(Reason::NoThread))?;
        Ok(found.mode)
    }
}
