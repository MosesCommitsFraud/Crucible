//! What agents do with pull requests and issues by Crucible's own tools. Others see all of it, in the user's name, so
//! the user is asked each time.

use crucible_proto::{
    Command, CommandId, Discussing, Failure, FailureKind, IssueAct, PullAct, Reason, ThreadId,
};
use serde_json::Value;

use super::{Engine, Message};
use crate::own::{issues, pulls};

/// What was done of a change with some steps before one of them failed.
fn halfway(done: usize, all: usize, failure: Failure) -> Failure {
    if done == 0 {
        return failure;
    }
    Failure::new(failure.kind, format!("{done} of {all} changes were made, then: {failure}"))
}

impl Engine {
    pub(super) async fn forging(
        &self,
        thread: ThreadId,
        tool: &str,
        arguments: &Value,
    ) -> Result<String, Failure> {
        self.ask(|reply| Message::MayChange { thread, reply }).await?;
        let confirmed = |title: String| self.confirmed(thread, tool, title, arguments.clone());
        let number = || {
            let given = arguments["number"].as_u64();
            given.ok_or_else(|| Failure::new(FailureKind::Invalid, "give the number"))
        };
        let project = self.ask(|reply| Message::ProjectOf { thread, reply }).await?;
        match tool {
            pulls::OPEN => {
                let word = |key: &str| arguments[key].as_str().map(str::trim).unwrap_or_default();
                let (title, body) = (word("title"), word("body"));
                if title.is_empty() {
                    return Err(Failure::new(FailureKind::Invalid, "a pull request needs a title"));
                }
                confirmed(format!("Push this branch and open the pull request \"{title}\"")).await?;
                self.open_pull(thread, title, body, arguments["draft"] == true, false).await?;
                Ok("The pull request is open. The user sees it beside this thread.".into())
            }
            pulls::CHANGE => {
                let (number, (steps, said)) = (number()?, pulls::changes(arguments)?);
                confirmed(format!("{said}: pull request #{number}")).await?;
                let all = steps.len();
                for (done, step) in steps.into_iter().enumerate() {
                    let made = match step {
                        pulls::Step::Act(act) => self.act_on_pull(project, number, act).await,
                        pulls::Step::Edit(edit) => self.edit_pull(project, number, edit).await,
                    };
                    made.map_err(|failure| halfway(done, all, failure))?;
                }
                Ok(format!("Pull request #{number} is changed."))
            }
            pulls::REVIEW => {
                let (number, head) = (number()?, pulls::head(arguments)?);
                let pulls::Review { verdict, body, remarks } = pulls::review(arguments)?;
                let what = match verdict {
                    crucible_proto::Verdict::Approve => "Approve",
                    crucible_proto::Verdict::RequestChanges => "Request changes to",
                    crucible_proto::Verdict::Comment => "Review",
                };
                confirmed(format!("{what} pull request #{number}")).await?;
                self.review_pull(project, number, head, verdict, body, remarks).await?;
                Ok(format!("The review of pull request #{number} is handed in."))
            }
            pulls::MERGE => {
                let (number, head, act) = (number()?, pulls::head(arguments)?, pulls::merging(arguments)?);
                confirmed(format!("Merge pull request #{number}")).await?;
                let auto = matches!(act, crucible_proto::MergeAct::Auto(_));
                self.merge_on_page(project, number, head, act).await?;
                Ok(if auto {
                    format!("Pull request #{number} is merged once nothing stands in the way.")
                } else {
                    format!("Pull request #{number} is merged.")
                })
            }
            pulls::RERUN => {
                let number = number()?;
                let url = arguments["url"].as_str().map(str::trim).unwrap_or_default().to_owned();
                if url.is_empty() {
                    return Err(Failure::new(FailureKind::Invalid, "give the url of the check"));
                }
                confirmed(format!("Run a check of pull request #{number} again")).await?;
                self.act_on_pull(project, number, PullAct::Rerun { url }).await?;
                Ok("The check runs again.".into())
            }
            pulls::WATCH => {
                // Its result goes to the thread that gave the task, which may watch it itself.
                if self.ask(|reply| Message::GivenBy { thread, reply }).await?.is_some() {
                    let said = "a task watches no pull request: report to the thread that gave it";
                    return Err(Failure::new(FailureKind::NotAllowed, said));
                }
                let on = arguments["on"] != false;
                self.run(CommandId::new(), Command::Watch { thread, on }).await?;
                Ok(if on { "Watching. End your turn now." } else { "Not watching any more." }.into())
            }
            issues::CREATE => {
                let issue = issues::created(arguments)?;
                confirmed(format!("Open the issue \"{}\"", issue.title)).await?;
                let place = self.ask(|reply| Message::IssuePlace { project, reply }).await?;
                let number = crate::issues::create(&place, &issue).await?;
                Ok(format!("Issue {} is open.", place.called(number)))
            }
            issues::CHANGE => {
                let (number, acts) = (number()?, issues::changes(arguments)?);
                let place = self.ask(|reply| Message::IssuePlace { project, reply }).await?;
                let called = place.called(number);
                let what = match acts.last() {
                    Some(IssueAct::Close { .. }) => "Close",
                    Some(IssueAct::Reopen) => "Open again:",
                    _ => "Change",
                };
                confirmed(format!("{what} issue {called}")).await?;
                let all = acts.len();
                for (done, act) in acts.iter().enumerate() {
                    let made = crate::issues::change(&place, number, act).await;
                    made.map_err(|failure| halfway(done, all, failure))?;
                }
                Ok(format!("Issue {called} is changed."))
            }
            issues::COMMENT => self.remark(thread, project, number()?, arguments).await,
            _ => Err(Reason::Unknown.into()),
        }
    }

    async fn remark(
        &self,
        thread: ThreadId,
        project: crucible_proto::ProjectId,
        number: u64,
        arguments: &Value,
    ) -> Result<String, Failure> {
        let body = arguments["body"].as_str().map(str::trim).unwrap_or_default().to_owned();
        let discussion = arguments["discussion"].as_str().map(str::trim).filter(|it| !it.is_empty());
        let settled = arguments["settled"].as_bool().filter(|_| discussion.is_some());
        if body.is_empty() && settled.is_none() {
            return Err(Failure::new(FailureKind::Invalid, "say something"));
        }
        let confirmed = |title: String| self.confirmed(thread, issues::COMMENT, title, arguments.clone());
        if let Some(discussion) = discussion {
            let what = match (body.is_empty(), settled) {
                (false, None) => "Answer",
                (_, Some(true)) => "Settle",
                (_, Some(false)) => "Open again:",
                (true, None) => unreachable!(),
            };
            confirmed(format!("{what} a discussion on pull request #{number}")).await?;
            if !body.is_empty() {
                self.discuss(project, discussion.to_owned(), Discussing::Answer(body)).await?;
            }
            if let Some(settled) = settled {
                let act = if settled { Discussing::Settle } else { Discussing::Reopen };
                self.discuss(project, discussion.to_owned(), act).await?;
            }
            return Ok("Done.".into());
        }
        if arguments["pull_request"] == true {
            confirmed(format!("Comment on pull request #{number}")).await?;
            self.act_on_pull(project, number, PullAct::Comment { body }).await?;
            return Ok(format!("The comment is on pull request #{number}."));
        }
        let place = self.ask(|reply| Message::IssuePlace { project, reply }).await?;
        confirmed(format!("Comment on issue {}", place.called(number))).await?;
        crate::issues::change(&place, number, &IssueAct::Comment { body }).await?;
        Ok(format!("The comment is on {}.", place.called(number)))
    }
}
