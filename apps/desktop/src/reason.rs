//! Says in the language of the app why something was refused.

use crucible_client::ClientError;
use crucible_kit::Texts;
use crucible_proto::{Failure, FailureKind, Reason};

/// What Git, a provider or the system said stays as it is.
pub fn said(failure: &Failure, texts: &Texts) -> String {
    if is_lost(failure) {
        return texts.disconnected.to_owned();
    }
    let known = match failure.reason {
        Some(Reason::NoThread) => texts.because_no_thread,
        Some(Reason::NoProject) => texts.because_no_project,
        Some(Reason::NoAccount) => texts.because_no_account,
        Some(Reason::NoAcp) => texts.because_no_acp,
        Some(Reason::NoAcpRegistry) => texts.because_no_acp_registry,
        Some(Reason::BadAccountId) => texts.because_bad_account_id,
        Some(Reason::NoWriter) => texts.because_no_writer,
        Some(Reason::KnownProject) => texts.because_known_project,
        Some(Reason::ThreadsLeft) => texts.because_threads_left,
        Some(Reason::GoalStays) => texts.because_goal_stays,
        Some(Reason::Closed) => texts.because_closed,
        Some(Reason::SessionEnded) => texts.because_session_ended,
        Some(Reason::NothingRuns) => texts.because_nothing_runs,
        Some(Reason::NotQueued) => texts.not_queued,
        Some(Reason::NoWayBack) => texts.because_no_way_back,
        Some(Reason::Running) => texts.because_running,
        Some(Reason::Untrusted) => texts.because_untrusted,
        Some(Reason::NotKept) => texts.because_not_kept,
        Some(Reason::NoWorktree) => texts.because_no_worktree,
        Some(Reason::Placing) => texts.because_placing,
        Some(Reason::NoFolder) => texts.because_no_folder,
        Some(Reason::NoWholePath) => texts.because_no_whole_path,
        Some(Reason::Stopping) => texts.because_stopping,
        Some(Reason::Merging) => texts.because_merging,
        Some(Reason::CreditsAgent) => texts.because_credits_agent,
        Some(Reason::NoForgeProgram) => texts.because_no_forge_program,
        Some(Reason::NoForgeLogin) => texts.because_no_forge_login,
        Some(Reason::NoGitlabProgram) => texts.because_no_gitlab_program,
        Some(Reason::NoGitlabLogin) => texts.because_no_gitlab_login,
        Some(Reason::NoAzureProgram) => texts.because_no_azure_program,
        Some(Reason::NoAzureLogin) => texts.because_no_azure_login,
        Some(Reason::NoHost) => texts.because_no_host,
        Some(Reason::HostOff) => texts.because_host_off,
        Some(Reason::BadToken) => texts.because_bad_token,
        Some(Reason::NoGenerator) => texts.because_no_generator,
        Some(Reason::BadAddress) => texts.because_bad_address,
        Some(Reason::NoForge) => texts.because_no_forge,
        Some(Reason::NotOffered) => texts.because_not_offered,
        Some(Reason::PullMoved) => texts.because_pull_moved,
        Some(Reason::NoServer) => texts.because_no_server,
        Some(Reason::NoBranch) => texts.because_no_branch,
        Some(Reason::NoCommit) => texts.because_no_commit,
        Some(Reason::Behind) => texts.because_behind,
        Some(Reason::Protected) => texts.because_protected,
        Some(Reason::LargeFile) => texts.because_large_file,
        Some(Reason::PrivateEmail) => texts.because_private_email,
        Some(Reason::NoPermission) => texts.because_no_permission,
        Some(Reason::NoSignIn) => texts.because_no_sign_in,
        Some(Reason::Diverged) => texts.because_diverged,
        Some(Reason::NoFile) => texts.because_no_file,
        Some(Reason::OutsideProject) => texts.because_outside_project,
        Some(Reason::IsFolder) => texts.because_is_folder,
        Some(Reason::AccountOff) => texts.because_account_off,
        Some(Reason::BadWindow) => texts.because_bad_window,
        Some(Reason::BadArguments) => texts.because_bad_arguments,
        Some(Reason::BadEndpoint) => texts.because_bad_endpoint,
        Some(Reason::BadPrices) => texts.because_bad_prices,
        Some(Reason::NoSecret) => texts.because_no_secret,
        Some(Reason::McpNoSignIn) => texts.because_mcp_no_sign_in,
        Some(Reason::McpNoAnswer) => texts.because_mcp_no_answer,
        Some(Reason::McpNeedsClient) => texts.because_mcp_needs_client,
        Some(Reason::McpBadClient) => texts.because_mcp_bad_client,
        Some(Reason::McpStrange) => texts.because_mcp_strange,
        Some(Reason::McpAgain) => texts.because_mcp_again,
        Some(Reason::McpOtherAddress) => texts.because_mcp_other_address,
        Some(Reason::McpDeclined) => texts.because_mcp_declined,
        Some(Reason::NoReset) => texts.because_no_reset,
        Some(Reason::McpRefused) => texts.because_mcp_refused,
        Some(Reason::BadVariable) => texts.because_bad_variable,
        Some(Reason::AccountUsed) => texts.because_account_used,
        Some(Reason::Updating) => texts.because_updating,
        Some(Reason::AgentWorks) => texts.because_agent_works,
        Some(Reason::SessionInUse) => texts.because_session_in_use,
        Some(Reason::NotUpdated) => texts.because_not_updated,
        Some(Reason::NoAction) => texts.because_no_action,
        Some(Reason::FileExists) => texts.because_file_exists,
        Some(Reason::FolderTaken) => texts.because_folder_taken,
        Some(Reason::NoParent) => texts.because_no_parent,
        Some(Reason::Stopped) => texts.because_stopped,
        Some(Reason::NoStart) => texts.because_no_start,
        Some(Reason::NoFork) => texts.because_no_fork,
        Some(Reason::NothingNew) => texts.because_nothing_new,
        Some(Reason::OriginWorks) => texts.because_origin_works,
        Some(Reason::HandedOver) => texts.because_handed_over,
        Some(Reason::Asking) => texts.because_asking,
        Some(Reason::OtherHandover) => texts.because_other_handover,
        Some(Reason::Damaged) => texts.because_damaged,
        Some(Reason::OtherRepository) => texts.because_other_repository,
        Some(Reason::NoRepository) => texts.because_no_repository,
        Some(Reason::Moved) => texts.because_moved,
        Some(Reason::NoFit) => texts.because_no_fit,
        Some(Reason::Working) => texts.because_working,
        Some(Reason::Building) => texts.because_building,
        Some(Reason::Mounted) => texts.because_mounted,
        Some(Reason::Tracked) => texts.because_tracked,
        Some(Reason::Changed) => texts.packages_changed,
        Some(Reason::Unsaved) => texts.because_unsaved,
        Some(Reason::Open) => texts.because_open,
        Some(Reason::NoLog) => texts.because_no_log,
        Some(Reason::OtherMachine) => texts.because_other_machine,
        Some(Reason::StashFull) => texts.because_stash_full,
        Some(Reason::NoImage) => texts.because_no_image,
        Some(Reason::TooLargeToCopy) => texts.because_too_large_to_copy,
        Some(Reason::TooLarge) => texts.because_too_large,
        Some(Reason::BadMachine) => texts.because_bad_machine,
        Some(Reason::NoMachine) => texts.because_no_machine,
        Some(Reason::NoMachineScreen) => texts.because_no_machine_screen,
        Some(Reason::StillAsleep) => texts.because_still_asleep,
        Some(Reason::NoAnswer) => texts.because_no_answer,
        Some(Reason::MachineFull) => texts.because_machine_full,
        Some(Reason::NeedsMemory) => texts.memory_ask_why,
        Some(Reason::NoTemplate) => texts.because_no_template,
        Some(Reason::TemplateInUse) => texts.because_template_in_use,
        Some(Reason::VmNameTaken) => texts.because_vm_name_taken,
        Some(Reason::BadVmName) => texts.because_bad_vm_name,
        Some(Reason::BadVmSize) => texts.because_bad_vm_size,
        Some(Reason::VmNotOff) => texts.because_vm_not_off,
        Some(Reason::NoCopy) => texts.because_no_copy,
        Some(Reason::CopyUnfinished) => texts.because_copy_unfinished,
        Some(Reason::WorkLeft) => texts.because_work_left,
        Some(Reason::WorkUnseen) => texts.because_work_unseen,
        Some(Reason::NoTerminal) => texts.because_no_terminal,
        Some(Reason::TooManyTerminals) => texts.because_too_many_terminals,
        Some(Reason::NoProgram) => texts.because_no_program,
        // They come with what SQLite said, which is more than a translation could.
        Some(Reason::Broken | Reason::NotBroken | Reason::Unknown) | None => return failure.message.clone(),
    };
    known.to_owned()
}

/// Whether it only says that the daemon went away before it answered.
pub fn is_lost(failure: &Failure) -> bool {
    *failure == Failure::from(ClientError::Disconnected)
}

/// Something that went wrong in the app itself.
pub fn own(error: &impl std::fmt::Display) -> Failure {
    Failure::new(FailureKind::Internal, format!("{error:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_reasons_are_said_in_the_language_of_the_app() {
        let failure = Failure::from(Reason::Building);
        assert_eq!(said(&failure, Texts::of(Some("de"))), "Dort läuft gerade ein Build.");
        assert_eq!(said(&failure, Texts::of(None)), "A build is running.");
        // Git's own words stay, and so do those of a newer daemon.
        let mut failure = own(&"git: rejected");
        assert_eq!(said(&failure, Texts::of(Some("de"))), "git: rejected");
        failure.reason = Some(Reason::Unknown);
        assert_eq!(said(&failure, Texts::of(Some("de"))), "git: rejected");
    }
}
