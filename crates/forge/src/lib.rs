//! Pull requests, issues, pipelines and releases on servers other than GitHub, each with the sign-in of its own program.
//!
//! What a server calls a merge request is a pull request here, as everywhere in Crucible.

mod azure;
mod bitbucket;
mod forgejo;
mod gitlab;
mod html;
mod jira;
mod keys;
mod known;
mod linear;
mod making;
mod me;
mod patch;
mod read;
mod remote;
pub mod run;
mod tracker;
pub mod web;

use std::path::Path;

use crucible_proto::{
    Changes, Discussing, Failure, Guard, Issue, IssueAct, IssueDetail, IssueQuery, LineRemark, MergeAct,
    Pull, PullAct, PullDetail, PullEdit, PullOptions, PullQuery, Reason, Release, ReleaseDetail,
    ReleaseDraft, Run, RunAct, RunDetail, Suggest, Suggested, Verdict,
};

pub use azure::Azure;
pub use bitbucket::Bitbucket;
pub use forgejo::{Forgejo, SignIn, Who, hosts as forgejo_hosts};
pub use gitlab::GitLab;
pub use jira::{Jira, site};
pub use keys::{any_token, know, owner, token};
pub use linear::Linear;
pub use making::{Made, hosts, make};
pub use read::log;
pub use remote::{Remote, Way, without_login};
pub use run::Trouble;
pub use tracker::{Tracker, places};

/// The server a project is on.
pub enum Forge {
    GitLab(GitLab),
    /// And Gitea.
    Forgejo(Forgejo),
    Azure(Azure),
    Bitbucket(Bitbucket),
}

/// Whether the branches of the folder are pushed to GitHub.
pub async fn on_github(folder: &Path) -> bool {
    let address = crucible_git::origin(folder).await.ok().flatten();
    address.and_then(|it| Remote::read(&it)).is_some_and(|it| known::is_github(it.name()))
}

/// Passes a call on to the server in question.
macro_rules! pass {
    ($self:ident.$($call:tt)+) => {
        match $self {
            Self::GitLab(it) => it.$($call)+.await,
            Self::Forgejo(it) => it.$($call)+.await,
            Self::Azure(it) => it.$($call)+.await,
            Self::Bitbucket(it) => it.$($call)+.await,
        }
    };
}

impl Forge {
    /// `None` for GitHub, for a server nobody knows and for a folder without one.
    pub async fn of(folder: &Path) -> Option<Self> {
        let address = crucible_git::origin(folder).await.ok()??;
        // Their programs are told the server and the project, and a worktree they work in could not be deleted.
        let nowhere = std::env::temp_dir();
        let remote = Remote::read(&address)?;
        match known::kind(&remote).await? {
            known::Kind::Bitbucket => Bitbucket::new(&remote).map(Self::Bitbucket),
            known::Kind::Azure => Azure::new(folder, &remote).map(Self::Azure),
            known::Kind::GitLab => Some(Self::GitLab(GitLab::new(&nowhere, &remote))),
            known::Kind::Forgejo => {
                Some(Self::Forgejo(Forgejo::new(&nowhere, &remote, forgejo::sign_in(&remote).await)))
            }
        }
    }

    /// The pull request of a branch: the open one, or else the last there was.
    pub async fn pull(&self, branch: &str) -> Result<Option<Pull>, Failure> {
        pass!(self.pull(branch))
    }

    /// Those that fit, the ones updated last first, and whether there are more than `most`.
    pub async fn pulls(&self, query: &PullQuery, most: usize) -> Result<(Vec<Pull>, bool), Failure> {
        pass!(self.pulls(query, most))
    }

    pub async fn pull_detail(&self, number: u64) -> Result<PullDetail, Failure> {
        pass!(self.pull_detail(number))
    }

    /// What it changes, as Git writes it.
    pub async fn diff(&self, number: u64) -> Result<Changes, Failure> {
        pass!(self.diff(number))
    }

    /// Opens one for `branch`, which is on the server already.
    pub async fn open(
        &self,
        branch: &str,
        onto: &str,
        title: &str,
        body: &str,
        draft: bool,
    ) -> Result<(), Failure> {
        pass!(self.open(branch, onto, title, body, draft))
    }

    /// What one commit of a pull request changes.
    pub async fn commit_diff(&self, commit: &str) -> Result<Changes, Failure> {
        pass!(self.commit_diff(commit))
    }

    pub async fn ready(&self, number: u64) -> Result<(), Failure> {
        pass!(self.ready(number))
    }

    /// Under which name the server keeps a pull request whose branch is in another repository.
    pub fn pull_ref(&self, number: u64) -> Option<String> {
        match self {
            Self::GitLab(_) => Some(format!("refs/merge-requests/{number}/head")),
            Self::Forgejo(_) => Some(format!("refs/pull/{number}/head")),
            Self::Azure(_) | Self::Bitbucket(_) => None,
        }
    }

    /// Does with it what `can` of its [`PullDetail`] allows.
    pub async fn act_on_pull(&self, number: u64, act: &PullAct) -> Result<(), Failure> {
        let empty = match act {
            PullAct::Comment { body } | PullAct::Reword { body, .. } => body.trim().is_empty(),
            PullAct::Rename { title } => title.trim().is_empty(),
            _ => false,
        };
        if empty {
            return Err(Reason::Unknown.into());
        }
        match act {
            PullAct::Comment { body } => return self.comment(number, body).await,
            PullAct::Ready => return self.ready(number).await,
            PullAct::Close { body } | PullAct::Reopen { body } if !body.trim().is_empty() => {
                self.comment(number, body).await?;
            }
            _ => {}
        }
        pass!(self.act_on_pull(number, act))
    }

    /// Only while `head` is its last commit, so that nothing is merged that nobody saw.
    /// With `strip`, lines that name an agent as an author are left out of what the merge writes.
    pub async fn merge(&self, number: u64, head: &str, act: MergeAct, strip: bool) -> Result<(), Failure> {
        if head.is_empty() && matches!(act, MergeAct::Merge { .. } | MergeAct::Auto(_)) {
            return Err(Reason::Unknown.into());
        }
        pass!(self.merge(number, head, act, strip))
    }

    /// What the user may mean who writes `words`. Not every forge can be asked for everything.
    pub async fn suggest(&self, what: Suggest, words: &str) -> Result<Suggested, Failure> {
        match self {
            Self::GitLab(it) => it.suggest(what, words).await,
            Self::Forgejo(it) => it.suggest(what).await,
            Self::Azure(_) | Self::Bitbucket(_) => Err(Reason::NotOffered.into()),
        }
    }

    pub async fn options(&self) -> Result<PullOptions, Failure> {
        pass!(self.options())
    }

    pub async fn edit(&self, number: u64, change: &PullEdit) -> Result<(), Failure> {
        pass!(self.edit(number, change))
    }

    pub async fn discuss(&self, discussion: &str, act: &Discussing) -> Result<(), Failure> {
        pass!(self.discuss(discussion, act))
    }

    pub async fn review(
        &self,
        number: u64,
        head: &str,
        verdict: Verdict,
        body: &str,
        remarks: &[LineRemark],
    ) -> Result<(), Failure> {
        pass!(self.review(number, head, verdict, body, remarks))
    }

    /// Says something about a pull request as a whole.
    pub async fn comment(&self, number: u64, body: &str) -> Result<(), Failure> {
        pass!(self.comment(number, body))
    }

    /// Whether the server guards the branch, and how.
    pub async fn guard(&self, branch: &str) -> Option<Guard> {
        pass!(self.guard(branch))
    }

    /// The log of the check at this address.
    pub async fn log(&self, url: &str) -> Result<String, Failure> {
        pass!(self.log(url))
    }

    /// Those that fit, in the order that is asked for, and whether there are more than `most`.
    pub async fn issues(&self, query: &IssueQuery, most: usize) -> Result<(Vec<Issue>, bool), Failure> {
        pass!(self.issues(query, most))
    }

    pub async fn issue(&self, number: u64) -> Result<IssueDetail, Failure> {
        pass!(self.issue(number))
    }

    /// Makes one, and says its number.
    pub async fn create_issue(
        &self,
        title: &str,
        body: &str,
        labels: &[String],
        assignees: &[String],
    ) -> Result<u64, Failure> {
        let title = title.trim();
        if title.is_empty() {
            return Err(Reason::Unknown.into());
        }
        pass!(self.create_issue(title, body, labels, assignees))
    }

    pub async fn change_issue(&self, number: u64, act: &IssueAct) -> Result<(), Failure> {
        let empty = match act {
            IssueAct::Comment { body } => body.trim().is_empty(),
            IssueAct::Rename { title } => title.trim().is_empty(),
            _ => false,
        };
        if empty {
            return Err(Reason::Unknown.into());
        }
        pass!(self.change_issue(number, act))
    }

    pub async fn runs(&self) -> Result<Vec<Run>, Failure> {
        pass!(self.runs())
    }

    pub async fn run(&self, run: u64) -> Result<RunDetail, Failure> {
        pass!(self.run(run))
    }

    pub async fn act_on_run(&self, run: u64, act: RunAct) -> Result<(), Failure> {
        pass!(self.act_on_run(run, act))
    }

    pub async fn releases(&self) -> Result<Vec<Release>, Failure> {
        pass!(self.releases())
    }

    pub async fn release(&self, tag: &str) -> Result<ReleaseDetail, Failure> {
        pass!(self.release(tag))
    }

    /// Makes one, or changes the one that has the tag `was`.
    pub async fn save_release(&self, was: Option<&str>, release: &ReleaseDraft) -> Result<(), Failure> {
        pass!(self.save_release(was, release))
    }

    pub async fn delete_release(&self, tag: &str) -> Result<(), Failure> {
        pass!(self.delete_release(tag))
    }
}
