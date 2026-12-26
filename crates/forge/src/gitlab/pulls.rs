//! Merge requests, which are called pull requests here.

use crucible_proto::{
    Changes, Check, CheckEnd, CheckState, Checks, Discussing, Discussion, Failure, Guard, LineRemark,
    MergeAct, MergeBox, MergeState, Merging, Pull, PullAct, PullCan, PullCommit, PullDetail, PullEdit,
    PullFacet, PullOptions, PullQuery, PullRole, PullState, PullWhich, Reason, Remark, Reviewed, Time,
    Verdict, is_me,
};
use serde_json::{Value, json};

use super::{ALL, GitLab};
use crate::me::me;
use crate::patch::{self, File};
use crate::read::{each, finished, instant, label, list, log, long, part, query as query_of, spoken, text};
use crucible_git::without_credits;

/// How many GitLab gives at once, as [`ALL`] says it.
const PAGE: usize = 100;

/// What a list shows of each. Old versions know neither the counts of a pipeline nor the lines of all at once, so
/// those are asked for apart.
const FIELDS: &str = "iid title webUrl state draft mergedAt updatedAt sourceBranch targetBranch diffHeadSha conflicts \
    author { username } approved approvedBy(first: 1) { nodes { username } } \
    reviewers(first: 20) { nodes { username mergeRequestInteraction { reviewState } } } headPipeline { status }";

const LINES: &str = "query($path: ID!, $numbers: [String!]) { project(fullPath: $path) { \
    mergeRequests(iids: $numbers, first: 100) { nodes { iid diffStatsSummary { additions deletions } } } } }";

/// What it would write for a merge.
const WORDS: &str = "query($path: ID!, $number: String!) { project(fullPath: $path) { mergeRequest(iid: $number) { \
    title defaultMergeCommitMessage defaultSquashCommitMessage } } }";
const JOBS: &str = "query($path: ID!, $number: String!) { project(fullPath: $path) { mergeRequest(iid: $number) { \
    headPipeline { passed: jobs(retried: false, statuses: [SUCCESS, SKIPPED, MANUAL]) { count } \
    failed: jobs(retried: false, statuses: [FAILED, CANCELED]) { count } all: jobs(retried: false) { count } } } } }";

impl GitLab {
    pub async fn pull(&self, branch: &str) -> Result<Option<Pull>, Failure> {
        let asked = format!(
            "query($path: ID!, $branch: String!) {{ project(fullPath: $path) {{ \
             mergeRequests(sourceBranches: [$branch], sort: UPDATED_DESC, first: 20) {{ nodes {{ {FIELDS} \
             sourceProjectId targetProjectId }} }} }} }}"
        );
        let said = self.query(&asked, json!({ "branch": branch })).await?;
        let all = list(&said["mergeRequests"]["nodes"]).iter();
        // One from elsewhere may have a branch of the same name.
        let all = all.filter(|it| it["sourceProjectId"] == it["targetProjectId"]);
        let mut all: Vec<Pull> = all.filter_map(pull).collect();
        all.sort_by_key(|it| !matches!(it.state, PullState::Open | PullState::Draft));
        let Some(mut pull) = all.into_iter().next() else { return Ok(None) };
        // Without them its pipeline counts as one check.
        let number = json!({ "number": pull.number.to_string() });
        if pull.checks != Checks::default()
            && let Ok(said) = self.query(JOBS, number).await
        {
            pull.checks = counted(&said["mergeRequest"]["headPipeline"]).unwrap_or(pull.checks);
        }
        self.count_lines(std::slice::from_mut(&mut pull)).await;
        Ok(Some(pull))
    }

    pub async fn pulls(&self, query: &PullQuery, most: usize) -> Result<(Vec<Pull>, bool), Failure> {
        let me = self.me().await;
        // It would list those of everybody.
        if me.is_empty() && (query.role.is_some() || query.traits.author.as_deref().is_some_and(is_me)) {
            return Err(Reason::NotOffered.into());
        }
        let states: &[&str] = match query.which {
            None => &["all"],
            Some(PullWhich::Open) => &["opened"],
            Some(PullWhich::Merged) => &["merged"],
            Some(PullWhich::Closed) => &["closed"],
            Some(PullWhich::Ended) => &["merged", "closed"],
        };
        // One more tells whether there are more.
        let (wanted, mut found) = (wanted(query, &me), Vec::new());
        for state in states {
            found.extend(self.numbers(&format!("state={state}&{wanted}"), most + 1).await?);
        }
        found.sort_by_key(|it| std::cmp::Reverse(it.1));
        let more = found.len() > most;
        found.truncate(most);
        let mut all = Vec::new();
        for some in found.chunks(PAGE) {
            all.extend(self.listed(some, &me).await?);
        }
        all.sort_by_key(|it| std::cmp::Reverse(it.updated));
        Ok((all, more))
    }

    /// The numbers of those that fit, and when they were updated. Only here GitLab looks for words in every version.
    async fn numbers(&self, wanted: &str, most: usize) -> Result<Vec<(String, Time)>, Failure> {
        let mut found = Vec::new();
        for page in 1.. {
            let path = format!("merge_requests?{wanted}&order_by=updated_at&{ALL}&page={page}");
            let said = self.ask(&self.at(&path)).await?;
            let some = list(&said);
            let number = |it: &Value| {
                Some((it["iid"].as_u64()?.to_string(), instant(&it["updated_at"]).unwrap_or_default()))
            };
            found.extend(some.iter().filter_map(number));
            if some.len() < PAGE || found.len() >= most {
                break;
            }
        }
        found.truncate(most);
        Ok(found)
    }

    async fn listed(&self, some: &[(String, Time)], me: &str) -> Result<Vec<Pull>, Failure> {
        let asked = format!(
            "query($path: ID!, $numbers: [String!]) {{ project(fullPath: $path) {{ visibility \
             mergeRequests(iids: $numbers, first: {PAGE}) {{ nodes {{ {FIELDS} createdAt \
             labels(first: 20) {{ nodes {{ title color description }} }} }} }} }} }}"
        );
        let numbers: Vec<&str> = some.iter().map(|it| it.0.as_str()).collect();
        let said = self.query(&asked, json!({ "numbers": numbers })).await?;
        let private = said["visibility"].as_str().is_some_and(|it| it != "public");
        let read = |it: &Value| {
            let mut pull = pull(it)?;
            pull.created = instant(&it["createdAt"]).unwrap_or_default();
            pull.labels = list(&it["labels"]["nodes"]).iter().filter_map(|it| label(it, "title")).collect();
            pull.mine = !me.is_empty() && pull.author == me;
            pull.asked = list(&it["reviewers"]["nodes"]).iter().any(|it| waits_for(it, me));
            pull.private = private;
            Some(pull)
        };
        let mut all: Vec<Pull> = list(&said["mergeRequests"]["nodes"]).iter().filter_map(read).collect();
        self.count_lines(&mut all).await;
        Ok(all)
    }

    pub(super) async fn me(&self) -> String {
        me(&self.host, async { text(&self.ask("user").await.unwrap_or_default()["username"]) }).await
    }

    /// Worth knowing, but not worth failing for.
    async fn count_lines(&self, pulls: &mut [Pull]) {
        let numbers: Vec<String> = pulls.iter().map(|it| it.number.to_string()).collect();
        if numbers.is_empty() {
            return;
        }
        let Ok(said) = self.query(LINES, json!({ "numbers": numbers })).await else { return };
        for it in list(&said["mergeRequests"]["nodes"]) {
            let number = it["iid"].as_str().and_then(|it| it.parse().ok());
            if let Some(pull) = pulls.iter_mut().find(|it| number == Some(it.number)) {
                let lines = &it["diffStatsSummary"];
                pull.added = lines["additions"].as_u64().unwrap_or_default();
                pull.removed = lines["deletions"].as_u64().unwrap_or_default();
            }
        }
    }

    fn one(&self, number: u64, rest: &str) -> String {
        self.at(&format!("merge_requests/{number}{rest}"))
    }

    pub async fn pull_detail(&self, number: u64) -> Result<PullDetail, Failure> {
        let paths = ["", "/discussions?per_page=100", "/approvals", "/commits?per_page=100"];
        let settings = self.at("");
        let paths = paths.map(|it| self.one(number, it));
        let me = self.me().await;
        let one = [(number.to_string(), 0)];
        let (said, talks, approvals, commits, settings, listed) = tokio::join!(
            self.ask(&paths[0]),
            self.ask(&paths[1]),
            self.ask(&paths[2]),
            self.ask(&paths[3]),
            self.ask(&settings),
            self.listed(&one, &me)
        );
        let said = said?;
        let mut detail = detail(&said);
        // Without the rest it still says something.
        detail.pull = listed.ok().and_then(|it| it.into_iter().next()).map(Box::new);
        let talks = talks.unwrap_or_default();
        detail.discussions = discussions(number, &talks);
        detail.remarks = remarks(&talks);
        detail.remarks.extend(detail.discussions.iter().flat_map(|it| it.remarks.iter().cloned()));
        detail.remarks.extend(approved(&approvals.unwrap_or_default()));
        detail.remarks.sort_by_key(|it| it.at);
        detail.commits =
            commits.map(|it| list(&it).iter().rev().filter_map(commit).collect()).unwrap_or_default();
        let settings = settings.ok();
        detail.can = self.can(&said, settings.as_ref(), &me).await;
        detail.me.clone_from(&me);
        if let Some(url) = address(&said["web_url"]) {
            let remarks = detail.remarks.iter_mut();
            for it in remarks.chain(detail.discussions.iter_mut().flat_map(|it| &mut it.remarks)) {
                it.can_edit = !it.id.is_empty() && !me.is_empty() && it.author == me;
                it.url = (!it.id.is_empty()).then(|| format!("{url}#note_{}", it.id));
            }
        }
        detail.merge = settings.map(|it| Box::new(merge_box(&said, &it)));
        let pipeline = &said["head_pipeline"];
        if let Some(id) = pipeline["id"].as_u64() {
            // The one of a fork ran in the fork.
            let project = pipeline["project_id"].as_u64();
            let project = project.map_or_else(|| self.at(""), |it| format!("projects/{it}"));
            detail.checks = match self.ask(&format!("{project}/pipelines/{id}/jobs?{ALL}")).await {
                Ok(jobs) => list(&jobs).iter().filter_map(job).collect(),
                Err(_) => vec![Check {
                    name: "Pipeline".into(),
                    state: outcome(&text(&pipeline["status"])),
                    url: address(&pipeline["web_url"]),
                    exact: None,
                }],
            };
            detail.checks.sort_by_key(|it| it.state);
        }
        Ok(detail)
    }

    pub async fn diff(&self, number: u64) -> Result<Changes, Failure> {
        Ok(patch::bounded(self.patch(number).await?))
    }

    async fn patch(&self, number: u64) -> Result<String, Failure> {
        // Since GitLab 16.4. Before that each file is told apart.
        if let Ok(patch) = self.say("GET", &self.one(number, "/raw_diffs"), None).await {
            return Ok(patch);
        }
        let said = self.ask(&self.one(number, "/changes?access_raw_diffs=true")).await?;
        Ok(joined(&said["changes"]))
    }

    pub async fn commit_diff(&self, commit: &str) -> Result<Changes, Failure> {
        let path = self.at(&format!("repository/commits/{}/diff?{ALL}", part(commit)));
        Ok(patch::bounded(joined(&self.ask(&path).await?)))
    }

    async fn can(&self, said: &Value, settings: Option<&Value>, me: &str) -> PullCan {
        // From here on somebody may push.
        const DEVELOPER: u64 = 30;
        let access = ["project_access", "group_access"].into_iter().filter_map(|it| {
            settings.and_then(|settings| settings["permissions"][it]["access_level"].as_u64())
        });
        let writes = access.max().is_some_and(|it| it >= DEVELOPER);
        let may = writes || !me.is_empty() && said["author"]["username"] == me;
        let (open, closed) = (said["state"] == "opened", said["state"] == "closed");
        let own = said["source_project_id"] == said["target_project_id"];
        let branch = self.at(&format!("repository/branches/{}", part(&text(&said["source_branch"]))));
        PullCan {
            comment: true,
            edit: may,
            close: may && open,
            reopen: may && closed,
            draft: may && open && said["draft"] != true,
            rerun: writes,
            delete_branch: writes && !open && own && self.ask(&branch).await.is_ok(),
            commits: true,
            ..PullCan::default()
        }
    }

    pub async fn act_on_pull(&self, number: u64, act: &PullAct) -> Result<(), Failure> {
        let path = self.one(number, "");
        let asked = match act {
            PullAct::Close { .. } => json!({ "state_event": "close" }),
            PullAct::Reopen { .. } => json!({ "state_event": "reopen" }),
            PullAct::Draft => {
                let title = text(&self.ask(&path).await?["title"]);
                json!({ "title": format!("Draft: {}", finished(&title, &DRAFT)) })
            }
            PullAct::Rename { title } => json!({ "title": title.trim() }),
            PullAct::Describe { body } => json!({ "description": body }),
            PullAct::Reword { remark, body } => {
                let note = self.one(number, &format!("/notes/{}", part(remark)));
                return self.send("PUT", &note, &json!({ "body": body })).await.map(drop);
            }
            PullAct::Rerun { url } => {
                let (project, job) = job_at(url, &self.host).ok_or(Reason::Unknown)?;
                let path = format!("projects/{}/jobs/{job}/retry", part(project));
                return self.say("POST", &path, None).await.map(drop);
            }
            PullAct::DeleteBranch => {
                let branch = text(&self.ask(&path).await?["source_branch"]);
                let path = self.at(&format!("repository/branches/{}", part(&branch)));
                return self.say("DELETE", &path, None).await.map(drop);
            }
            PullAct::Comment { .. }
            | PullAct::Ready
            | PullAct::React { .. }
            | PullAct::Revert
            | PullAct::AllowRuns
            | PullAct::Seen { .. }
            | PullAct::Maintainers { .. } => {
                return Err(Reason::NotOffered.into());
            }
        };
        self.send("PUT", &path, &asked).await.map(drop)
    }

    pub async fn open(
        &self,
        branch: &str,
        onto: &str,
        title: &str,
        body: &str,
        draft: bool,
    ) -> Result<(), Failure> {
        let title = if draft { format!("Draft: {title}") } else { title.to_owned() };
        let asked = json!({
            "source_branch": branch, "target_branch": onto, "title": title, "description": body,
        });
        self.send("POST", &self.at("merge_requests"), &asked).await.map(drop)
    }

    /// Whether it is a draft is only in its title.
    pub async fn ready(&self, number: u64) -> Result<(), Failure> {
        let said = self.ask(&self.one(number, "")).await?;
        let title = said["title"].as_str().unwrap_or_default();
        let title = json!({ "title": finished(title, &DRAFT) });
        self.send("PUT", &self.one(number, ""), &title).await.map(drop)
    }

    pub async fn merge(&self, number: u64, head: &str, act: MergeAct, strip: bool) -> Result<(), Failure> {
        let (how, delete, later) = match act {
            MergeAct::StopAuto => {
                let path = self.one(number, "/cancel_merge_when_pipeline_succeeds");
                return self.say("POST", &path, None).await.map(drop);
            }
            MergeAct::Update | MergeAct::UpdateByRebase => {
                return self.say("PUT", &self.one(number, "/rebase"), None).await.map(drop);
            }
            MergeAct::Merge { how, delete } => (how, delete, false),
            MergeAct::Auto(how) => (how, false, true),
        };
        let mut asked = json!({ "sha": head, "squash": how == Merging::Squash });
        // Otherwise it stays with what the merge request itself says.
        if delete {
            asked["should_remove_source_branch"] = true.into();
        }
        if later {
            // The first name is that of GitLab 17.11 and later.
            asked["auto_merge"] = true.into();
            asked["merge_when_pipeline_succeeds"] = true.into();
        }
        if strip {
            let said = self.query(WORDS, json!({ "number": number.to_string() })).await?;
            let said = &said["mergeRequest"];
            for (word, name) in [
                ("defaultMergeCommitMessage", "merge_commit_message"),
                ("defaultSquashCommitMessage", "squash_commit_message"),
            ] {
                let Some(usual) = said[word].as_str() else { continue };
                let left = without_credits(usual);
                if left != usual {
                    // Without any words it would write its own again.
                    let title = said["title"].as_str().unwrap_or(usual);
                    asked[name] = if left.trim().is_empty() { title.into() } else { left.into() };
                }
            }
        }
        self.send("PUT", &self.one(number, "/merge"), &asked).await.map(drop)
    }

    pub async fn options(&self) -> Result<PullOptions, Failure> {
        let paths = ["users?", "labels?", "milestones?state=active&include_ancestors=true&"];
        let paths = paths.map(|it| self.at(&format!("{it}{ALL}")));
        let (people, labels, milestones) =
            tokio::join!(self.ask(&paths[0]), self.ask(&paths[1]), self.ask(&paths[2]));
        let labels = labels.unwrap_or_default();
        Ok(PullOptions {
            people: each(&people?, "username"),
            labels: each(&labels, "name"),
            milestones: milestones.map(|it| each(&it, "title")).unwrap_or_default(),
            tags: list(&labels).iter().filter_map(|it| label(it, "name")).collect(),
        })
    }

    pub async fn edit(&self, number: u64, change: &PullEdit) -> Result<(), Failure> {
        let name = change.name.trim();
        let free = change.facet == PullFacet::Milestone && !change.on;
        // GitLab takes a comma between two labels.
        if !free && (name.is_empty() || name.contains(['\n', '\r', ','])) {
            return Err(Reason::Unknown.into());
        }
        let asked = match change.facet {
            PullFacet::Labels => json!({ (if change.on { "add_labels" } else { "remove_labels" }): name }),
            PullFacet::Milestone if free => json!({ "milestone_id": 0 }),
            PullFacet::Milestone => {
                let wanted = query_of(&[("title", name), ("include_ancestors", "true")]);
                let found = self.ask(&self.at(&format!("milestones?{wanted}"))).await?;
                json!({ "milestone_id": found[0]["id"].as_u64().ok_or(Reason::Unknown)? })
            }
            PullFacet::Reviewers => {
                self.people(&self.one(number, ""), "reviewers", "reviewer_ids", change).await?
            }
            PullFacet::Assignees => {
                self.people(&self.one(number, ""), "assignees", "assignee_ids", change).await?
            }
        };
        self.send("PUT", &self.one(number, ""), &asked).await.map(drop)
    }

    /// GitLab takes all of them at once, by their numbers.
    pub(super) async fn people(
        &self,
        path: &str,
        now: &str,
        field: &str,
        change: &PullEdit,
    ) -> Result<Value, Failure> {
        let said = self.ask(path).await?;
        let mut ids: Vec<u64> = list(&said[now])
            .iter()
            .filter(|it| it["username"] != change.name.trim())
            .filter_map(|it| it["id"].as_u64())
            .collect();
        if change.on {
            ids.push(self.person(change.name.trim()).await?);
        }
        Ok(json!({ field: ids }))
    }

    /// The number of somebody.
    pub(super) async fn person(&self, name: &str) -> Result<u64, Failure> {
        let found = self.ask(&format!("users?{}", query_of(&[("username", name)]))).await?;
        found[0]["id"].as_u64().ok_or_else(|| Reason::Unknown.into())
    }

    /// Its name here is the number of the merge request and GitLab's own name.
    pub async fn discuss(&self, discussion: &str, act: &Discussing) -> Result<(), Failure> {
        let (number, id) = discussion.split_once('/').ok_or(Reason::Unknown)?;
        let number = number.parse().map_err(|_| Failure::from(Reason::Unknown))?;
        let path = self.one(number, &format!("/discussions/{}", part(id)));
        let settle = |settled: bool| json!({ "resolved": settled });
        match act {
            Discussing::Answer(body) => {
                self.send("POST", &format!("{path}/notes"), &json!({ "body": body })).await
            }
            Discussing::Settle => self.send("PUT", &path, &settle(true)).await,
            Discussing::Reopen => self.send("PUT", &path, &settle(false)).await,
        }
        .map(drop)
    }

    pub async fn comment(&self, number: u64, body: &str) -> Result<(), Failure> {
        self.send("POST", &self.one(number, "/notes"), &json!({ "body": body })).await.map(drop)
    }

    /// GitLab has no review as a whole, so its parts are sent one after the other. Approving comes last, so that a
    /// review that was sent only in part never approves.
    pub async fn review(
        &self,
        number: u64,
        head: &str,
        verdict: Verdict,
        body: &str,
        remarks: &[LineRemark],
    ) -> Result<(), Failure> {
        let said = self.ask(&self.one(number, "")).await?;
        let refs = &said["diff_refs"];
        if refs["head_sha"] != head {
            return Err(Reason::PullMoved.into());
        }
        let patch = if remarks.is_empty() { String::new() } else { self.patch(number).await? };
        // Before anything is sent, so that nothing is sent in part because of a line that is not there.
        let placed: Option<Vec<Value>> = remarks.iter().map(|it| place(&patch, refs, it)).collect();
        let placed = placed.ok_or(Reason::PullMoved)?;
        if verdict == Verdict::RequestChanges {
            // It counts only for somebody who was asked for a review.
            let me = text(&self.ask("user").await?["username"]);
            let wanted = json!({ "number": number.to_string(), "people": [me] });
            self.query(JOIN, wanted).await?;
            self.query(REFUSE, json!({ "number": number.to_string() })).await?;
        }
        for remark in &placed {
            self.send("POST", &self.one(number, "/discussions"), remark).await?;
        }
        if !body.trim().is_empty() {
            self.send("POST", &self.one(number, "/notes"), &json!({ "body": body })).await?;
        }
        if verdict == Verdict::Approve {
            self.send("POST", &self.one(number, "/approve"), &json!({ "sha": head })).await?;
        }
        Ok(())
    }

    pub async fn guard(&self, branch: &str) -> Option<Guard> {
        let said = self.ask(&self.at(&format!("repository/branches/{}", part(branch)))).await.ok()?;
        (said["protected"] == true).then(|| Guard { pulls_only: said["can_push"] == false })
    }

    pub async fn log(&self, url: &str) -> Result<String, Failure> {
        let (project, job) = job_at(url, &self.host).ok_or(Reason::NoLog)?;
        let said = self.say("GET", &format!("projects/{}/jobs/{job}/trace", part(project)), None).await?;
        Ok(log(&said.lines().filter_map(traced).collect::<Vec<_>>().join("\n")))
    }
}

/// Files that GitLab tells apart, as Git writes them all.
fn joined(files: &Value) -> String {
    let mut patch = String::new();
    for it in list(files) {
        let word = |name: &str| it[name].as_str().unwrap_or_default();
        let (made, deleted) = (it["new_file"] == true, it["deleted_file"] == true);
        let mode = word(if deleted { "a_mode" } else { "b_mode" });
        let (old, new, sections) = (word("old_path"), word("new_path"), word("diff"));
        File { old, new, made, deleted, mode, sections }.write(&mut patch);
    }
    patch
}

fn commit(said: &Value) -> Option<PullCommit> {
    Some(PullCommit {
        id: said["id"].as_str()?.to_owned(),
        title: text(&said["title"]),
        author: text(&said["author_name"]),
        at: instant(&said["committed_date"]).or_else(|| instant(&said["created_at"])).unwrap_or_default(),
        ..PullCommit::default()
    })
}

const DRAFT: [&str; 5] = ["Draft:", "[Draft]", "(Draft)", "WIP:", "[WIP]"];

const JOIN: &str = "mutation($path: ID!, $number: String!, $people: [String!]!) { mergeRequestSetReviewers(input: \
    { projectPath: $path, iid: $number, reviewerUsernames: $people, operationMode: APPEND }) { errors } }";

const REFUSE: &str = "mutation($path: ID!, $number: String!) { \
    mergeRequestRequestChanges(input: { projectPath: $path, iid: $number }) { errors } }";

fn address(said: &Value) -> Option<String> {
    said.as_str().filter(|it| it.starts_with("https://") || it.starts_with("http://")).map(str::to_owned)
}

/// What is looked for, as the address takes it. What GitLab cannot look for is left to whoever asks.
fn wanted(query: &PullQuery, me: &str) -> String {
    let traits = &query.traits;
    let login = |it: &str| if is_me(it) { me.to_owned() } else { it.trim_start_matches('@').to_owned() };
    let mine = (query.role == Some(PullRole::Author)).then(|| me.to_owned());
    let author = mine.or_else(|| traits.author.as_deref().map(login)).unwrap_or_default();
    let reviewer = if query.role == Some(PullRole::Reviewer) { me } else { "" };
    let draft = traits.draft.map_or("", |it| if it { "yes" } else { "no" });
    // All of them have to be there, so a choice of several cannot be said.
    let single = traits.labels.iter().filter(|it| it.len() == 1).flatten();
    let labels = single.map(String::as_str).collect::<Vec<_>>().join(",");
    let words = query.words.trim();
    query_of(&[
        ("search", words),
        ("in", if words.is_empty() { "" } else { "title,description" }),
        ("scope", "all"),
        ("author_username", &author),
        ("reviewer_username", reviewer),
        ("wip", draft),
        ("labels", &labels),
        ("not%5Blabels%5D", &traits.without.join(",")),
    ])
}

/// Whether a reviewer is the one who is signed in and has not answered yet.
fn waits_for(reviewer: &Value, me: &str) -> bool {
    let answered = ["REVIEWED", "REQUESTED_CHANGES", "APPROVED"];
    let state = reviewer["mergeRequestInteraction"]["reviewState"].as_str().unwrap_or_default();
    !me.is_empty() && reviewer["username"] == me && !answered.contains(&state)
}

fn pull(said: &Value) -> Option<Pull> {
    let ended = said["mergedAt"].as_str().is_some();
    let state = match (said["state"].as_str()?, said["draft"] == true) {
        ("merged", _) => PullState::Merged,
        ("closed", _) => PullState::Closed,
        (_, true) => PullState::Draft,
        _ => PullState::Open,
    };
    let checks = match said["headPipeline"]["status"].as_str().map(outcome) {
        Some(CheckState::Passed) => Checks { passed: 1, ..Checks::default() },
        Some(CheckState::Pending) => Checks { pending: 1, ..Checks::default() },
        Some(CheckState::Failed) => Checks { failed: 1, ..Checks::default() },
        None => Checks::default(),
    };
    let refused = list(&said["reviewers"]["nodes"])
        .iter()
        .any(|it| it["mergeRequestInteraction"]["reviewState"] == "REQUESTED_CHANGES");
    let approved = !list(&said["approvedBy"]["nodes"]).is_empty();
    Some(Pull {
        number: said["iid"].as_str()?.parse().ok()?,
        title: text(&said["title"]),
        url: address(&said["webUrl"])?,
        state,
        checks,
        // Not every version says when it was closed.
        ended: match state {
            PullState::Merged | PullState::Closed => {
                instant(&said[if ended { "mergedAt" } else { "updatedAt" }])
            }
            _ => None,
        },
        base: text(&said["targetBranch"]),
        head: text(&said["diffHeadSha"]),
        conflicts: said["conflicts"] == true,
        branch: text(&said["sourceBranch"]),
        author: text(&said["author"]["username"]),
        updated: instant(&said["updatedAt"]).unwrap_or_default(),
        added: 0,
        removed: 0,
        // Without any approval it may mean that none is needed.
        review: match (refused, approved) {
            (true, _) => Some(Reviewed::Refused),
            (_, true) if said["approved"] == false => Some(Reviewed::Needed),
            (_, true) => Some(Reviewed::Approved),
            _ => None,
        },
        ..Pull::default()
    })
}

fn counted(pipeline: &Value) -> Option<Checks> {
    let count = |name: &str| pipeline[name]["count"].as_u64().and_then(|it| u32::try_from(it).ok());
    let (passed, failed) = (count("passed")?, count("failed")?);
    Some(Checks { passed, failed, pending: count("all")?.saturating_sub(passed + failed) })
}

/// How GitLab says that a pipeline or a job stands. One that waits for a click holds nothing up.
fn outcome(said: &str) -> CheckState {
    match said.to_ascii_lowercase().as_str() {
        "success" | "skipped" | "manual" => CheckState::Passed,
        "failed" | "canceled" | "canceling" => CheckState::Failed,
        _ => CheckState::Pending,
    }
}

fn job(said: &Value) -> Option<Check> {
    let state = match outcome(said["status"].as_str()?) {
        // It may fail, so nothing is wrong.
        CheckState::Failed if said["allow_failure"] == true => CheckState::Passed,
        state => state,
    };
    let name = format!("{} / {}", said["stage"].as_str()?, said["name"].as_str()?);
    let exact = match said["status"].as_str() {
        Some("skipped") => Some(CheckEnd::Skipped),
        Some("canceled" | "canceling") => Some(CheckEnd::Cancelled),
        Some("manual") => Some(CheckEnd::Waits),
        _ => None,
    };
    Some(Check { name, state, url: address(&said["web_url"]), exact })
}

fn detail(said: &Value) -> PullDetail {
    PullDetail {
        body: long(&said["description"]),
        reviewers: each(&said["reviewers"], "username"),
        assignees: each(&said["assignees"], "username"),
        labels: list(&said["labels"]).iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        milestone: said["milestone"]["title"].as_str().map(str::to_owned),
        // Of very many it says `1000+`.
        files: text(&said["changes_count"]).trim_end_matches('+').parse().unwrap_or_default(),
        ..PullDetail::default()
    }
}

fn remark(said: &Value, on: Option<(String, u32)>) -> Option<Remark> {
    let body = long(&said["body"]);
    // GitLab writes down as a remark what happened, too.
    let wanted = said["system"] != true && !body.trim().is_empty();
    let (author, at) = (text(&said["author"]["username"]), instant(&said["created_at"]).unwrap_or_default());
    let id = said["id"].as_u64().map(|it| it.to_string()).unwrap_or_default();
    wanted.then_some(Remark { author, at, body, on, id, ..Remark::default() })
}

/// The remarks that are not about lines.
fn remarks(talks: &Value) -> Vec<Remark> {
    let apart = list(talks).iter().filter(|it| place_of(it).is_none());
    apart.flat_map(|it| list(&it["notes"]).iter().filter_map(|it| remark(it, None))).collect()
}

fn place_of(talk: &Value) -> Option<(String, u32)> {
    let place = &talk["notes"][0]["position"];
    let line = |side: &str| place[side].as_u64().and_then(|it| u32::try_from(it).ok());
    match line("new_line") {
        Some(line) => Some((text(&place["new_path"]), line)),
        None => Some((text(&place["old_path"]), line("old_line")?)),
    }
}

fn discussions(number: u64, talks: &Value) -> Vec<Discussion> {
    let read = |it: &Value| {
        let (path, line) = place_of(it)?;
        let notes = list(&it["notes"]);
        let remarks: Vec<_> = notes.iter().filter_map(|it| remark(it, Some((path.clone(), line)))).collect();
        (!remarks.is_empty()).then_some(Discussion {
            id: format!("{number}/{}", it["id"].as_str()?),
            path,
            line,
            removed: it["notes"][0]["position"]["new_line"].is_null(),
            settled: notes.iter().filter(|it| it["resolvable"] == true).all(|it| it["resolved"] == true),
            // GitLab moves a talk along with its line, and says nothing where it cannot.
            outdated: false,
            remarks,
        })
    };
    let mut all: Vec<_> = list(talks).iter().filter_map(read).collect();
    all.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    all
}

fn approved(said: &Value) -> Vec<Remark> {
    let approval = |it: &Value| Remark {
        author: text(&it["user"]["username"]),
        // Older versions do not say when.
        at: instant(&it["approved_at"]).or_else(|| instant(&said["updated_at"])).unwrap_or_default(),
        review: Some(Reviewed::Approved),
        reviews: true,
        ..Remark::default()
    };
    list(&said["approved_by"]).iter().map(approval).collect()
}

fn merge_box(said: &Value, settings: &Value) -> MergeBox {
    let word = |it: &Value| it.as_str().unwrap_or_default().to_owned();
    let pipeline = word(&said["head_pipeline"]["status"]);
    let (runs, fails) = match outcome(&pipeline) {
        _ if pipeline.is_empty() => (false, false),
        state => (state == CheckState::Pending, state == CheckState::Failed),
    };
    let state = match (word(&said["detailed_merge_status"]).as_str(), word(&said["merge_status"]).as_str()) {
        _ if said["has_conflicts"] == true => MergeState::Conflicts,
        ("mergeable", _) | ("", "can_be_merged") if runs || fails => MergeState::Unstable,
        ("mergeable", _) | ("", "can_be_merged") => MergeState::Clean,
        ("conflict", _) | ("", "cannot_be_merged") => MergeState::Conflicts,
        ("draft_status", _) => MergeState::Draft,
        ("need_rebase", _) => MergeState::Behind,
        ("" | "checking" | "unchecked" | "preparing" | "approvals_syncing", _) => MergeState::Unknown,
        _ => MergeState::Blocked,
    };
    // How the commits get in is up to the project, only whether they become one is up to the user.
    let plain = if settings["merge_method"] == "merge" { Merging::Merge } else { Merging::Rebase };
    let ways = match word(&settings["squash_option"]).as_str() {
        "always" => vec![Merging::Squash],
        "never" => vec![plain],
        "default_on" => vec![Merging::Squash, plain],
        _ => vec![plain, Merging::Squash],
    };
    let may = said["user"]["can_merge"] == true;
    let waits = said["merge_when_pipeline_succeeds"] == true;
    MergeBox {
        state,
        ways,
        auto: waits.then(|| if said["squash"] == true { Merging::Squash } else { plain }),
        can_auto: may && !waits && (runs || state == MergeState::Blocked),
        can_update: state == MergeState::Behind,
        behind: None,
        can_rebase: false,
        queued: false,
        dropped: None,
        deletes_branch: said["force_remove_source_branch"] == true
            || said["should_remove_source_branch"] == true,
        foreign: said["source_project_id"] != said["target_project_id"],
    }
}

/// A remark on lines, as of the commits that `refs` names. GitLab wants to know the last of them on both sides.
fn place(patch: &str, refs: &Value, remark: &LineRemark) -> Option<Value> {
    let line = patch::line(patch, &remark.path, remark.removed, remark.to)?;
    let mut position = json!({
        "position_type": "text",
        "base_sha": refs["base_sha"], "head_sha": refs["head_sha"], "start_sha": refs["start_sha"],
        "old_path": line.old_path, "new_path": line.new_path,
    });
    for (side, line) in [("old_line", line.old), ("new_line", line.new)] {
        if let Some(line) = line {
            position[side] = line.into();
        }
    }
    Some(json!({ "body": spoken(remark), "position": position }))
}

/// The project and the number of the job in the address of a check.
fn job_at<'a>(url: &'a str, host: &str) -> Option<(&'a str, &'a str)> {
    let rest = url.split_once("://")?.1.strip_prefix(host)?.strip_prefix('/')?;
    let (project, rest) = rest.split_once("/-/jobs/")?;
    let job = rest.split(['/', '?', '#']).next()?;
    (!job.is_empty() && job.bytes().all(|it| it.is_ascii_digit())).then_some((project, job))
}

/// A line of a log without its time and without the marks that fold it.
fn traced(line: &str) -> Option<&str> {
    // Since GitLab 17.1, `2026-12-20T09:03:12.250000Z 01O ` stands before each, or `01O+` if it goes on.
    let line = match line.split_once(' ') {
        Some((time, rest)) if time.ends_with('Z') && time.contains('T') => rest.get(4..).unwrap_or_default(),
        _ => line,
    };
    let folds = line.contains("section_start:") || line.contains("section_end:");
    let shown = if folds { line.rsplit('\r').next().unwrap_or_default() } else { line };
    let empty = shown.trim_start_matches("\u{1b}[0K").trim().is_empty();
    (!(folds && (empty || shown.contains("section_")))).then_some(shown)
}
