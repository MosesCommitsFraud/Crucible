use std::collections::{HashMap, HashSet};

use crucible_proto::{
    Changes, Check, CheckEnd, CheckState, Checks, Discussing, Discussion, Failure, Guard, LineRemark,
    MergeAct, MergeBox, MergeState, Merging, Pull, PullAct, PullCan, PullCommit, PullDetail, PullEdit,
    PullFacet, PullOptions, PullQuery, PullRole, PullState, PullWhich, Reason, Remark, Reviewed, Verdict,
};
use serde_json::{Value, json};

use super::{Bitbucket, PAGE, PAGES, name};
use crate::me::me;
use crate::patch;
use crate::read::{instant, list, long, part, query, spoken, text};

impl Bitbucket {
    fn one(&self, number: u64, rest: &str) -> String {
        self.at(&format!("pullrequests/{number}{rest}"))
    }

    /// One page of them, counted from 1.
    async fn listed(&self, states: &[&str], wanted: &str, page: usize) -> Result<Vec<Value>, Failure> {
        let states: String = states.iter().map(|it| format!("state={it}&")).collect();
        // Lists leave out who reviews it unless asked.
        let fields = "+values.participants,+values.reviewers";
        let end = query(&[("q", wanted), ("sort", "-updated_on"), ("fields", fields)]);
        let page = if page > 1 { format!("&page={page}") } else { String::new() };
        let path = self.at(&format!("pullrequests?{states}{end}&pagelen={PAGE}{page}"));
        let mut said = self.ask(&path).await?;
        match said["values"].take() {
            Value::Array(all) => Ok(all),
            _ => Ok(Vec::new()),
        }
    }

    pub async fn pull(&self, branch: &str) -> Result<Option<Pull>, Failure> {
        let wanted = format!("source.branch.name = {}", quoted(branch));
        let mut all = self.listed(&["OPEN", "MERGED", "DECLINED"], &wanted, 1).await?;
        // One from elsewhere may have a branch of the same name.
        let own = |it: &Value| {
            it["source"]["repository"]["full_name"] == it["destination"]["repository"]["full_name"]
        };
        all.retain(own);
        all.sort_by_key(|it| it["state"] != "OPEN");
        let Some(mut pull) = all.first().and_then(read_pull) else { return Ok(None) };
        let (checks, sizes, conflicts) = tokio::join!(
            self.checks(pull.number),
            self.sizes(pull.number),
            self.conflicts(pull.number, pull.state),
        );
        pull.checks = counted(&checks.unwrap_or_default());
        (pull.added, pull.removed) = sizes.unwrap_or_default();
        pull.conflicts = conflicts == Some(true);
        Ok(Some(pull))
    }

    /// How the checks of each went would take a request for each, so the list says nothing about them.
    pub async fn pulls(&self, query: &PullQuery, most: usize) -> Result<(Vec<Pull>, bool), Failure> {
        let states: &[&str] = match query.which {
            None => &["OPEN", "MERGED", "DECLINED", "SUPERSEDED"],
            Some(PullWhich::Open) => &["OPEN"],
            Some(PullWhich::Ended) => &["MERGED", "DECLINED", "SUPERSEDED"],
            Some(PullWhich::Merged) => &["MERGED"],
            Some(PullWhich::Closed) => &["DECLINED", "SUPERSEDED"],
        };
        let me = self.known_me().await;
        // A token of the repository belongs to nobody.
        if query.role.is_some() && me.is_empty() {
            return Ok((Vec::new(), false));
        }
        let role = query.role.map(|it| match it {
            PullRole::Author => format!("author.uuid = {}", quoted(&me)),
            PullRole::Reviewer => format!("reviewers.uuid = {}", quoted(&me)),
        });
        let words = query.words.split_whitespace().map(|it| {
            let it = quoted(it);
            format!("(title ~ {it} OR description ~ {it} OR source.branch.name ~ {it})")
        });
        let wanted: Vec<String> = role.into_iter().chain(words).collect();
        let wanted = wanted.join(" AND ");
        let mut found = Vec::new();
        for page in 1..=PAGES {
            let said = self.listed(states, &wanted, page).await?;
            found.extend(said.iter().filter_map(|it| read_listed(it, &me)));
            if said.len() < PAGE || found.len() > most {
                let more = found.len() > most;
                found.truncate(most);
                return Ok((found, more));
            }
        }
        Ok((found, true))
    }

    /// Who the key belongs to, by the name the server has for them.
    async fn known_me(&self) -> String {
        let asked = async { self.ask("user").await.map(|it| text(&it["uuid"])).unwrap_or_default() };
        me(&self.base, asked).await
    }

    async fn checks(&self, number: u64) -> Result<Vec<Check>, Failure> {
        let mut checks: Vec<Check> = Vec::new();
        for it in self.all(&self.one(number, "/statuses")).await?.iter().filter_map(status) {
            // One that ran again comes later.
            checks.retain(|known| known.name != it.name);
            checks.push(it);
        }
        checks.sort_by_key(|it| it.state);
        Ok(checks)
    }

    /// How many lines came and went.
    async fn sizes(&self, number: u64) -> Result<(u64, u64), Failure> {
        let files = self.all(&self.one(number, "/diffstat")).await?;
        let sum = |name: &str| files.iter().filter_map(|it| it[name].as_u64()).sum();
        Ok((sum("lines_added"), sum("lines_removed")))
    }

    async fn conflicts(&self, number: u64, state: PullState) -> Option<bool> {
        if matches!(state, PullState::Merged | PullState::Closed) {
            return None;
        }
        let said = self.ask(&self.one(number, "/conflicts")).await.ok()?;
        said["values"].is_array().then(|| !list(&said["values"]).is_empty())
    }

    pub async fn pull_detail(&self, number: u64) -> Result<PullDetail, Failure> {
        // The ways to merge are only told if asked for.
        let one = self.one(number, "?fields=%2Bdestination.branch.merge_strategies");
        let (talk, commits) = (self.one(number, "/comments"), self.one(number, "/commits"));
        let (said, talk, commits, checks, conflicts) = tokio::join!(
            self.ask(&one),
            self.all(&talk),
            self.all(&commits),
            self.checks(number),
            self.conflicts(number, PullState::Open),
        );
        let (said, talk, checks) = (said?, talk.unwrap_or_default(), checks.unwrap_or_default());
        let me = self.known_me().await;
        let mut detail = PullDetail {
            body: long(&said["description"]),
            reviewers: list(&said["reviewers"]).iter().map(name).collect(),
            merge: Some(Box::new(merge_box(&said, &checks, conflicts))),
            checks,
            pull: read_listed(&said, &me).map(Box::new),
            commits: commits.unwrap_or_default().iter().rev().filter_map(commit).collect(),
            can: can(&said),
            ..PullDetail::default()
        };
        let remark = |it: &Value| {
            let own = !me.is_empty() && it["user"]["uuid"] == me;
            remark(it).map(|it| Remark { can_edit: own, ..it })
        };
        detail.remarks = talk.iter().filter_map(remark).collect();
        detail.remarks.extend(list(&said["participants"]).iter().filter_map(vote));
        detail.remarks.sort_by_key(|it| it.at);
        detail.discussions = discussions(number, &talk);
        Ok(detail)
    }

    pub async fn diff(&self, number: u64) -> Result<Changes, Failure> {
        Ok(patch::bounded(self.say("GET", &self.one(number, "/diff"), None).await?.text))
    }

    pub async fn commit_diff(&self, commit: &str) -> Result<Changes, Failure> {
        Ok(patch::bounded(self.say("GET", &self.at(&format!("diff/{}", part(commit))), None).await?.text))
    }

    pub async fn act_on_pull(&self, number: u64, act: &PullAct) -> Result<(), Failure> {
        let asked = match act {
            PullAct::Close { .. } => {
                return self.say("POST", &self.one(number, "/decline"), None).await.map(drop);
            }
            PullAct::Draft => json!({ "draft": true }),
            PullAct::Rename { title } => json!({ "title": title.trim() }),
            PullAct::Describe { body } => json!({ "description": body }),
            PullAct::Reword { remark, body } => {
                let comment = self.one(number, &format!("/comments/{}", part(remark)));
                let said = json!({ "content": { "raw": body } });
                return self.send("PUT", &comment, &said).await.map(drop);
            }
            // One that was declined stays so.
            PullAct::Reopen { .. }
            | PullAct::Comment { .. }
            | PullAct::Ready
            | PullAct::React { .. }
            | PullAct::Rerun { .. }
            | PullAct::DeleteBranch
            | PullAct::Revert
            | PullAct::AllowRuns
            | PullAct::Seen { .. }
            | PullAct::Maintainers { .. } => return Err(Reason::NotOffered.into()),
        };
        self.send("PUT", &self.one(number, ""), &asked).await.map(drop)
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
            "title": title, "description": body, "draft": draft,
            "source": { "branch": { "name": branch } }, "destination": { "branch": { "name": onto } },
        });
        self.send("POST", &self.at("pullrequests"), &asked).await.map(drop)
    }

    pub async fn ready(&self, number: u64) -> Result<(), Failure> {
        self.send("PUT", &self.one(number, ""), &json!({ "draft": false })).await.map(drop)
    }

    /// The server writes only the title of the pull request and its number, so there is nothing to leave out.
    pub async fn merge(&self, number: u64, head: &str, act: MergeAct, _: bool) -> Result<(), Failure> {
        let MergeAct::Merge { how, delete } = act else { return Err(Reason::NotOffered.into()) };
        self.seen(number, head).await?;
        let way = match how {
            Merging::Squash => "squash",
            Merging::Merge => "merge_commit",
            Merging::Rebase => "rebase_fast_forward",
        };
        let asked = json!({ "merge_strategy": way, "close_source_branch": delete });
        self.send("POST", &self.one(number, "/merge"), &asked).await.map(drop)
    }

    /// Whether `head` is still the last commit. It is told as short as the server likes.
    async fn seen(&self, number: u64, head: &str) -> Result<(), Failure> {
        let said = self.ask(&self.one(number, "")).await?;
        let now = said["source"]["commit"]["hash"].as_str().unwrap_or_default();
        let same = !now.is_empty() && !head.is_empty() && (now.starts_with(head) || head.starts_with(now));
        if same { Ok(()) } else { Err(Reason::PullMoved.into()) }
    }

    /// Everybody in the workspace may review.
    async fn people(&self) -> Result<HashMap<String, String>, Failure> {
        let members = self.all(&format!("workspaces/{}/members", part(&self.workspace))).await?;
        Ok(members
            .iter()
            .filter_map(|it| Some((name(&it["user"]), it["user"]["uuid"].as_str()?.to_owned())))
            .collect())
    }

    pub async fn options(&self) -> Result<PullOptions, Failure> {
        let mut people: Vec<String> = self.people().await?.into_keys().collect();
        people.sort_by_key(|it| it.to_lowercase());
        Ok(PullOptions { people, labels: Vec::new(), milestones: Vec::new(), tags: Vec::new() })
    }

    pub async fn edit(&self, number: u64, change: &PullEdit) -> Result<(), Failure> {
        if change.facet != PullFacet::Reviewers {
            return Err(Reason::NotOffered.into());
        }
        let said = self.ask(&self.one(number, "")).await?;
        // It takes them only all at once.
        let there = list(&said["reviewers"]).iter().filter(|it| change.on || name(it) != change.name);
        let mut all: Vec<Value> = there.map(|it| json!({ "uuid": it["uuid"] })).collect();
        if change.on {
            let id = self.people().await?.remove(&change.name).ok_or(Reason::Unknown)?;
            all.push(json!({ "uuid": id }));
        }
        self.send("PUT", &self.one(number, ""), &json!({ "reviewers": all })).await.map(drop)
    }

    /// Its name here is the number of the pull request and that of the first remark.
    pub async fn discuss(&self, discussion: &str, act: &Discussing) -> Result<(), Failure> {
        let read = |it: &str| it.parse::<u64>().map_err(|_| Failure::from(Reason::Unknown));
        let (number, first) = discussion.split_once('/').ok_or(Reason::Unknown)?;
        let (number, first) = (read(number)?, read(first)?);
        let settled = self.one(number, &format!("/comments/{first}/resolve"));
        match act {
            Discussing::Answer(body) => {
                let asked = json!({ "content": { "raw": body }, "parent": { "id": first } });
                self.say("POST", &self.one(number, "/comments"), Some(&asked)).await
            }
            Discussing::Settle => self.say("POST", &settled, None).await,
            Discussing::Reopen => self.say("DELETE", &settled, None).await,
        }
        .map(drop)
    }

    pub async fn comment(&self, number: u64, body: &str) -> Result<(), Failure> {
        let said = json!({ "content": { "raw": body } });
        self.send("POST", &self.one(number, "/comments"), &said).await.map(drop)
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
        self.seen(number, head).await?;
        let comments = self.one(number, "/comments");
        for it in remarks {
            let side = if it.removed { "from" } else { "to" };
            let asked =
                json!({ "content": { "raw": spoken(it) }, "inline": { "path": it.path, (side): it.to } });
            self.send("POST", &comments, &asked).await?;
        }
        if !body.trim().is_empty() {
            self.send("POST", &comments, &json!({ "content": { "raw": body } })).await?;
        }
        let act = match verdict {
            Verdict::Comment => return Ok(()),
            Verdict::Approve => "/approve",
            Verdict::RequestChanges => "/request-changes",
        };
        self.say("POST", &self.one(number, act), None).await.map(drop)
    }

    /// Only who runs the repository may read its rules.
    pub async fn guard(&self, branch: &str) -> Option<Guard> {
        let rules = self.all(&self.at("branch-restrictions?kind=push")).await.ok()?;
        // Those that may push all the same are named in it.
        let holds = |it: &Value| {
            it["pattern"] == branch && list(&it["users"]).is_empty() && list(&it["groups"]).is_empty()
        };
        rules.iter().any(holds).then_some(Guard { pulls_only: true })
    }
}

/// Words as its language for questions wants them.
fn quoted(words: &str) -> String {
    format!("\"{}\"", words.replace('\\', "\\\\").replace('"', "\\\""))
}

/// With what only matters in a list.
fn read_listed(said: &Value, me: &str) -> Option<Pull> {
    let is_me = |it: &Value| !me.is_empty() && it["uuid"] == me;
    Some(Pull {
        created: instant(&said["created_on"]).unwrap_or_default(),
        mine: is_me(&said["author"]),
        asked: list(&said["reviewers"]).iter().any(is_me),
        ..read_pull(said)?
    })
}

fn read_pull(said: &Value) -> Option<Pull> {
    let end = |side: &str| text(&said[side]["branch"]["name"]);
    let state = match (said["state"].as_str()?, said["draft"] == true) {
        ("MERGED", _) => PullState::Merged,
        ("DECLINED" | "SUPERSEDED", _) => PullState::Closed,
        (_, true) => PullState::Draft,
        _ => PullState::Open,
    };
    let updated = instant(&said["updated_on"]);
    Some(Pull {
        number: said["id"].as_u64()?,
        title: text(&said["title"]),
        url: text(&said["links"]["html"]["href"]),
        state,
        checks: Checks::default(),
        ended: updated.filter(|_| matches!(state, PullState::Merged | PullState::Closed)),
        base: end("destination"),
        head: text(&said["source"]["commit"]["hash"]),
        conflicts: false,
        branch: end("source"),
        author: name(&said["author"]),
        updated: updated.unwrap_or_default(),
        added: 0,
        removed: 0,
        review: reviewed(&said["participants"]),
        ..Pull::default()
    })
}

fn reviewed(people: &Value) -> Option<Reviewed> {
    let said = |state: &str| list(people).iter().any(|it| it["state"] == state);
    if said("changes_requested") {
        Some(Reviewed::Refused)
    } else {
        said("approved").then_some(Reviewed::Approved)
    }
}

/// It does not say what somebody may do, and refuses what they may not.
fn can(said: &Value) -> PullCan {
    let open = said["state"] == "OPEN";
    PullCan {
        comment: true,
        edit: open,
        close: open,
        draft: open && said["draft"] != true,
        commits: true,
        ..PullCan::default()
    }
}

fn commit(said: &Value) -> Option<PullCommit> {
    let author = &said["author"];
    let known = name(&author["user"]);
    // Without an account there is only what Git knows, such as `Ana <ana@a.example>`.
    let raw = author["raw"].as_str().and_then(|it| it.split(" <").next()).unwrap_or_default();
    Some(PullCommit {
        id: said["hash"].as_str()?.to_owned(),
        title: text(&said["message"]).lines().next().unwrap_or_default().to_owned(),
        author: if known.is_empty() { raw.to_owned() } else { known },
        at: instant(&said["date"]).unwrap_or_default(),
        ..PullCommit::default()
    })
}

fn status(said: &Value) -> Option<Check> {
    let names = [&said["name"], &said["key"]];
    Some(Check {
        name: names.into_iter().filter_map(Value::as_str).find(|it| !it.is_empty())?.to_owned(),
        state: match said["state"].as_str()? {
            "SUCCESSFUL" => CheckState::Passed,
            "INPROGRESS" => CheckState::Pending,
            _ => CheckState::Failed,
        },
        url: said["url"].as_str().filter(|it| it.starts_with("https://")).map(str::to_owned),
        exact: (said["state"] == "STOPPED").then_some(CheckEnd::Cancelled),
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

/// It does not say beforehand whether a rule of the branch stops the merge.
fn merge_box(said: &Value, checks: &[Check], conflicts: Option<bool>) -> MergeBox {
    let unhappy = checks.iter().any(|it| it.state != CheckState::Passed);
    let allowed = |way: &str| match said["destination"]["branch"]["merge_strategies"].as_array() {
        Some(ways) => ways.iter().any(|it| it == way),
        None => true,
    };
    let ways = [
        (Merging::Merge, "merge_commit"),
        (Merging::Squash, "squash"),
        (Merging::Rebase, "rebase_fast_forward"),
    ];
    MergeBox {
        state: match conflicts {
            _ if said["draft"] == true => MergeState::Draft,
            Some(true) => MergeState::Conflicts,
            None => MergeState::Unknown,
            _ if unhappy => MergeState::Unstable,
            _ => MergeState::Clean,
        },
        ways: ways.into_iter().filter(|it| allowed(it.1)).map(|it| it.0).collect(),
        auto: None,
        can_auto: false,
        can_update: false,
        behind: None,
        can_rebase: false,
        queued: said["queued"] == true,
        dropped: None,
        deletes_branch: said["close_source_branch"] == true,
        foreign: said["source"]["repository"]["full_name"] != said["destination"]["repository"]["full_name"],
    }
}

fn remark(said: &Value) -> Option<Remark> {
    let body = long(&said["content"]["raw"]);
    if said["deleted"] == true || said["pending"] == true || body.trim().is_empty() {
        return None;
    }
    Some(Remark {
        author: name(&said["user"]),
        at: instant(&said["created_on"]).unwrap_or_default(),
        body,
        on: place(said),
        id: said["id"].as_u64().map(|it| it.to_string()).unwrap_or_default(),
        url: said["links"]["html"]["href"]
            .as_str()
            .filter(|it| it.starts_with("https://"))
            .map(str::to_owned),
        ..Remark::default()
    })
}

fn vote(said: &Value) -> Option<Remark> {
    let review = match said["state"].as_str()? {
        "approved" => Reviewed::Approved,
        "changes_requested" => Reviewed::Refused,
        _ => return None,
    };
    let at = instant(&said["participated_on"]).unwrap_or_default();
    Some(Remark { author: name(&said["user"]), at, review: Some(review), reviews: true, ..Remark::default() })
}

fn place(said: &Value) -> Option<(String, u32)> {
    let place = &said["inline"];
    let line = place["to"].as_u64().or_else(|| place["from"].as_u64())?;
    Some((place["path"].as_str()?.to_owned(), line.try_into().ok()?))
}

/// An answer names only the remark it answers, which may be an answer too.
fn discussions(number: u64, talk: &[Value]) -> Vec<Discussion> {
    let above: HashMap<u64, u64> =
        talk.iter().filter_map(|it| Some((it["id"].as_u64()?, it["parent"]["id"].as_u64()?))).collect();
    let first = |id: u64| {
        let (mut id, mut seen) = (id, HashSet::new());
        while let Some(next) = above.get(&id).filter(|_| seen.insert(id)) {
            id = *next;
        }
        id
    };
    let mut all: Vec<Discussion> = talk
        .iter()
        .filter(|it| it["parent"]["id"].is_null())
        .filter_map(|it| {
            let (path, line) = place(it)?;
            Some(Discussion {
                id: format!("{number}/{}", it["id"].as_u64()?),
                path,
                line,
                removed: it["inline"]["to"].is_null(),
                settled: it["resolution"].is_object(),
                outdated: it["inline"]["outdated"] == true,
                remarks: Vec::new(),
            })
        })
        .collect();
    for it in talk {
        let Some((id, remark)) = it["id"].as_u64().zip(remark(it)) else { continue };
        let id = format!("{number}/{}", first(id));
        if let Some(it) = all.iter_mut().find(|it| it.id == id) {
            it.remarks.push(Remark { on: Some((it.path.clone(), it.line)), ..remark });
        }
    }
    all.retain(|it| !it.remarks.is_empty());
    for it in &mut all {
        it.remarks.sort_by_key(|it| it.at);
    }
    all.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    all
}
