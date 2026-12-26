use crucible_proto::{
    Changes, Check, CheckState, Checks, Discussing, Discussion, Failure, Guard, LineRemark, MergeAct,
    MergeBox, MergeState, Merging, Pull, PullAct, PullCan, PullCommit, PullDetail, PullEdit, PullFacet,
    PullOptions, PullQuery, PullRole, PullState, PullWhich, Reason, Remark, Reviewed, Verdict,
};
use serde_json::{Value, json};

use super::Azure;
use crate::me::me;
use crate::read::{each, failed, instant, label, list, long, part, query, text};

/// How many come at once, and how often more are asked for.
const PAGE: usize = 50;
const PAGES: usize = 5;
/// The rules of a branch that are about builds, about what other programs say, and about the ways to merge. All others
/// wait for people.
const BUILD: &str = "0609b952-1397-4640-95ec-e00a01b2c241";
const STATUS: &str = "cbdc66da-9728-4af8-aada-9a5a32e4a226";
const WAYS: &str = "fa4e907d-c16b-4a4c-9dfa-4916e5d171ab";
/// Taken as who lets it be merged by itself, it means nobody does.
const NOBODY: &str = "00000000-0000-0000-0000-000000000000";
/// How much of a change goes to the window, in bytes.
const LONGEST: usize = 4_000_000;

impl Azure {
    fn one(&self, number: u64, rest: &str) -> String {
        self.git(&format!("pullrequests/{number}{rest}"))
    }

    async fn listed(&self, wanted: &[(&str, &str)], page: usize) -> Result<Vec<Value>, Failure> {
        let skip = if page > 0 { format!("&$skip={}", page * PAGE) } else { String::new() };
        self.all(&self.git(&format!("pullrequests?$top={PAGE}{skip}&{}", query(wanted)))).await
    }

    pub async fn pull(&self, branch: &str) -> Result<Option<Pull>, Failure> {
        let branch = format!("refs/heads/{branch}");
        let wanted = [("searchCriteria.status", "all"), ("searchCriteria.sourceRefName", branch.as_str())];
        let mut all = self.listed(&wanted, 0).await?;
        // One from elsewhere may have a branch of the same name.
        all.retain(|it| it["forkSource"].is_null());
        all.sort_by_key(|it| it["status"] != "active");
        let Some((said, mut pull)) = all.first().and_then(|it| Some((it, self.read_pull(it)?))) else {
            return Ok(None);
        };
        let (checks, _) = self.checks(said).await;
        pull.checks = counted(&checks);
        Ok(Some(pull))
    }

    /// How the checks of each went would take a request for each, so the list says nothing about them.
    pub async fn pulls(&self, query: &PullQuery, most: usize) -> Result<(Vec<Pull>, bool), Failure> {
        let me = self.known_me().await;
        let ask = |status| self.some_pulls(status, query, &me, most);
        let (mut found, more) = match query.which {
            None => ask("all").await?,
            Some(PullWhich::Open) => ask("active").await?,
            Some(PullWhich::Merged) => ask("completed").await?,
            Some(PullWhich::Closed) => ask("abandoned").await?,
            Some(PullWhich::Ended) => {
                let (merged, closed) = tokio::join!(ask("completed"), ask("abandoned"));
                let ((mut all, more), (closed, others)) = (merged?, closed?);
                all.extend(closed);
                (all, more || others)
            }
        };
        found.sort_by_key(|it| std::cmp::Reverse(it.updated));
        let more = more || found.len() > most;
        found.truncate(most);
        Ok((found, more))
    }

    async fn some_pulls(
        &self,
        status: &str,
        query: &PullQuery,
        me: &str,
        most: usize,
    ) -> Result<(Vec<Pull>, bool), Failure> {
        let mut wanted = vec![("searchCriteria.status", status)];
        wanted.extend(query.role.map(|it| match it {
            PullRole::Author => ("searchCriteria.creatorId", me),
            PullRole::Reviewer => ("searchCriteria.reviewerId", me),
        }));
        if query.role.is_some() && me.is_empty() {
            return Err(Reason::NoAzureLogin.into());
        }
        let mut found = Vec::new();
        for page in 0..PAGES {
            let said = self.listed(&wanted, page).await?;
            let read =
                said.iter().filter(|it| says(it, &query.words)).filter_map(|it| self.read_listed(it, me));
            found.extend(read);
            if said.len() < PAGE {
                return Ok((found, false));
            }
            if found.len() > most {
                break;
            }
        }
        Ok((found, true))
    }

    /// With what only a list says.
    fn read_listed(&self, said: &Value, me: &str) -> Option<Pull> {
        let is_me = |it: &Value| !me.is_empty() && it["id"] == me;
        Some(Pull {
            created: instant(&said["creationDate"]).unwrap_or_default(),
            labels: list(&said["labels"]).iter().filter_map(|it| label(it, "name")).collect(),
            mine: is_me(&said["createdBy"]),
            asked: list(&said["reviewers"]).iter().any(is_me),
            private: said["repository"]["project"]["visibility"] == "private",
            ..self.read_pull(said)?
        })
    }

    fn read_pull(&self, said: &Value) -> Option<Pull> {
        let number = said["pullRequestId"].as_u64()?;
        let ended = instant(&said["closedDate"]);
        let branch = |name: &str| text(&said[name]).trim_start_matches("refs/heads/").to_owned();
        Some(Pull {
            number,
            title: text(&said["title"]),
            url: self.page(&format!("_git/{}/pullrequest/{number}", part(&self.repository))),
            state: match (said["status"].as_str()?, said["isDraft"] == true) {
                ("completed", _) => PullState::Merged,
                ("abandoned", _) => PullState::Closed,
                (_, true) => PullState::Draft,
                _ => PullState::Open,
            },
            checks: Checks::default(),
            ended,
            base: branch("targetRefName"),
            head: text(&said["lastMergeSourceCommit"]["commitId"]),
            conflicts: said["mergeStatus"] == "conflicts",
            branch: branch("sourceRefName"),
            author: text(&said["createdBy"]["displayName"]),
            // It does not say when something else changed.
            updated: ended.or_else(|| instant(&said["creationDate"])).unwrap_or_default(),
            added: 0,
            removed: 0,
            review: reviewed(&said["reviewers"]),
            ..Pull::default()
        })
    }

    /// The builds and what other programs say, and whether a rule of the branch still stops the merge. Worth knowing,
    /// but not worth failing for.
    async fn checks(&self, said: &Value) -> (Vec<Check>, Rules) {
        let project = said["repository"]["project"]["id"].as_str().unwrap_or_default();
        let number = said["pullRequestId"].as_u64().unwrap_or_default();
        let about = format!("vstfs:///CodeReview/CodeReviewId/{project}/{number}");
        let wanted = query(&[("artifactId", &about), ("api-version", "7.1-preview.1")]);
        let (rules, statuses) =
            (self.at(&format!("policy/evaluations?{wanted}")), self.one(number, "/statuses"));
        let (rules, statuses) = tokio::join!(self.all(&rules), self.all(&statuses));
        let (rules, statuses) = (rules.unwrap_or_default(), statuses.unwrap_or_default());
        let mut checks: Vec<Check> = rules.iter().filter_map(|it| self.rule(it)).collect();
        let named: Vec<String> = checks.iter().map(|it| it.name.clone()).collect();
        // The newest of each comes last.
        for it in statuses.iter().rev().filter_map(status) {
            if !named.contains(&it.name) && !checks.iter().any(|known| known.name == it.name) {
                checks.push(it);
            }
        }
        checks.sort_by_key(|it| it.state);
        let on = |it: &&Value| {
            it["configuration"]["isEnabled"] != false && it["configuration"]["isDeleted"] != true
        };
        let done = |it: &Value| ["approved", "notApplicable"].iter().any(|done| it["status"] == *done);
        let on: Vec<&Value> = rules.iter().filter(on).collect();
        let blocks = on.iter().any(|it| it["configuration"]["isBlocking"] == true && !done(it));
        let ways = on.iter().find(|it| it["configuration"]["type"]["id"] == WAYS);
        (
            checks,
            Rules {
                blocks,
                ways: ways.map(|it| allowed(&it["configuration"]["settings"])).unwrap_or_default(),
            },
        )
    }

    fn rule(&self, said: &Value) -> Option<Check> {
        let (rule, context) = (&said["configuration"], &said["context"]);
        let kind = rule["type"]["id"].as_str()?;
        if kind != BUILD && kind != STATUS || rule["isEnabled"] == false || rule["isDeleted"] == true {
            return None;
        }
        let settings = &rule["settings"];
        // Nobody has started one that is started by hand, and it holds nothing up.
        if said["status"] == "queued" && settings["manualQueueOnly"] == true && rule["isBlocking"] != true {
            return None;
        }
        let names =
            [&settings["displayName"], &settings["defaultDisplayName"], &context["buildDefinitionName"]];
        let names = names.into_iter().chain([&settings["statusName"], &rule["type"]["displayName"]]);
        let build = context["buildId"].as_u64();
        Some(Check {
            name: names.filter_map(Value::as_str).find(|it| !it.trim().is_empty())?.to_owned(),
            state: match said["status"].as_str()? {
                "approved" | "notApplicable" => CheckState::Passed,
                "rejected" | "broken" => CheckState::Failed,
                _ => CheckState::Pending,
            },
            url: build.map(|it| self.page(&format!("_build/results?buildId={it}"))),
            exact: None,
        })
    }

    pub async fn pull_detail(&self, number: u64) -> Result<PullDetail, Failure> {
        let (one, talks) = (self.one(number, ""), self.one(number, "/threads"));
        let commits = self.one(number, "/commits");
        let (said, talks, commits) = tokio::join!(self.ask(&one), self.all(&talks), self.all(&commits));
        let (said, talks) = (said?, talks.unwrap_or_default());
        let (checks, rules) = self.checks(&said).await;
        let mut detail = PullDetail {
            body: long(&said["description"]),
            reviewers: each(&said["reviewers"], "displayName"),
            labels: each(&said["labels"], "name"),
            merge: Some(Box::new(merge_box(&said, &checks, rules))),
            pull: self
                .read_listed(&said, &self.known_me().await)
                .map(|it| Box::new(Pull { checks: counted(&checks), ..it })),
            checks,
            commits: commits.unwrap_or_default().iter().rev().filter_map(commit).collect(),
            can: can(&said),
            ..PullDetail::default()
        };
        detail.discussions = talks.iter().filter_map(|it| discussion(number, it)).collect();
        detail.discussions.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
        let apart = talks.iter().filter(|it| place_of(it).is_none() && it["isDeleted"] != true);
        detail.remarks =
            apart.flat_map(|it| list(&it["comments"]).iter().filter_map(|it| remark(it, None))).collect();
        detail.remarks.extend(detail.discussions.iter().flat_map(|it| it.remarks.iter().cloned()));
        detail.remarks.extend(talks.iter().filter_map(vote));
        detail.remarks.sort_by_key(|it| it.at);
        Ok(detail)
    }

    /// The server does not write it as Git does, so Git gets the two commits and compares them here.
    pub async fn diff(&self, number: u64) -> Result<Changes, Failure> {
        let rounds = self.all(&self.one(number, "/iterations")).await?;
        let last = rounds.iter().max_by_key(|it| it["id"].as_u64());
        let commit = |name: &str| last.and_then(|it| it[name]["commitId"].as_str());
        let (Some(base), Some(head)) = (commit("commonRefCommit"), commit("sourceRefCommit")) else {
            return Err(Reason::Unknown.into());
        };
        let refused = |error| failed(format!("{error:#}"));
        // Once its branch is gone, the server still has it under the number.
        let merged = format!("refs/pull/{number}/merge");
        for commit in [base, head] {
            crucible_git::bring(&self.folder, commit, &[commit, &merged]).await.map_err(refused)?;
        }
        let changes = crucible_git::changes_between(&self.folder, base, head, LONGEST, false).await;
        let changes = changes.map_err(refused)?;
        Ok(Changes { patch: changes.patch, cut: changes.cut, apart: Vec::new() })
    }

    /// The server only tells which files it changes.
    pub async fn commit_diff(&self, _: &str) -> Result<Changes, Failure> {
        Err(Reason::NotOffered.into())
    }

    pub async fn act_on_pull(&self, number: u64, act: &PullAct) -> Result<(), Failure> {
        let path = self.one(number, "");
        let asked = match act {
            PullAct::Close { .. } => json!({ "status": "abandoned" }),
            PullAct::Reopen { .. } => json!({ "status": "active" }),
            PullAct::Draft => json!({ "isDraft": true }),
            PullAct::Rename { title } => json!({ "title": title.trim() }),
            PullAct::Describe { body } => json!({ "description": body }),
            PullAct::Comment { .. }
            | PullAct::Ready
            | PullAct::Reword { .. }
            | PullAct::React { .. }
            | PullAct::Rerun { .. }
            | PullAct::DeleteBranch
            | PullAct::Revert
            | PullAct::AllowRuns
            | PullAct::Seen { .. }
            | PullAct::Maintainers { .. } => return Err(Reason::NotOffered.into()),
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
        let asked = json!({
            "sourceRefName": format!("refs/heads/{branch}"), "targetRefName": format!("refs/heads/{onto}"),
            "title": title, "description": body, "isDraft": draft,
        });
        self.send("POST", &self.git("pullrequests"), &asked).await.map(drop)
    }

    pub async fn ready(&self, number: u64) -> Result<(), Failure> {
        self.send("PATCH", &self.one(number, ""), &json!({ "isDraft": false })).await.map(drop)
    }

    pub async fn merge(&self, number: u64, head: &str, act: MergeAct, strip: bool) -> Result<(), Failure> {
        let (how, delete, later) = match act {
            MergeAct::StopAuto => {
                let asked = json!({ "autoCompleteSetBy": { "id": NOBODY } });
                return self.send("PATCH", &self.one(number, ""), &asked).await.map(drop);
            }
            MergeAct::Update | MergeAct::UpdateByRebase => return Err(Reason::NotOffered.into()),
            MergeAct::Merge { how, delete } => (how, delete, false),
            MergeAct::Auto(how) => (how, false, true),
        };
        let said = self.ask(&self.one(number, "")).await?;
        // What is merged later is whatever is there then, but it is allowed for what was seen.
        if said["lastMergeSourceCommit"]["commitId"] != head {
            return Err(Reason::PullMoved.into());
        }
        let way = match how {
            Merging::Squash => "squash",
            Merging::Merge => "noFastForward",
            Merging::Rebase => "rebase",
        };
        let mut options = json!({ "mergeStrategy": way, "deleteSourceBranch": delete });
        if strip && how == Merging::Squash {
            // Otherwise it has the whole description too.
            options["mergeCommitMessage"] = format!("{} (#{number})", text(&said["title"])).into();
        }
        let asked = if later {
            json!({ "autoCompleteSetBy": { "id": self.me().await? }, "completionOptions": options })
        } else {
            // The server refuses it if there is a newer one.
            let head = json!({ "commitId": head });
            json!({ "status": "completed", "lastMergeSourceCommit": head, "completionOptions": options })
        };
        self.send("PATCH", &self.one(number, ""), &asked).await.map(drop)
    }

    /// [`Azure::me`], kept for a while, or nothing without a sign-in.
    async fn known_me(&self) -> String {
        me(&self.base, async { self.me().await.unwrap_or_default() }).await
    }

    /// Who is signed in, by the number the server has for them.
    async fn me(&self) -> Result<String, Failure> {
        let said = self.ask("_apis/connectionData?api-version=7.1-preview.1").await?;
        let me = said["authenticatedUser"]["id"].as_str().ok_or(Reason::NoAzureLogin)?;
        Ok(me.to_owned())
    }

    /// The members of the first team of the project, which everybody in it belongs to at first: name and number.
    async fn people(&self) -> Result<Vec<(String, String)>, Failure> {
        let project = self.ask(&format!("_apis/projects/{}", part(&self.project))).await?;
        let team = project["defaultTeam"]["id"].as_str().ok_or(Reason::Unknown)?;
        let path = format!("_apis/projects/{}/teams/{team}/members?$top=100", part(&self.project));
        let read = |it: &Value| {
            let person = &it["identity"];
            Some((person["displayName"].as_str()?.to_owned(), person["id"].as_str()?.to_owned()))
        };
        Ok(self.all(&path).await?.iter().filter_map(read).collect())
    }

    pub async fn options(&self) -> Result<PullOptions, Failure> {
        let tags = self.at("wit/tags");
        let (people, tags) = tokio::join!(self.people(), self.all(&tags));
        let tags: Vec<_> = tags.unwrap_or_default().iter().filter_map(|it| label(it, "name")).collect();
        Ok(PullOptions {
            people: people?.into_iter().map(|it| it.0).collect(),
            labels: tags.iter().map(|it| it.name.clone()).collect(),
            milestones: Vec::new(),
            tags,
        })
    }

    pub async fn edit(&self, number: u64, change: &PullEdit) -> Result<(), Failure> {
        let name = change.name.trim();
        if name.is_empty() {
            return Err(Reason::Unknown.into());
        }
        match (change.facet, change.on) {
            (PullFacet::Labels, true) => {
                self.send("POST", &self.one(number, "/labels"), &json!({ "name": name })).await.map(drop)
            }
            (PullFacet::Labels, false) => self
                .say("DELETE", &self.one(number, &format!("/labels/{}", part(name))), None)
                .await
                .map(drop),
            (PullFacet::Reviewers, true) => {
                let people = self.people().await?;
                let id = &people.iter().find(|it| it.0 == name).ok_or(Reason::Unknown)?.1;
                let path = self.one(number, &format!("/reviewers/{id}"));
                self.send("PUT", &path, &json!({ "id": id, "vote": 0 })).await.map(drop)
            }
            (PullFacet::Reviewers, false) => {
                // Somebody who is not in the team may be one as well.
                let there = self.all(&self.one(number, "/reviewers")).await?;
                let found = there.iter().find(|it| it["displayName"] == name);
                let id = found.and_then(|it| it["id"].as_str()).ok_or(Reason::Unknown)?;
                self.say("DELETE", &self.one(number, &format!("/reviewers/{id}")), None).await.map(drop)
            }
            (PullFacet::Assignees | PullFacet::Milestone, _) => Err(Reason::NotOffered.into()),
        }
    }

    /// Its name here is the number of the pull request and that of the talk.
    pub async fn discuss(&self, discussion: &str, act: &Discussing) -> Result<(), Failure> {
        let read = |it: &str| it.parse::<u64>().map_err(|_| Failure::from(Reason::Unknown));
        let (number, talk) = discussion.split_once('/').ok_or(Reason::Unknown)?;
        let path = self.one(read(number)?, &format!("/threads/{}", read(talk)?));
        match act {
            Discussing::Answer(body) => {
                let asked = json!({ "content": body, "parentCommentId": 1, "commentType": "text" });
                self.send("POST", &format!("{path}/comments"), &asked).await
            }
            Discussing::Settle => self.send("PATCH", &path, &json!({ "status": "fixed" })).await,
            Discussing::Reopen => self.send("PATCH", &path, &json!({ "status": "active" })).await,
        }
        .map(drop)
    }

    pub async fn comment(&self, number: u64, body: &str) -> Result<(), Failure> {
        self.send("POST", &self.one(number, "/threads"), &talk(body)).await.map(drop)
    }

    /// There is no review as a whole, so its parts are sent one after the other, the verdict last.
    pub async fn review(
        &self,
        number: u64,
        head: &str,
        verdict: Verdict,
        body: &str,
        remarks: &[LineRemark],
    ) -> Result<(), Failure> {
        if self.ask(&self.one(number, "")).await?["lastMergeSourceCommit"]["commitId"] != head {
            return Err(Reason::PullMoved.into());
        }
        let threads = self.one(number, "/threads");
        for it in remarks {
            let mut asked = talk(&it.text);
            let side = if it.removed { "left" } else { "right" };
            asked["threadContext"] = json!({
                "filePath": format!("/{}", it.path),
                (format!("{side}FileStart")): { "line": it.from, "offset": 1 },
                (format!("{side}FileEnd")): { "line": it.to, "offset": 1 },
            });
            self.send("POST", &threads, &asked).await?;
        }
        if !body.trim().is_empty() {
            self.send("POST", &threads, &talk(body)).await?;
        }
        let vote = match verdict {
            Verdict::Comment => return Ok(()),
            Verdict::Approve => 10,
            // It waits for the author. Ten less than nothing would refuse it for good.
            Verdict::RequestChanges => -5,
        };
        let me = self.me().await?;
        let path = self.one(number, &format!("/reviewers/{me}"));
        self.send("PUT", &path, &json!({ "id": me, "vote": vote })).await.map(drop)
    }

    /// A rule that must be kept means that changes come only through pull requests.
    pub async fn guard(&self, branch: &str) -> Option<Guard> {
        let repository = self.ask(&self.git("")).await.ok()?;
        let branch = format!("refs/heads/{branch}");
        let wanted = [("repositoryId", repository["id"].as_str()?), ("refName", branch.as_str())];
        let rules =
            self.all(&self.at(&format!("git/policy/configurations?{}", query(&wanted)))).await.ok()?;
        let holds =
            |it: &Value| it["isEnabled"] != false && it["isBlocking"] == true && it["isDeleted"] != true;
        rules.iter().any(holds).then_some(Guard { pulls_only: true })
    }
}

/// Whether all these words are in it, and what is in quotes as it stands. The server cannot look for them itself.
fn says(pull: &Value, words: &str) -> bool {
    let number = pull["pullRequestId"].as_u64().unwrap_or_default();
    let texts = ["title", "description", "sourceRefName"].map(|it| pull[it].as_str().unwrap_or_default());
    let author = pull["createdBy"]["displayName"].as_str().unwrap_or_default();
    let all = format!("#{number} {author} {}", texts.join(" ")).to_lowercase();
    let words = words.to_lowercase();
    words.split('"').enumerate().all(|(at, part)| {
        if at % 2 == 1 {
            all.contains(part.trim())
        } else {
            part.split_whitespace().all(|it| all.contains(it))
        }
    })
}

/// What the rules of the branch say about the merge.
struct Rules {
    blocks: bool,
    /// Empty if every way is allowed.
    ways: Vec<Merging>,
}

fn allowed(settings: &Value) -> Vec<Merging> {
    let ways = [
        (Merging::Squash, ["allowSquash", "useSquashMerge"]),
        (Merging::Merge, ["allowNoFastForward", ""]),
        (Merging::Rebase, ["allowRebase", ""]),
    ];
    ways.into_iter().filter(|it| it.1.iter().any(|name| settings[*name] == true)).map(|it| it.0).collect()
}

/// It does not say what somebody may do, and refuses what they may not.
fn can(said: &Value) -> PullCan {
    let (open, closed) = (said["status"] == "active", said["status"] == "abandoned");
    PullCan {
        comment: true,
        edit: open,
        close: open,
        reopen: closed,
        draft: open && said["isDraft"] != true,
        ..PullCan::default()
    }
}

fn commit(said: &Value) -> Option<PullCommit> {
    Some(PullCommit {
        id: said["commitId"].as_str()?.to_owned(),
        title: text(&said["comment"]).lines().next().unwrap_or_default().to_owned(),
        author: text(&said["author"]["name"]),
        at: instant(&said["committer"]["date"])
            .or_else(|| instant(&said["author"]["date"]))
            .unwrap_or_default(),
        ..PullCommit::default()
    })
}

fn counted(checks: &[Check]) -> Checks {
    let count = |state| checks.iter().filter(|it| it.state == state).count().try_into().unwrap_or(u32::MAX);
    Checks {
        passed: count(CheckState::Passed),
        pending: count(CheckState::Pending),
        failed: count(CheckState::Failed),
    }
}

fn status(said: &Value) -> Option<Check> {
    let state = match said["state"].as_str()? {
        "succeeded" | "notApplicable" => CheckState::Passed,
        "failed" | "error" => CheckState::Failed,
        _ => CheckState::Pending,
    };
    let url = said["targetUrl"].as_str().filter(|it| it.starts_with("https://")).map(str::to_owned);
    Some(Check { name: text(&said["context"]["name"]), state, url, exact: None })
}

/// From 10, approved, to -10, rejected.
fn reviewed(reviewers: &Value) -> Option<Reviewed> {
    let votes: Vec<(i64, bool)> = list(reviewers)
        .iter()
        .filter_map(|it| Some((it["vote"].as_i64()?, it["isRequired"] == true)))
        .collect();
    if votes.iter().any(|it| it.0 < 0) {
        Some(Reviewed::Refused)
    } else if votes.contains(&(0, true)) {
        Some(Reviewed::Needed)
    } else {
        votes.iter().any(|it| it.0 > 0).then_some(Reviewed::Approved)
    }
}

fn merge_box(said: &Value, checks: &[Check], rules: Rules) -> MergeBox {
    let unhappy = checks.iter().any(|it| it.state != CheckState::Passed);
    let state = match said["mergeStatus"].as_str() {
        _ if said["isDraft"] == true => MergeState::Draft,
        Some("conflicts") => MergeState::Conflicts,
        _ if rules.blocks => MergeState::Blocked,
        Some("succeeded") if unhappy => MergeState::Unstable,
        Some("succeeded") => MergeState::Clean,
        Some("rejectedByPolicy") => MergeState::Blocked,
        _ => MergeState::Unknown,
    };
    let set = said["autoCompleteSetBy"]["id"].as_str().is_some_and(|it| it != NOBODY);
    let options = &said["completionOptions"];
    let way = match options["mergeStrategy"].as_str() {
        Some("squash") => Merging::Squash,
        Some("rebase" | "rebaseMerge") => Merging::Rebase,
        _ if options["squashMerge"] == true => Merging::Squash,
        _ => Merging::Merge,
    };
    MergeBox {
        state,
        ways: if rules.ways.is_empty() {
            vec![Merging::Merge, Merging::Squash, Merging::Rebase]
        } else {
            rules.ways
        },
        auto: set.then_some(way),
        can_auto: !set && state == MergeState::Blocked,
        can_update: false,
        behind: None,
        can_rebase: false,
        queued: false,
        dropped: None,
        deletes_branch: options["deleteSourceBranch"] == true,
        foreign: said["forkSource"].is_object(),
    }
}

fn remark(said: &Value, on: Option<(String, u32)>) -> Option<Remark> {
    let body = long(&said["content"]);
    // It writes down as a remark what happened, too.
    let wanted = said["commentType"] != "system" && said["isDeleted"] != true && !body.trim().is_empty();
    let author = text(&said["author"]["displayName"]);
    let at = instant(&said["publishedDate"]).unwrap_or_default();
    wanted.then_some(Remark { author, at, body, on, ..Remark::default() })
}

/// A vote is written down as a talk of the server with itself.
fn vote(said: &Value) -> Option<Remark> {
    let about = |name: &str| said["properties"][name]["$value"].as_str();
    about("CodeReviewThreadType").filter(|it| *it == "VoteUpdate")?;
    let vote: i64 = about("CodeReviewVoteResult")?.parse().ok()?;
    let named = || said["identities"][about("CodeReviewVotedByIdentity")?]["displayName"].as_str();
    Some(Remark {
        author: about("CodeReviewVotedByDisplayName").or_else(named)?.to_owned(),
        at: instant(&said["publishedDate"]).unwrap_or_default(),
        review: Some(match vote {
            0 => return None,
            ..0 => Reviewed::Refused,
            _ => Reviewed::Approved,
        }),
        reviews: true,
        ..Remark::default()
    })
}

fn place_of(talk: &Value) -> Option<(String, u32)> {
    let place = &talk["threadContext"];
    let path = place["filePath"].as_str()?.trim_start_matches('/').to_owned();
    let line = ["rightFileEnd", "leftFileEnd"].into_iter().find_map(|side| place[side]["line"].as_u64())?;
    Some((path, u32::try_from(line).ok()?))
}

fn discussion(number: u64, talk: &Value) -> Option<Discussion> {
    let (path, line) = place_of(talk)?;
    let on = || Some((path.clone(), line));
    let remarks: Vec<_> = list(&talk["comments"]).iter().filter_map(|it| remark(it, on())).collect();
    if talk["isDeleted"] == true || remarks.is_empty() {
        return None;
    }
    let settled = ["fixed", "wontFix", "closed", "byDesign"].iter().any(|it| talk["status"] == *it);
    Some(Discussion {
        id: format!("{number}/{}", talk["id"].as_u64()?),
        path,
        line,
        removed: talk["threadContext"]["rightFileEnd"]["line"].is_null(),
        settled,
        outdated: false,
        remarks,
    })
}

/// A talk that begins with this.
fn talk(body: &str) -> Value {
    json!({ "comments": [{ "parentCommentId": 0, "content": body, "commentType": "text" }], "status": "active" })
}
