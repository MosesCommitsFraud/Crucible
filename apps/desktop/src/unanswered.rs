//! What the user did that a lost connection left open. It is said once the connection is back, as only then they can
//! look whether it went through.

use std::sync::Arc;

use crucible_kit::Texts;
use crucible_proto::machine::MachineAct;
use crucible_proto::{Call, MergeAct};

use crate::app::App;

pub struct Unanswered {
    machine: Option<Arc<str>>,
    what: &'static str,
    /// Whether it went out, so that it may be done.
    sent: bool,
}

impl App {
    pub fn note_unanswered(&mut self, machine: Option<&Arc<str>>, call: &Call, sent: bool) {
        let Some(what) = deed(call, self.spoken()) else { return };
        // The same thing again is no news, but that it may be done after all is.
        match self.unanswered.iter_mut().find(|it| it.machine.as_ref() == machine && it.what == what) {
            Some(known) => known.sent |= sent,
            None => self.unanswered.push(Unanswered { machine: machine.cloned(), what, sent }),
        }
    }

    /// The connection to this computer is back.
    pub fn say_unanswered(&mut self, machine: Option<&Arc<str>>) {
        let all = std::mem::take(&mut self.unanswered);
        let (here, others): (Vec<_>, _) = all.into_iter().partition(|it| it.machine.as_ref() == machine);
        self.unanswered = others;
        if here.is_empty() {
            return;
        }
        let texts = self.spoken();
        let title = match machine {
            None => texts.was_lost.to_owned(),
            Some(address) => texts.was_lost_to.replacen("{}", &self.name_of(&Some(address.clone())), 1),
        };
        let part = |sent: bool, words: &str| {
            let those: Vec<_> = here.iter().filter(|it| it.sent == sent).map(|it| it.what).collect();
            (!those.is_empty()).then(|| words.replacen("{}", &those.join(", "), 1))
        };
        let parts = [part(true, texts.perhaps_done), part(false, texts.never_sent)];
        let about = parts.into_iter().flatten().collect::<Vec<_>>().join("\n");
        self.say_until_closed(title, about);
    }
}

/// What the user did with it. `None` for what only asks, and for what they see anyway once the connection is back.
fn deed(call: &Call, texts: &Texts) -> Option<&'static str> {
    Some(match call {
        Call::Within { ask, .. } => return deed(ask, texts),
        Call::Commit { .. } | Call::CommitPart { .. } => texts.commit,
        Call::Push { .. } => texts.push,
        Call::CatchUp { .. } => texts.did_pull_latest,
        Call::Sync { .. } => texts.did_sync,
        Call::Publish { .. } | Call::PublishProject { .. } => texts.publish_repository,
        Call::InitRepository { .. } | Call::CreateProject { .. } => texts.create_project,
        Call::CloneProject { .. } | Call::CloneBeside { .. } => texts.clone_project,
        Call::OpenPull { .. } => texts.create_pull,
        Call::MergePull { .. } | Call::MergeOnPage { act: MergeAct::Merge { .. }, .. } => texts.merge,
        Call::MergeOnPage { .. }
        | Call::ActOnPull { .. }
        | Call::EditPull { .. }
        | Call::ReadyPull { .. } => texts.did_change_pull,
        Call::ActOnQueue { .. } => texts.did_queue,
        Call::ReviewPull { .. } => texts.review_send,
        Call::Discuss { .. } => texts.did_discuss,
        Call::CreateIssue { .. } => texts.issue_create,
        Call::ActOnIssue { .. } => texts.did_change_issue,
        Call::SaveRelease { .. } | Call::DeleteRelease { .. } => texts.did_change_release,
        Call::ActOnRun { .. } => texts.did_workflow,
        Call::ActOnNotice { .. } => texts.did_notice,
        Call::Switch { .. } | Call::SwitchThread { .. } | Call::TakePull { .. } => texts.did_switch,
        Call::GoBack { .. } => texts.did_go_back,
        Call::Restore { .. } | Call::Discard { .. } => texts.files_too,
        Call::SaveFile { .. } | Call::CreateFile { .. } | Call::MoveFile { .. } | Call::PlaceFile { .. } => {
            texts.did_change_files
        }
        Call::RemoveWorktree { .. } | Call::RemoveLeftover { .. } => texts.worktree_remove,
        Call::MoveThread { .. } | Call::MoveThreadTo { .. } => texts.relocate,
        Call::MoveProject { .. } => texts.did_move_project,
        Call::WriteTitle { .. } => texts.rename_thread,
        Call::WriteGuide { .. } => texts.write_guide,
        Call::EndProgram { .. } => texts.did_end_program,
        Call::BringThreads { .. } | Call::BringSession { .. } | Call::ForgetSession { .. } => {
            texts.did_sessions
        }
        Call::CleanStorage { .. } | Call::Clear => texts.clears_builds,
        Call::ClearProfile { .. } => texts.browser_profile_clear,
        Call::ResetLimits { .. } => texts.did_reset_limit,
        Call::Install { .. } => texts.did_install,
        Call::Attach { .. } => texts.did_attach,
        Call::KeepKey { .. } | Call::AnswerSecret { .. } => texts.save_secret,
        Call::MachineAct { act: MachineAct::Look, .. } => return None,
        Call::VmAct { .. } | Call::MachineAct { .. } => texts.did_machine,
        Call::AddAccount { .. }
        | Call::RenameAccount { .. }
        | Call::SetUpAccount { .. }
        | Call::SignOutAccount { .. }
        | Call::RemoveAccount { .. }
        | Call::FetchAcp { .. }
        | Call::SetUpkeep { .. }
        | Call::SetPrices { .. }
        | Call::AddQuota { .. }
        | Call::RemoveQuota { .. }
        | Call::SaveWorktreeSetup { .. }
        | Call::SwitchServer { .. }
        | Call::RevokeTools { .. }
        | Call::SwitchToolGroup { .. }
        | Call::Advised { .. }
        | Call::SetWriting { .. }
        | Call::KeepGenerator { .. }
        | Call::SwitchGenerator { .. }
        | Call::RemoveGenerator { .. }
        | Call::McpSignedIn { .. }
        | Call::McpSignOut { .. }
        | Call::BarServer { .. }
        | Call::SetUpMcp { .. }
        | Call::RemoveMcp { .. }
        | Call::SecretStores { change: Some(_) }
        | Call::SignInTo { .. }
        | Call::SignOutOf { .. }
        | Call::SaveTeamTemplate { .. }
        | Call::RemoveTeamTemplate { .. }
        | Call::ModelClass { .. }
        | Call::AccountTasksAtOnce { .. }
        | Call::Team { .. }
        | Call::TasksAtOnce { .. }
        | Call::PauseAgents { .. }
        | Call::SaveMachine { .. }
        | Call::RemoveMachine { .. }
        | Call::SwitchPlugin { .. }
        | Call::SwitchSkill { .. }
        | Call::SkipSetup { .. }
        | Call::CountElsewhere { .. } => texts.did_settings,
        // Sent again by itself.
        Call::Run { .. }
        // Ends the connection when it goes well.
        | Call::Shutdown
        | Call::Power { .. }
        // Has a window of its own that says how far it came.
        | Call::HandOut { .. }
        | Call::HandBack { .. }
        | Call::HandedOver { .. }
        | Call::TakeOver { .. }
        | Call::Arrived { .. }
        | Call::RestoreDatabase { .. }
        // What it does is seen at once.
        | Call::OpenTerminal { .. }
        | Call::CloseTerminal { .. }
        | Call::Browse { .. }
        | Call::StopClone { .. }
        | Call::LocalModel { .. }
        | Call::Llama { .. }
        | Call::McpSignIn { .. }
        // Not from this window.
        | Call::OwnTools { .. }
        | Call::UseTool { .. }
        // Only asks.
        | Call::Subscribe { .. }
        | Call::Conversation { .. }
        | Call::Output { .. }
        | Call::Accounts
        | Call::CheckAccounts
        | Call::CheckLimits
        | Call::AcpAgents { .. }
        | Call::Upkeep
        | Call::Prices
        | Call::Quotas { .. }
        | Call::Repository { .. }
        | Call::ProjectFolders { .. }
        | Call::Changes { .. }
        | Call::Compared { .. }
        | Call::ChangesSince { .. }
        | Call::Outgoing { .. }
        | Call::ForgeHosts
        | Call::GithubYear
        | Call::Pull { .. }
        | Call::Pulls { .. }
        | Call::PullDetail { .. }
        | Call::Tracking { .. }
        | Call::Inbox { .. }
        | Call::Issues { .. }
        | Call::IssueDetail { .. }
        | Call::IssueTemplates { .. }
        | Call::Releases { .. }
        | Call::Runs { .. }
        | Call::RunDetail { .. }
        | Call::ReleaseDetail { .. }
        | Call::ReleaseNotes { .. }
        | Call::Names { .. }
        | Call::FilesAt { .. }
        | Call::FileAt { .. }
        | Call::PullDiff { .. }
        | Call::History { .. }
        | Call::Graph { .. }
        | Call::MergeQueue { .. }
        | Call::Blame { .. }
        | Call::Steps { .. }
        | Call::CommitDiff { .. }
        | Call::PullOptions { .. }
        | Call::Suggest { .. }
        | Call::CheckLog { .. }
        | Call::PullArtifacts { .. }
        | Call::Uncommitted { .. }
        | Call::Underway { .. }
        | Call::DrawPage { .. }
        | Call::WorktreeSetup { .. }
        | Call::DeclaredActions { .. }
        | Call::Listening { .. }
        | Call::Written { .. }
        | Call::KnownProjects
        | Call::AgentSessions { .. }
        | Call::ReachRepository { .. }
        | Call::Folder { .. }
        | Call::Skills { .. }
        | Call::ToolGroups
        | Call::Tasks
        | Call::AccountTasks
        | Call::ModelClasses
        | Call::Writing
        | Call::LookAtGenerator { .. }
        | Call::TryGenerator { .. }
        | Call::Guide { .. }
        | Call::McpSetups
        | Call::McpStates { .. }
        | Call::McpFound
        | Call::McpTroubles
        | Call::SecretStores { change: None }
        | Call::CheckSecret { .. }
        | Call::Services
        | Call::TeamTemplates
        | Call::Local
        | Call::Load
        | Call::Stirred { .. }
        | Call::Vms
        | Call::Machines { .. }
        | Call::TryMachine { .. }
        | Call::Storage
        | Call::LastStorage
        | Call::Programs
        | Call::Hosts
        | Call::WatchTerminal { .. }
        | Call::UnwatchTerminal { .. }
        | Call::WatchScreen { .. }
        | Call::WatchMachineScreen { .. }
        | Call::OpenDesktop { .. }
        | Call::WayIn { .. }
        | Call::WatchDesktop { .. }
        | Call::UnwatchScreen { .. }
        | Call::HoldScreen { .. }
        | Call::WatchBrowser { .. }
        | Call::IgnoredFiles { .. }
        | Call::TakeFile { .. }
        | Call::Clones
        | Call::Installs { .. }
        | Call::Search { .. }
        | Call::SearchThreads { .. }
        | Call::Spent { .. }
        | Call::SpentElsewhere { .. }
        | Call::Files { .. }
        | Call::ProjectFiles { .. }
        | Call::File { .. }
        | Call::FilePart { .. }
        | Call::Status
        | Call::Logs { .. } => return None,
    })
}

#[cfg(test)]
mod tests {
    use crucible_proto::ThreadId;

    use super::*;

    #[test]
    fn the_same_deed_on_two_computers_is_said_of_both() {
        let mut app = App::new();
        let all: [Arc<str>; 2] = ["laptop".into(), "server".into()];
        for machine in &all {
            app.note_unanswered(Some(machine), &Call::Push { thread: ThreadId::new() }, true);
        }
        all.iter().for_each(|it| app.say_unanswered(Some(it)));
        assert_eq!(app.toasts.entries().len(), 2);
    }
}
