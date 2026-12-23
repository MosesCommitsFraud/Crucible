use crucible_proto::{
    Changes, Check, CheckEnd, CheckState, Checks, Discussing, Failure, Guard, LineRemark, MergeAct, MergeBox,
    MergeState, Merging, Pull, PullAct, PullCan, PullCommit, PullDetail, PullEdit, PullFacet, PullOptions,
    PullQuery, PullRole, PullState, PullWhich, Reason, Remark, Reviewed, Verdict,
};
use serde_json::{Value, json};
use tokio::task::JoinSet;

use super::issues::remark;
use super::{Forgejo, MOST};
use crate::me::me;
use crate::patch;
use crate::read::{each, finished, instant, label, list, log, long, part, query as query_of, spoken, text};

/// The remarks on lines are asked for per review. More reviews than this are left out.
const REVIEWS: usize = 40;
/// As many as [`MOST`] says.
const PAGE: usize = 50;
/// So are the pages of a list and of what happened to a pull request.
const PAGES: usize = 5;

impl Forgejo {
    fn one(&self, number: u64, rest: &str) -> String {
        self.at(&format!("pulls/{number}{rest}"))
    }

    pub async fn pull(&self, branch: &str) -> Result<Option<Pull>, Failure> {
        // Not every version looks for the branch itself.
        let asked = format!("pulls?state=all&sort=recentupdate&head={}&{MOST}", part(branch));
        let said = self.ask(&self.at(&asked)).await?;
        // One from elsewhere may have a branch of the same name.
        let own = |it: &&Value| it["head"]["repo"]["full_name"] == it["base"]["repo"]["full_name"];
        let mut all: Vec<_> = list(&said).iter().filter(own).filter_map(|it| self.read_pull(it)).collect();
        all.retain(|it| it.branch == branch);
        all.sort_by_key(|it| !matches!(it.state, PullState::Open | PullState::Draft));
        let Some(mut pull) = all.into_iter().next() else { return Ok(None) };
        let reviews = self.one(pull.number, &format!("/reviews?{MOST}"));
        let (checks, reviews) = tokio::join!(self.checks(&pull.head), self.ask(&reviews));
        pull.checks = counted(&checks.unwrap_or_default());
        pull.review = reviews.ok().and_then(|it| reviewed(&it)).or(pull.review);
        Ok(Some(pull))
    }

    pub(super) async fn me(&self) -> String {
        me(&self.host, async { text(&self.ask("user").await.unwrap_or_default()["login"]) }).await
    }

    /// How the checks of each went would take a request for each, so the list says nothing about them.
    pub async fn pulls(&self, query: &PullQuery, most: usize) -> Result<(Vec<Pull>, bool), Failure> {
        let me = self.me().await;
        let words = query.words.trim();
        let (mut found, mut more) = (Vec::new(), false);
        for page in 1.. {
            let said = self.some_pulls(query, words, page).await?;
            more = said.len() >= PAGE;
            let read = said.iter().filter_map(|it| self.listed(it, &me)).filter(|it| fits(it, query));
            found.extend(read);
            if !more || found.len() > most || page >= PAGES {
                break;
            }
        }
        more |= found.len() > most;
        found.truncate(most);
        found.sort_by_key(|it| std::cmp::Reverse(it.updated));
        Ok((found, more))
    }

    /// Only the issues can be looked through for words, and those do not tell all of a pull request.
    async fn some_pulls(&self, query: &PullQuery, words: &str, page: usize) -> Result<Vec<Value>, Failure> {
        let state = match query.which {
            None => "all",
            Some(PullWhich::Open) => "open",
            Some(PullWhich::Ended | PullWhich::Merged | PullWhich::Closed) => "closed",
        };
        if words.is_empty() {
            let path = format!("pulls?state={state}&sort=recentupdate&{MOST}&page={page}");
            return Ok(list(&self.ask(&self.at(&path)).await?).to_vec());
        }
        let wanted = query_of(&[("type", "pulls"), ("state", state), ("q", words)]);
        let said = self.ask(&self.at(&format!("issues?{wanted}&{MOST}&page={page}"))).await?;
        let mut asked = JoinSet::new();
        for number in list(&said).iter().filter_map(|it| it["number"].as_u64()) {
            let (it, path) = (self.clone(), self.one(number, ""));
            asked.spawn(async move { it.ask(&path).await });
        }
        Ok(asked.join_all().await.into_iter().flatten().collect())
    }

    /// With what only a list says.
    fn listed(&self, said: &Value, me: &str) -> Option<Pull> {
        let mut pull = self.read_pull(said)?;
        pull.created = instant(&said["created_at"]).unwrap_or_default();
        pull.labels = list(&said["labels"]).iter().filter_map(|it| label(it, "name")).collect();
        pull.mine = !me.is_empty() && pull.author == me;
        pull.asked = !me.is_empty() && each(&said["requested_reviewers"], "login").iter().any(|it| it == me);
        pull.private = said["base"]["repo"]["private"] == true;
        Some(pull)
    }

    fn read_pull(&self, said: &Value) -> Option<Pull> {
        let title = text(&said["title"]);
        let draft = said["draft"].as_bool().unwrap_or_else(|| finished(&title, &DRAFT) != title.trim());
        let state = match (said["merged"] == true, said["state"].as_str()?, draft) {
            (true, ..) => PullState::Merged,
            (_, "closed", _) => PullState::Closed,
            (_, _, true) => PullState::Draft,
            _ => PullState::Open,
        };
        let head = &said["head"];
        // Once the branch is gone, only the label has its name.
        let gone = head["ref"].as_str()?.starts_with("refs/pull/") && head["repo"].is_object();
        Some(Pull {
            number: said["number"].as_u64()?,
            title,
            url: self.address(&said["html_url"])?,
            state,
            checks: Checks::default(),
            ended: instant(&said["merged_at"]).or_else(|| instant(&said["closed_at"])),
            base: text(&said["base"]["ref"]),
            head: text(&head["sha"]),
            // It says only that something stops the merge, not what.
            conflicts: false,
            branch: text(&head[if gone { "label" } else { "ref" }]),
            author: text(&said["user"]["login"]),
            updated: instant(&said["updated_at"]).unwrap_or_default(),
            added: said["additions"].as_u64().unwrap_or_default(),
            removed: said["deletions"].as_u64().unwrap_or_default(),
            review: (!each(&said["requested_reviewers"], "login").is_empty()).then_some(Reviewed::Needed),
            ..Pull::default()
        })
    }

    async fn checks(&self, head: &str) -> Result<Vec<Check>, Failure> {
        let said = self.ask(&self.at(&format!("commits/{}/status?{MOST}", part(head)))).await?;
        let check = |it: &Value| {
            let state = match it["status"].as_str()? {
                "success" | "skipped" | "warning" => CheckState::Passed,
                "failure" | "error" => CheckState::Failed,
                _ => CheckState::Pending,
            };
            let exact = (it["status"] == "skipped").then_some(CheckEnd::Skipped);
            Some(Check { name: text(&it["context"]), state, url: self.address(&it["target_url"]), exact })
        };
        let mut checks: Vec<_> = list(&said["statuses"]).iter().filter_map(check).collect();
        checks.sort_by_key(|it| it.state);
        Ok(checks)
    }

    pub async fn pull_detail(&self, number: u64) -> Result<PullDetail, Failure> {
        let paths = [
            self.one(number, ""),
            self.issue_at(number, "/comments"),
            self.one(number, &format!("/reviews?{MOST}")),
            self.at(""),
            self.one(number, &format!("/commits?{MOST}")),
        ];
        let (said, comments, reviews, settings, commits) = tokio::join!(
            self.ask(&paths[0]),
            self.ask(&paths[1]),
            self.ask(&paths[2]),
            self.ask(&paths[3]),
            self.ask(&paths[4])
        );
        let said = said?;
        let open = said["state"] == "open";
        let reviews = reviews.unwrap_or_default();
        let head = text(&said["head"]["sha"]);
        let (checks, on_lines, scheduled) =
            tokio::join!(self.checks(&head), self.on_lines(number, &reviews), async {
                open && self.scheduled(number).await
            });
        let me = self.me().await;
        let mut detail = PullDetail {
            pull: self.listed(&said, &me).map(Box::new),
            body: long(&said["body"]),
            reviewers: each(&said["requested_reviewers"], "login"),
            assignees: each(&said["assignees"], "login"),
            labels: each(&said["labels"], "name"),
            milestone: said["milestone"]["title"].as_str().map(str::to_owned),
            checks: checks.unwrap_or_default(),
            files: said["changed_files"].as_u64().unwrap_or_default(),
            commits: commits.map(|it| list(&it).iter().filter_map(commit).collect()).unwrap_or_default(),
            can: self.can(&said, settings.as_ref().ok(), &me).await,
            me: me.clone(),
            ..PullDetail::default()
        };
        detail.remarks = list(&comments.unwrap_or_default()).iter().filter_map(remark).collect();
        for it in &mut detail.remarks {
            it.can_edit = !me.is_empty() && it.author == me;
        }
        detail.remarks.extend(list(&reviews).iter().filter_map(review));
        // They cannot be answered or settled from here, so they are no discussions.
        detail.remarks.extend(on_lines);
        detail.remarks.sort_by_key(|it| it.at);
        if let Some(pull) = &mut detail.pull {
            pull.checks = counted(&detail.checks);
            pull.review = reviewed(&reviews).or(pull.review);
        }
        detail.merge = settings.ok().map(|it| Box::new(merge_box(&said, &it, &detail.checks, scheduled)));
        Ok(detail)
    }

    async fn on_lines(&self, number: u64, reviews: &Value) -> Vec<Remark> {
        let mut asked = JoinSet::new();
        let with = |it: &&Value| it["comments_count"].as_u64().unwrap_or(0) > 0 && it["state"] != "PENDING";
        for id in list(reviews).iter().filter(with).filter_map(|it| it["id"].as_u64()).take(REVIEWS) {
            let (it, path) = (self.clone(), self.one(number, &format!("/reviews/{id}/comments")));
            asked.spawn(async move { it.ask(&path).await });
        }
        let mut remarks = Vec::new();
        for said in asked.join_all().await.into_iter().flatten() {
            remarks.extend(list(&said).iter().filter_map(|it| {
                let line = ["position", "original_position"].into_iter().filter_map(|name| it[name].as_u64());
                let line = line.into_iter().find(|it| *it > 0)?;
                let on = Some((text(&it["path"]), u32::try_from(line).ok()?));
                // It is changed in another way than one on the whole, which has its number elsewhere.
                Some(Remark { on, id: String::new(), ..remark(it)? })
            }));
        }
        remarks
    }

    /// Whether it waits for its checks to be merged, which only the list of what happened to it tells.
    async fn scheduled(&self, number: u64) -> bool {
        let mut waits = false;
        for page in 1..=PAGES {
            let path = self.issue_at(number, &format!("/timeline?{MOST}&page={page}"));
            let Ok(said) = self.ask(&path).await else { return false };
            for it in list(&said) {
                match it["type"].as_str() {
                    Some("pull_scheduled_merge") => waits = true,
                    Some("pull_cancel_scheduled_merge") => waits = false,
                    _ => {}
                }
            }
            if list(&said).is_empty() {
                break;
            }
        }
        waits
    }

    pub async fn diff(&self, number: u64) -> Result<Changes, Failure> {
        Ok(patch::bounded(self.say("GET", &self.one(number, ".diff"), None).await?))
    }

    pub async fn commit_diff(&self, commit: &str) -> Result<Changes, Failure> {
        let path = self.at(&format!("git/commits/{}.diff", part(commit)));
        Ok(patch::bounded(self.say("GET", &path, None).await?))
    }

    async fn can(&self, said: &Value, settings: Option<&Value>, me: &str) -> PullCan {
        let writes = settings.is_some_and(|it| it["permissions"]["push"] == true);
        let may = writes || !me.is_empty() && said["user"]["login"] == me;
        let (open, merged) = (said["state"] == "open", said["merged"] == true);
        let own = said["head"]["repo"]["full_name"] == said["base"]["repo"]["full_name"];
        let branch = in_path(&text(&said["head"]["ref"]));
        PullCan {
            comment: said["is_locked"] != true || writes,
            edit: may,
            close: may && open,
            reopen: may && !open && !merged,
            draft: may && open && said["draft"] != true,
            rerun: false,
            delete_branch: writes
                && !open
                && own
                && self.ask(&self.at(&format!("branches/{branch}"))).await.is_ok(),
            commits: true,
            ..PullCan::default()
        }
    }

    pub async fn act_on_pull(&self, number: u64, act: &PullAct) -> Result<(), Failure> {
        let path = self.one(number, "");
        let asked = match act {
            PullAct::Close { .. } => json!({ "state": "closed" }),
            PullAct::Reopen { .. } => json!({ "state": "open" }),
            PullAct::Draft => {
                let title = text(&self.ask(&path).await?["title"]);
                json!({ "title": format!("WIP: {}", finished(&title, &DRAFT)) })
            }
            PullAct::Rename { title } => json!({ "title": title.trim() }),
            PullAct::Describe { body } => json!({ "body": body }),
            PullAct::Reword { remark, body } => {
                let comment = self.at(&format!("issues/comments/{}", part(remark)));
                return self.send("PATCH", &comment, &json!({ "body": body })).await.map(drop);
            }
            PullAct::DeleteBranch => {
                let branch = in_path(&text(&self.ask(&path).await?["head"]["ref"]));
                return self.say("DELETE", &self.at(&format!("branches/{branch}")), None).await.map(drop);
            }
            PullAct::Comment { .. }
            | PullAct::Ready
            | PullAct::React { .. }
            | PullAct::Rerun { .. }
            | PullAct::Revert
            | PullAct::AllowRuns
            | PullAct::Seen { .. }
            | PullAct::Maintainers { .. } => {
                return Err(Reason::NotOffered.into());
            }
        };
        self.send("PATCH", &path, &asked).await.map(drop)
    }

    pub async fn open(
        &self,
        branch: &str,
        onto: &str,
        title: &str,
        body: &str,
        draft: bool,
    ) -> Result<(), Failure> {
        let title = if draft { format!("WIP: {title}") } else { title.to_owned() };
        let asked = json!({ "head": branch, "base": onto, "title": title, "body": body });
        self.send("POST", &self.at("pulls"), &asked).await.map(drop)
    }

    /// Whether it is a draft is only in its title.
    pub async fn ready(&self, number: u64) -> Result<(), Failure> {
        let said = self.ask(&self.one(number, "")).await?;
        let title = said["title"].as_str().unwrap_or_default();
        let title = json!({ "title": finished(title, &DRAFT) });
        self.send("PATCH", &self.one(number, ""), &title).await.map(drop)
    }

    pub async fn merge(&self, number: u64, head: &str, act: MergeAct, strip: bool) -> Result<(), Failure> {
        let path = self.one(number, "/merge");
        let (how, delete, later) = match act {
            MergeAct::StopAuto => return self.say("DELETE", &path, None).await.map(drop),
            MergeAct::Update => {
                return self.say("POST", &self.one(number, "/update?style=merge"), None).await.map(drop);
            }
            MergeAct::UpdateByRebase => {
                return self.say("POST", &self.one(number, "/update?style=rebase"), None).await.map(drop);
            }
            MergeAct::Merge { how, delete } => (how, delete, false),
            MergeAct::Auto(how) => (how, false, true),
        };
        let way = match how {
            Merging::Squash => "squash",
            Merging::Merge => "merge",
            Merging::Rebase => "rebase",
        };
        let mut asked = json!({ "Do": way, "head_commit_id": head, "delete_branch_after_merge": delete });
        if later {
            asked["merge_when_checks_succeed"] = true.into();
        }
        if strip && how == Merging::Squash {
            // Otherwise it lists everybody who wrote one of its commits, agents too.
            let title = text(&self.ask(&self.one(number, "")).await?["title"]);
            asked["MergeTitleField"] = format!("{title} (#{number})").into();
        }
        let done = self.send("POST", &path, &asked).await.map(drop);
        // It is merged first. A branch that stays is no reason to say otherwise.
        if delete
            && done.is_err()
            && self.ask(&self.one(number, "")).await.is_ok_and(|it| it["merged"] == true)
        {
            return Ok(());
        }
        done
    }

    /// Those of an organization count for all its projects.
    pub(super) async fn labels(&self) -> Result<Vec<Value>, Failure> {
        let owner = part(self.project.split('/').next().unwrap_or_default());
        let (own, shared) = (self.at(&format!("labels?{MOST}")), format!("orgs/{owner}/labels?{MOST}"));
        let (own, shared) = tokio::join!(self.ask(&own), self.ask(&shared));
        let (own, shared) = (own?, shared.unwrap_or_default());
        Ok(list(&own).iter().chain(list(&shared)).cloned().collect())
    }

    pub async fn options(&self) -> Result<PullOptions, Failure> {
        let (people, milestones) = (self.at("assignees"), self.at(&format!("milestones?state=open&{MOST}")));
        let (people, labels, milestones) =
            tokio::join!(self.ask(&people), self.labels(), self.ask(&milestones));
        let tags: Vec<_> = labels.unwrap_or_default().iter().filter_map(|it| label(it, "name")).collect();
        Ok(PullOptions {
            people: each(&people?, "login"),
            labels: tags.iter().map(|it| it.name.clone()).collect(),
            milestones: milestones.map(|it| each(&it, "title")).unwrap_or_default(),
            tags,
        })
    }

    pub async fn edit(&self, number: u64, change: &PullEdit) -> Result<(), Failure> {
        let name = change.name.trim();
        if name.is_empty() && (change.on || change.facet != PullFacet::Milestone) {
            return Err(Reason::Unknown.into());
        }
        let issue = self.issue_at(number, "");
        // The names there are now, with or without this one.
        let others = |now: Vec<String>| {
            let others = now.into_iter().filter(|it| it != name);
            others.chain(change.on.then(|| name.to_owned())).collect::<Vec<_>>()
        };
        match change.facet {
            PullFacet::Reviewers => {
                let method = if change.on { "POST" } else { "DELETE" };
                let asked = json!({ "reviewers": [name] });
                self.send(method, &self.one(number, "/requested_reviewers"), &asked).await
            }
            PullFacet::Assignees => {
                let now = each(&self.ask(&issue).await?["assignees"], "login");
                self.send("PATCH", &issue, &json!({ "assignees": others(now) })).await
            }
            PullFacet::Labels => {
                let known = self.labels().await?;
                // Those that are there, by their numbers, since one may not be in the list.
                let now = self.ask(&issue).await?;
                let now = list(&now["labels"]).iter().filter(|it| it["name"] != name);
                let mut ids: Vec<u64> = now.filter_map(|it| it["id"].as_u64()).collect();
                if change.on {
                    let found = known.iter().find(|it| it["name"] == name);
                    ids.push(found.and_then(|it| it["id"].as_u64()).ok_or(Reason::Unknown)?);
                }
                self.send("PUT", &self.issue_at(number, "/labels"), &json!({ "labels": ids })).await
            }
            PullFacet::Milestone => {
                let id = if change.on {
                    let known = self.ask(&self.at(&format!("milestones?state=open&{MOST}"))).await?;
                    let found = list(&known).iter().find(|it| it["title"] == name);
                    found.and_then(|it| it["id"].as_u64()).ok_or(Reason::Unknown)?
                } else {
                    0
                };
                self.send("PATCH", &issue, &json!({ "milestone": id })).await
            }
        }
        .map(drop)
    }

    /// There are none, see `pull_detail`.
    pub async fn discuss(&self, _: &str, _: &Discussing) -> Result<(), Failure> {
        Err(Reason::NotOffered.into())
    }

    pub async fn comment(&self, number: u64, body: &str) -> Result<(), Failure> {
        let path = self.at(&format!("issues/{number}/comments"));
        self.send("POST", &path, &json!({ "body": body })).await.map(drop)
    }

    pub async fn review(
        &self,
        number: u64,
        head: &str,
        verdict: Verdict,
        body: &str,
        remarks: &[LineRemark],
    ) -> Result<(), Failure> {
        if self.ask(&self.one(number, "")).await?["head"]["sha"] != head {
            return Err(Reason::PullMoved.into());
        }
        let event = match verdict {
            Verdict::Comment => "COMMENT",
            Verdict::Approve => "APPROVED",
            Verdict::RequestChanges => "REQUEST_CHANGES",
        };
        let comment = |it: &LineRemark| {
            let (old, new) = if it.removed { (it.to, 0) } else { (0, it.to) };
            json!({ "path": it.path, "body": spoken(it), "old_position": old, "new_position": new })
        };
        let comments: Vec<_> = remarks.iter().map(comment).collect();
        let asked = json!({ "event": event, "body": body, "commit_id": head, "comments": comments });
        self.send("POST", &self.one(number, "/reviews"), &asked).await.map(drop)
    }

    pub async fn guard(&self, branch: &str) -> Option<Guard> {
        let said = self.ask(&self.at(&format!("branches/{}", in_path(branch)))).await.ok()?;
        (said["protected"] == true).then(|| Guard { pulls_only: said["user_can_push"] == false })
    }

    /// The address names the job by its place in the run, and the run by its number in the project.
    pub async fn log(&self, url: &str) -> Result<String, Failure> {
        let missing = || Failure::from(Reason::NoLog);
        let (run, job) = job_at(url, &self.project).ok_or_else(missing)?;
        let runs = self.ask(&self.at(&format!("actions/runs?run_number={run}&{MOST}"))).await?;
        let numbered = |it: &&Value| ["index_in_repo", "run_number"].iter().any(|name| it[*name] == run);
        let found = list(&runs["workflow_runs"]).iter().find(numbered).and_then(|it| it["id"].as_u64());
        let jobs = self.jobs(found.ok_or_else(missing)?).await?;
        let job = list(&jobs).get(job).and_then(|it| it["id"].as_u64()).ok_or_else(missing)?;
        let said = self.say("GET", &self.at(&format!("actions/jobs/{job}/logs")), None).await?;
        Ok(log(&said.lines().map(untimed).collect::<Vec<_>>().join("\n")))
    }
}

/// The slashes of a branch stay in its address.
fn in_path(branch: &str) -> String {
    branch.split('/').map(part).collect::<Vec<_>>().join("/")
}

fn commit(said: &Value) -> Option<PullCommit> {
    let (commit, lines) = (&said["commit"], &said["stats"]);
    let author = said["author"]["login"].as_str().or(commit["author"]["name"].as_str());
    Some(PullCommit {
        id: said["sha"].as_str()?.to_owned(),
        title: text(&commit["message"]).lines().next().unwrap_or_default().to_owned(),
        author: author.unwrap_or_default().to_owned(),
        at: instant(&commit["committer"]["date"]).or_else(|| instant(&said["created"])).unwrap_or_default(),
        added: lines["additions"].as_u64().unwrap_or_default(),
        removed: lines["deletions"].as_u64().unwrap_or_default(),
    })
}

fn counted(checks: &[Check]) -> Checks {
    let of = |state| checks.iter().filter(|it| it.state == state).count().try_into().unwrap_or(u32::MAX);
    Checks {
        passed: of(CheckState::Passed),
        failed: of(CheckState::Failed),
        pending: of(CheckState::Pending),
    }
}

/// What the server could not look for itself, as far as somebody has to do with it.
fn fits(pull: &Pull, query: &PullQuery) -> bool {
    let state = match query.which {
        Some(PullWhich::Merged) => pull.state == PullState::Merged,
        Some(PullWhich::Closed) => pull.state == PullState::Closed,
        _ => true,
    };
    let role = match query.role {
        Some(PullRole::Author) => pull.mine,
        Some(PullRole::Reviewer) => pull.asked,
        None => true,
    };
    state && role
}

/// What makes a draft of a title, unless somebody set the server up in another way.
const DRAFT: [&str; 2] = ["WIP:", "[WIP]"];

fn review(said: &Value) -> Option<Remark> {
    let verdict = match said["state"].as_str()? {
        "APPROVED" => Some(Reviewed::Approved),
        "REQUEST_CHANGES" => Some(Reviewed::Refused),
        "COMMENT" => None,
        // Not sent yet, or only asked for.
        _ => return None,
    };
    let body = long(&said["body"]);
    let dismissed = said["dismissed"] == true && verdict.is_some();
    (verdict.is_some() || !body.trim().is_empty()).then(|| Remark {
        author: text(&said["user"]["login"]),
        at: instant(&said["submitted_at"]).unwrap_or_default(),
        body,
        review: verdict.filter(|_| !dismissed),
        dismissed,
        reviews: true,
        ..Remark::default()
    })
}

/// What everybody said last, where refusing counts more.
fn reviewed(reviews: &Value) -> Option<Reviewed> {
    let mut last: Vec<(&str, Reviewed)> = Vec::new();
    for it in list(reviews).iter().filter(|it| it["dismissed"] != true) {
        let verdict = match it["state"].as_str() {
            Some("APPROVED") => Reviewed::Approved,
            Some("REQUEST_CHANGES") => Reviewed::Refused,
            _ => continue,
        };
        let who = it["user"]["login"].as_str().unwrap_or_default();
        last.retain(|it| it.0 != who);
        last.push((who, verdict));
    }
    let refused = last.iter().find(|it| it.1 == Reviewed::Refused);
    refused.or(last.first()).map(|it| it.1)
}

fn merge_box(said: &Value, settings: &Value, checks: &[Check], scheduled: bool) -> MergeBox {
    let ways = [
        (Merging::Merge, "allow_merge_commits", "merge"),
        (Merging::Squash, "allow_squash_merge", "squash"),
        (Merging::Rebase, "allow_rebase", "rebase"),
    ];
    let mut ways: Vec<_> = ways.into_iter().filter(|it| settings[it.1] != false).collect();
    ways.sort_by_key(|it| settings["default_merge_style"] != it.2);
    let ways: Vec<_> = ways.into_iter().map(|it| it.0).collect();
    let waits = checks.iter().any(|it| it.state != CheckState::Passed);
    let state = match (said["draft"] == true, said["mergeable"] == true) {
        (true, _) => MergeState::Draft,
        (_, true) if waits => MergeState::Unstable,
        (_, true) => MergeState::Clean,
        // Conflicts, or it still looks for them.
        _ => MergeState::Unknown,
    };
    let may = settings["permissions"]["push"] == true;
    let can_update = may && said["merge_base"].is_string() && said["merge_base"] != said["base"]["sha"];
    MergeBox {
        state,
        // It does not say how it will be merged.
        auto: scheduled.then(|| ways.first().copied()).flatten(),
        can_auto: may && !scheduled && waits,
        can_update,
        behind: None,
        can_rebase: can_update && settings["allow_rebase_update"] == true,
        queued: false,
        dropped: None,
        deletes_branch: settings["default_delete_branch_after_merge"] == true,
        foreign: said["head"]["repo"]["full_name"] != said["base"]["repo"]["full_name"],
        ways,
    }
}

/// The line of a log without the time in front of it.
fn untimed(line: &str) -> &str {
    let timed = |it: &(&str, &str)| instant(&it.0.into()).is_some();
    line.split_once(' ').filter(timed).map_or(line, |it| it.1)
}

fn job_at(url: &str, project: &str) -> Option<(u64, usize)> {
    let rest = url.split_once("://")?.1.split_once(&format!("/{project}/actions/runs/"))?.1;
    let mut parts = rest.split(['/', '?', '#']);
    let run = parts.next()?.parse().ok()?;
    let job = (parts.next() == Some("jobs")).then(|| parts.next())??;
    Some((run, job.parse().ok()?))
}
