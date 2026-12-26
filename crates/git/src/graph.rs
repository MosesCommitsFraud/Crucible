//! All branches of a repository with their commits, and how each stands to the usual one.
//!
//! Git is asked a fixed number of times, however many branches there are: for the branches, for the commits of all of
//! them, and once for the lines of all. What lies between a branch and the usual one is counted here.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::io::{Seek, Write};
use std::path::Path;

use anyhow::Result;

use crate::history::{FORMAT, listed};
use crate::outgoing::Known;
use crate::running::finished;
use crate::{Logged, done, git, run, text};

/// Those with the latest commits are looked at, besides the usual one and the one that is checked out.
const BRANCHES: usize = 100;
/// So many commits of all branches together are read to count with.
const READ: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Graph {
    /// The newest first, but none before those that follow on it.
    pub commits: Vec<Logged>,
    /// There are older ones.
    pub more: bool,
    /// The usual one first, then those with the latest commits.
    pub branches: Vec<Branched>,
}

/// A branch, and how it stands to the usual one. What lies too far back to be counted is `None`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Branched {
    /// As it is known here, such as `main`, or `origin/main` for one of a server.
    pub name: String,
    pub tip: String,
    /// When its last commit was made, in seconds since 1970.
    pub at: u64,
    /// It is one of a server, and none here is at the same commit.
    pub server: bool,
    /// It is checked out in the folder.
    pub here: bool,
    /// It is the one that the others are compared to.
    pub usual: bool,
    /// The newest commit that the usual one has too.
    pub base: Option<String>,
    /// How many commits it has that the usual one lacks, and the other way round.
    pub ahead: Option<usize>,
    pub behind: Option<usize>,
    /// The lines that its changes since `base` add and remove.
    pub lines: Option<(usize, usize)>,
}

/// At most `most` commits of all branches, and the branches, with their `lines` if that is asked for, which takes
/// longer than all the rest. A repository without commits has none.
pub async fn graph(folder: &Path, most: usize, lines: bool) -> Result<Graph> {
    const REFS: &str = "--format=%(refname)%09%(symref)%09%(objectname)%09%(committerdate:unix)%09%(HEAD)";
    let refs = ["for-each-ref", "--sort=-committerdate", REFS, "refs/heads", "refs/remotes"];
    let head = ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"];
    let (refs, head) = tokio::try_join!(run(folder, refs), run(folder, head))?;
    let said = String::from_utf8_lossy(&refs.stdout).into_owned();
    done(refs)?;
    let mut branches = chosen(&said);
    let mut tips: Vec<String> = branches.iter().map(|it| it.tip.clone()).collect();
    tips.extend(head.status.success().then(|| text(&head.stdout)));
    if tips.is_empty() {
        return Ok(Graph::default());
    }
    tips.push("--".to_owned());
    // Far more are counted than shown, and Git is quicker if it need not say much about them.
    let (newest, read) = (format!("--max-count={}", most + 1), format!("--max-count={READ}"));
    let shown = ["log", "--no-show-signature", FORMAT, &newest].map(str::to_owned);
    let counted = ["rev-list", "--parents", &read].map(str::to_owned);
    let (log, all) = tokio::try_join!(
        run(folder, shown.into_iter().chain(tips.iter().cloned())),
        run(folder, counted.into_iter().chain(tips.iter().cloned())),
    )?;
    let mut commits = listed(&log.stdout);
    done(log)?;
    let more = commits.len() > most;
    commits.truncate(most);
    let said = text(&all.stdout);
    done(all)?;
    count_all(&Walk::read(&said), &mut branches);
    // One of a server that adds nothing is over, or was never begun.
    branches.retain(|it| !it.server || it.usual || it.ahead != Some(0));
    // Without them the rest still says something.
    if lines && let Err(error) = count_lines(folder, &mut branches).await {
        log::warn!("the lines of the branches were not counted: {error:#}");
    }
    Ok(Graph { commits: sorted(commits), more, branches })
}

/// The branches to look at, out of what Git said of each, the latest first.
fn chosen(said: &str) -> Vec<Branched> {
    let lines = || said.lines().map(|it| it.split('\t').collect::<Vec<_>>()).filter(|it| it.len() == 5);
    let names: String = lines().map(|it| format!("{}\t{}\n", it[0], it[1])).collect();
    let known = Known::read(&names);
    let all: Vec<Branched> = lines()
        .filter(|it| it[1].is_empty())
        .filter_map(|it| {
            let own = it[0].strip_prefix("refs/heads/");
            Some(Branched {
                name: own.or_else(|| it[0].strip_prefix("refs/remotes/"))?.to_owned(),
                tip: it[2].to_owned(),
                at: it[3].parse().unwrap_or(0),
                server: own.is_none(),
                here: it[4] == "*",
                ..Branched::default()
            })
        })
        .collect();
    let find = |name: &str, server: bool| all.iter().position(|it| it.server == server && it.name == name);
    let usual = known
        .usual("origin")
        .and_then(|it| find(&format!("origin/{it}"), true))
        .or_else(|| ["main", "master"].iter().find_map(|it| find(it, false)))
        .or_else(|| all.iter().position(|it| it.here))
        .or_else(|| (!all.is_empty()).then_some(0));
    let own: HashSet<&str> = all.iter().filter(|it| !it.server).map(|it| it.tip.as_str()).collect();
    let mut seen = HashSet::new();
    let mut found: Vec<Branched> =
        usual.map(|at| Branched { usual: true, ..all[at].clone() }).into_iter().collect();
    for (at, it) in all.iter().enumerate() {
        // Those of a server count only once, and not if one here is at the same commit.
        let again = it.server && (own.contains(it.tip.as_str()) || !seen.insert(it.tip.as_str()));
        if Some(at) != usual && (it.here || !again && found.len() < BRANCHES) {
            found.push(it.clone());
        }
    }
    found
}

/// The same with each before those it follows on. Git goes by the time alone, so that it need not read all, and the
/// clocks of two computers differ.
fn sorted(commits: Vec<Logged>) -> Vec<Logged> {
    let walk =
        Walk::of(commits.iter().map(|it| (it.id.as_str(), it.parents.iter().map(String::as_str).collect())));
    let order = walk.order();
    let mut commits: Vec<_> = commits.into_iter().map(Some).collect();
    order.into_iter().filter_map(|it| commits[it].take()).collect()
}

/// Commits and what they follow on.
struct Walk<'a> {
    ids: Vec<&'a str>,
    at: HashMap<&'a str, usize>,
    /// Where the parents of each stand, `None` for one that was not read.
    parents: Vec<Vec<Option<usize>>>,
}

impl<'a> Walk<'a> {
    fn of(all: impl Iterator<Item = (&'a str, Vec<&'a str>)>) -> Self {
        let (ids, parents): (Vec<_>, Vec<_>) = all.unzip();
        let at: HashMap<_, _> = ids.iter().enumerate().map(|(at, it)| (*it, at)).collect();
        let place = |all: Vec<&str>| all.into_iter().map(|it| at.get(it).copied()).collect();
        let parents = parents.into_iter().map(place).collect();
        Self { ids, at, parents }
    }

    /// Lines with a commit and its parents each.
    fn read(said: &'a str) -> Self {
        Self::of(said.lines().filter_map(|it| {
            let mut ids = it.split(' ');
            Some((ids.next()?, ids.collect()))
        }))
    }

    /// Each before its parents, and otherwise as they were.
    fn order(&self) -> Vec<usize> {
        let mut children = vec![0_usize; self.ids.len()];
        self.parents.iter().flatten().flatten().for_each(|it| children[*it] += 1);
        let free = (0..self.ids.len()).filter(|it| children[*it] == 0).map(Reverse);
        let mut free: BinaryHeap<_> = free.collect();
        let mut order = Vec::with_capacity(self.ids.len());
        while let Some(Reverse(next)) = free.pop() {
            order.push(next);
            for parent in self.parents[next].iter().flatten() {
                children[*parent] -= 1;
                if children[*parent] == 0 {
                    free.push(Reverse(*parent));
                }
            }
        }
        order
    }
}

fn count_all(walk: &Walk, branches: &mut [Branched]) {
    let order = walk.order();
    // All that a branch has. Each comes before its parents, so that one pass is enough.
    let reach = |tip: &str| {
        let mut has = vec![false; walk.ids.len()];
        has[*walk.at.get(tip)?] = true;
        for it in &order {
            if has[*it] {
                walk.parents[*it].iter().flatten().for_each(|it| has[*it] = true);
            }
        }
        Some(has)
    };
    let Some(usual) = branches.iter().find(|it| it.usual).and_then(|it| reach(&it.tip)) else { return };
    for branch in branches {
        let Some(own) = reach(&branch.tip) else { continue };
        // How many only the first has, unless some of them may not have been read.
        let only = |one: &[bool], other: &[bool]| {
            let mut only = (0..walk.ids.len()).filter(|it| one[*it] && !other[*it]);
            only.try_fold(0, |sum, it| walk.parents[it].iter().all(Option::is_some).then_some(sum + 1))
        };
        (branch.ahead, branch.behind) = (only(&own, &usual), only(&usual, &own));
        let both = order.iter().find(|it| own[**it] && usual[**it]);
        branch.base = both.filter(|_| branch.ahead.is_some()).map(|it| walk.ids[*it].to_owned());
    }
}

async fn count_lines(folder: &Path, branches: &mut [Branched]) -> Result<()> {
    let mut asked = tempfile::tempfile()?;
    let mut any = false;
    for it in branches.iter_mut().filter(|it| it.ahead.is_some()) {
        let Some(base) = it.base.as_ref().filter(|base| **base != it.tip) else {
            it.lines = it.base.is_some().then_some((0, 0));
            continue;
        };
        // The second is taken for the parent of the first.
        writeln!(asked, "{} {base}", it.tip)?;
        any = true;
    }
    if !any {
        return Ok(());
    }
    asked.rewind()?;
    let mut command = git(folder);
    command.args(["diff-tree", "--stdin", "-r", "--always", "--shortstat", "--find-renames"]);
    command.args(["--no-ext-diff", "--no-textconv"]);
    // Files that only the server has are not worth the wait.
    command.env("GIT_NO_LAZY_FETCH", "1").stdin(asked);
    let output = finished(command).await?;
    let said = text(&output.stdout);
    done(output)?;
    let lines = shortstats(&said);
    for it in branches.iter_mut().filter(|it| it.lines.is_none() && it.base.is_some()) {
        it.lines = lines.get(it.tip.as_str()).copied();
    }
    Ok(())
}

/// The lines added and removed by each commit.
fn shortstats(said: &str) -> HashMap<&str, (usize, usize)> {
    let mut found = HashMap::new();
    let mut last = "";
    for line in said.lines().filter(|it| !it.trim().is_empty()) {
        if !line.starts_with(' ') {
            last = line.split(' ').next().unwrap_or_default();
            found.insert(last, (0, 0));
            continue;
        }
        let count = |what: &str| {
            let part = line.split(',').find(|it| it.contains(what))?;
            part.split_whitespace().next()?.parse().ok()
        };
        found.insert(last, (count("insertion").unwrap_or(0), count("deletion").unwrap_or(0)));
    }
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::tests::{repository_in, say};

    async fn commit(root: &Path, file: &str, content: &str, title: &str) -> String {
        std::fs::write(root.join(file), content).unwrap();
        say(root, &["add", file]).await;
        say(root, &["commit", "--quiet", "--message", title]).await;
        say(root, &["rev-parse", "HEAD"]).await
    }

    #[tokio::test]
    async fn branches_stand_where_they_left_the_usual_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(graph(root, 50, true).await.is_err());
        say(root, &["init", "--quiet", "--initial-branch", "main"]).await;
        assert_eq!(graph(root, 50, true).await.unwrap(), Graph::default());
        repository_in(root).await;
        let first = say(root, &["rev-parse", "HEAD"]).await;
        say(root, &["switch", "--quiet", "--create", "one"]).await;
        commit(root, "a", "1\n2\n", "a").await;
        let one = commit(root, "a", "1\n3\n4\n", "b").await;
        say(root, &["switch", "--quiet", "--create", "on-one"]).await;
        let stacked = commit(root, "b", "1\n", "c").await;
        say(root, &["switch", "--quiet", "main"]).await;
        let second = commit(root, "file", "two", "second").await;
        // A server that is behind, with one branch of its own and one that is here too.
        for (name, id) in [("main", &first), ("theirs", &second), ("one", &one)] {
            say(root, &["update-ref", &format!("refs/remotes/away/{name}"), id]).await;
        }
        // What the user has set must not matter.
        for (name, value) in
            [("log.showSignature", "true"), ("diff.renames", "false"), ("color.ui", "always")]
        {
            say(root, &["config", name, value]).await;
        }

        let found = graph(root, 50, true).await.unwrap();
        assert!(!found.more && found.commits.len() == 5);
        let place = |id: &str| found.commits.iter().position(|it| it.id == id).unwrap();
        assert!(
            place(&stacked) < place(&one) && place(&one) < place(&first) && place(&second) < place(&first)
        );
        let main = &found.branches[0];
        assert!(main.usual && main.here && main.name == "main" && main.ahead == Some(0));
        let names: HashSet<_> = found.branches.iter().map(|it| it.name.as_str()).collect();
        assert_eq!(names, HashSet::from(["main", "one", "on-one"]));
        let of = |name: &str| found.branches.iter().find(|it| it.name == name).unwrap();
        assert_eq!((of("one").ahead, of("one").behind, of("one").lines), (Some(2), Some(1), Some((3, 0))));
        assert_eq!((of("on-one").ahead, of("on-one").lines), (Some(3), Some((4, 0))));
        assert_eq!(of("one").base.as_deref(), Some(first.as_str()));

        let cut = graph(root, 2, true).await.unwrap();
        assert!(cut.more && cut.commits.len() == 2 && cut.branches == found.branches);

        // With a usual branch on the server, that one counts, and what is checked out may be no branch.
        say(root, &["update-ref", "refs/remotes/origin/trunk", &second]).await;
        say(root, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/trunk"]).await;
        say(root, &["checkout", "--quiet", "--detach", &first]).await;
        let loose = commit(root, "d", "1\n", "loose").await;
        let found = graph(root, 50, true).await.unwrap();
        assert!(found.branches[0].name == "origin/trunk" && found.branches[0].server);
        assert!(found.commits.iter().any(|it| it.id == loose) && !found.branches.iter().any(|it| it.here));
    }

    fn logged(id: &str, parents: &[&str]) -> Logged {
        Logged {
            id: id.into(),
            title: String::new(),
            author: String::new(),
            at: 0,
            refs: Vec::new(),
            tags: Vec::new(),
            parents: parents.iter().map(|it| (*it).to_owned()).collect(),
        }
    }

    #[test]
    fn a_wrong_clock_puts_no_commit_after_what_it_follows_on() {
        let said = vec![logged("a", &[]), logged("c", &["b"]), logged("x", &["a"]), logged("b", &["a"])];
        let ids: Vec<_> = sorted(said).into_iter().map(|it| it.id).collect();
        assert_eq!(ids, ["c", "x", "b", "a"]);
    }

    #[test]
    fn what_was_not_read_is_not_counted() {
        let branch = |name: &str, usual| Branched {
            name: name.into(),
            tip: name.into(),
            usual,
            ..Branched::default()
        };
        // The parent of `old` was not read, so nobody knows where it left.
        let walk = Walk::read("m n\nx n\nn o\nold p");
        let mut all = [branch("m", true), branch("x", false), branch("old", false), branch("gone", false)];
        count_all(&walk, &mut all);
        assert_eq!((all[1].ahead, all[1].behind, all[1].base.as_deref()), (Some(1), Some(1), Some("n")));
        assert_eq!((all[2].ahead, all[2].behind, all[2].base.as_deref()), (None, None, None));
        assert_eq!((all[3].ahead, all[3].base.as_deref()), (None, None));
    }

    #[tokio::test]
    #[ignore = "measures the repository in CRUCIBLE_GRAPH_OF"]
    async fn how_long_it_takes() {
        let folder = std::env::var("CRUCIBLE_GRAPH_OF").unwrap();
        for lines in [false, false, false, false, false, false, true, true] {
            let start = std::time::Instant::now();
            let found = graph(Path::new(&folder), 500, lines).await.unwrap();
            println!(
                "lines {lines} {:?}: {} commits, {} branches",
                start.elapsed(),
                found.commits.len(),
                found.branches.len()
            );
        }
    }
}
