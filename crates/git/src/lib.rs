//! Working copies of a repository. Everything goes through the installed Git, so the user's hooks, settings
//! and sign-ins apply as they do in a terminal.

mod blame;
mod clone;
mod comparing;
mod credits;
mod handover;
mod history;
mod hooks;
mod naming;
mod outgoing;
mod picking;
mod remotes;
mod revision;
mod search;
mod steps;
mod study;
mod summary;
mod sync;
mod template;

use std::collections::{BTreeSet, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};

use anyhow::{Context, Result, bail, ensure};
use tempfile::TempDir;
use tokio::process::Command;

pub use blame::{Chunk, blame};
pub use clone::{clone, create, init, reach};
pub use comparing::{Base, Beyond, base, beyond_base};
pub use credits::{credits_agent, without_credits};
pub use handover::{Packed, pack, unpack};
pub use history::{Logged, history};
pub use hooks::{Ear, Heard, nobody};
pub use naming::{drop_branch, free_name, has_branch, rename};
pub use outgoing::{
    Commit, Outgoing, beyond, branch, commit_all, fit_to_push, origin, outgoing, push, push_first,
};
pub use picking::{Touched, commit_some, touched};
pub use remotes::{add_remote, remotes};
pub use revision::{Kind, Named, file_at, files_at, names, resolve};
pub use search::{Line, Strictly, search};
pub use steps::{Step, go_back, steps};
pub use study::{Differing, Part, Study, Wanted, find};
pub use summary::{Summary, branch_summary, recent_titles, uncommitted_summary};
pub use sync::{Tracking, bring, catch_up, fetch, forward, server_tip, sync, take_branch, tracking};
pub use template::pull_template;

/// The branch a folder is on, if it belongs to a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repository {
    /// `None` while no branch is checked out.
    pub branch: Option<String>,
    /// Its own branches and those last seen on servers, such as `origin/main`, the latest commits first.
    pub branches: Vec<String>,
    /// The servers some of them were seen on.
    pub servers: Vec<String>,
    /// The branch that `origin` has as its usual one.
    pub usual: Option<String>,
    /// The folder in it that was asked about, empty if that is all of it.
    pub within: String,
}

/// More branches than this are of no help to anyone who looks for one.
const BRANCHES: &str = "--count=500";

/// The repository `folder` belongs to, or `None` if there is none with at least one commit.
pub async fn repository(folder: &Path) -> Result<Option<Repository>> {
    if !run(folder, ["rev-parse", "--verify", "--quiet", "HEAD^{commit}"]).await?.status.success() {
        return Ok(None);
    }
    let head = run(folder, ["symbolic-ref", "--quiet", "--short", "HEAD"]).await?;
    let branch = head.status.success().then(|| text(&head.stdout));
    let format = "--format=%(refname)%09%(symref)";
    let list = ["for-each-ref", "--sort=-committerdate", BRANCHES, format, "refs/heads", "refs/remotes"];
    let list = run(folder, list).await?;
    let names = text(&list.stdout);
    done(list)?;
    let name = |line: &str| {
        // What a server is on is only another name for one of the others.
        let name =
            line.split_once('\t').map_or(Some(line), |(name, other)| other.is_empty().then_some(name))?;
        Some(name.strip_prefix("refs/heads/").or(name.strip_prefix("refs/remotes/"))?.to_owned())
    };
    let mut branches: Vec<String> = Vec::new();
    for name in names.lines().filter_map(name) {
        if !branches.contains(&name) {
            branches.push(name);
        }
    }
    let usual = |line| str::strip_prefix(line, "refs/remotes/origin/HEAD\trefs/remotes/origin/");
    let usual = names.lines().find_map(usual).map(str::to_owned);
    let servers = text(&run(folder, ["remote"]).await?.stdout).lines().map(str::to_owned).collect();
    let within = text(&run(folder, ["rev-parse", "--show-prefix"]).await?.stdout);
    let within = within.trim_end_matches('/').to_owned();
    Ok(Some(Repository { branch, branches, servers, usual, within }))
}

/// Checks out one of the [`Repository::branches`]. One of a server gets a branch here that follows it, unless
/// there is one already. With `create` it is a new branch at the commit that is checked out. Files that are
/// changed here stay as they are, and Git refuses where they are in the way.
pub async fn switch(folder: &Path, branch: &str, create: bool) -> Result<()> {
    let there = async |name: String| {
        let found = run(folder, ["show-ref", "--verify", "--quiet", name.as_str()]).await?;
        anyhow::Ok(found.status.success())
    };
    // Git would read it as an option.
    anyhow::ensure!(!branch.starts_with('-'), "there is no branch {branch}");
    if create {
        return done(run(folder, ["switch", "--quiet", "--create", branch]).await?);
    }
    if there(format!("refs/heads/{branch}")).await? || !there(format!("refs/remotes/{branch}")).await? {
        return done(run(folder, ["switch", "--quiet", "--no-guess", branch]).await?);
    }
    let remotes = text(&run(folder, ["remote"]).await?.stdout);
    // A server's name may hold a slash too.
    let own = remotes.lines().find_map(|it| branch.strip_prefix(it)?.strip_prefix('/')).unwrap_or(branch);
    if there(format!("refs/heads/{own}")).await? {
        return done(run(folder, ["switch", "--quiet", "--no-guess", own]).await?);
    }
    done(run(folder, ["switch", "--quiet", "--track", "--create", own, branch]).await?)
}

/// The commit of one of the [`Repository::branches`], if there still is such a branch.
async fn tip(repository: &Path, branch: &str) -> Result<Option<String>> {
    for kind in ["heads", "remotes"] {
        let name = format!("refs/{kind}/{branch}^{{commit}}");
        let found = run(repository, ["rev-parse", "--verify", "--quiet", &name]).await?;
        if found.status.success() {
            return Ok(Some(text(&found.stdout)));
        }
    }
    Ok(None)
}

/// `name` itself, if it is the whole name of a commit that is there.
async fn commit(repository: &Path, name: &str) -> Result<Option<String>> {
    if !matches!(name.len(), 40 | 64) || !name.bytes().all(|it| it.is_ascii_hexdigit()) {
        return Ok(None);
    }
    let found = run(repository, ["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")]).await?;
    Ok(found.status.success().then(|| text(&found.stdout)))
}

/// What Git itself locks a worktree with while it makes one.
const UNFINISHED: &str = "initializing";

/// Whether Git was interrupted while it made the worktree in `folder`. Until it is done, it says so in the
/// repository.
pub fn half_made(folder: &Path) -> bool {
    let read = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
    let Ok(mut inside) = folder.read_dir() else { return false };
    if inside.next().is_none() {
        return true;
    }
    own_folder(folder).is_some_and(|it| read(&it.join("locked")).trim() == UNFINISHED)
}

/// Where the repository keeps what belongs to the worktree in `folder` alone. `None` if it is no worktree.
pub fn own_folder(folder: &Path) -> Option<PathBuf> {
    let link = std::fs::read_to_string(folder.join(".git")).ok()?;
    Some(folder.join(link.strip_prefix("gitdir:")?.trim()))
}

/// Checks `branch` out in a new folder, or in one where that was interrupted. A branch that does not exist yet
/// starts at the branch or the whole commit `base`, or without one at what `repository` is on.
pub async fn add_worktree(repository: &Path, folder: &Path, branch: &str, base: Option<&str>) -> Result<()> {
    make_worktree(repository, folder, branch, base, None).await
}

/// Like [`add_worktree`], but a new branch starts where the checkpoint `name` was made, and the worktree has the
/// files from then, also those that were not committed.
pub async fn add_worktree_from(repository: &Path, folder: &Path, branch: &str, name: &str) -> Result<()> {
    make_worktree(repository, folder, branch, None, Some(name)).await
}

async fn make_worktree(
    repository: &Path,
    folder: &Path,
    branch: &str,
    base: Option<&str>,
    kept: Option<&str>,
) -> Result<()> {
    let name = format!("refs/heads/{branch}");
    if !run(repository, ["check-ref-format", &name]).await?.status.success() {
        bail!("\"{branch}\" cannot be the name of a branch");
    }
    if let Some(parent) = folder.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("could not create {}", parent.display()))?;
    }
    if half_made(folder) && folder.join(".git").exists() {
        // Nobody has worked in there yet. Asked twice, Git also removes what is locked.
        let mut arguments: Vec<&OsStr> = ["worktree", "remove", "--force", "--force"].map(OsStr::new).into();
        arguments.push(folder.as_os_str());
        done(run(repository, arguments).await?)?;
    }
    let known = run(repository, ["show-ref", "--verify", "--quiet", &name]).await?.status.success();
    // A folder that was deleted by hand is still registered. `--force` replaces that entry, but never takes a
    // folder that exists or a branch that is in use elsewhere, which is checked first.
    if known && let Some(other) = checked_out(repository, &name).await?.filter(|it| Path::new(it).exists()) {
        bail!("the branch \"{branch}\" is already used in {other}");
    }
    let (start, kept) = match (base, kept) {
        (_, Some(kept)) => {
            let then = run(repository, ["rev-parse", "--verify", "--quiet", &format!("{kept}^1")]).await?;
            let then = then.status.success().then(|| text(&then.stdout));
            if known {
                // Once there are commits on the branch, they are what counts.
                let kept = (then.is_some() && then == tip(repository, branch).await?).then_some(kept);
                (String::new(), kept)
            } else {
                (then.context("the files from back then are no longer kept")?, Some(kept))
            }
        }
        (Some(base), None) if !known => {
            let tip = match tip(repository, base).await? {
                Some(it) => Some(it),
                None => commit(repository, base).await?,
            };
            (tip.with_context(|| format!("there is no branch \"{base}\""))?, None)
        }
        _ => ("HEAD".into(), None),
    };
    let place = folder.as_os_str();
    let mut arguments: Vec<&OsStr> = ["worktree", "add", "--quiet", "--force"].map(OsStr::new).into();
    if kept.is_some() {
        // Until the files are there too, it is only half made.
        arguments.extend(["--lock", "--reason", UNFINISHED].map(OsStr::new));
    }
    if known {
        arguments.extend([place, branch.as_ref()]);
    } else {
        arguments.extend(["--no-track".as_ref(), "-b".as_ref(), branch.as_ref(), place, start.as_ref()]);
    }
    done(run(repository, arguments).await?)?;
    if let Some(kept) = kept {
        replace(folder, "HEAD", kept).await?;
        if let Some(index) = staged(folder, kept).await? {
            stage(folder, &index).await?;
        }
        done(run(repository, ["worktree".as_ref(), "unlock".as_ref(), place]).await?)?;
    }
    Ok(())
}

/// What would be lost with this worktree: files that are not committed, also ignored ones such as `.env`, and
/// commits that no branch has. Empty if nothing would.
pub async fn unsaved(folder: &Path) -> Result<Vec<String>> {
    let files = status(folder).await?.into_iter().map(|it| it.1);
    Ok(files.chain(on_no_branch(folder).await?).collect())
}

/// Like [`status`], for the repositories inside this one that belong to it, whose files Git only sums up. Their commits
/// that no server has go with the worktree too, as it has copies of its own.
async fn inside(folder: &Path) -> Result<(Vec<(String, String)>, Vec<String>)> {
    const LOOK: &str = r#"echo ">$displaypath"; git status --porcelain=v1 --ignored --no-renames;
        git rev-list --branches HEAD --not --remotes --tags"#;
    let (mut files, mut commits) = (Vec::new(), Vec::new());
    if !folder.join(".gitmodules").exists() {
        return Ok((files, commits));
    }
    let output = run(folder, ["submodule", "foreach", "--quiet", "--recursive", LOOK]).await?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    done(output)?;
    let mut place = String::new();
    for line in said.lines() {
        if let Some(path) = line.strip_prefix('>') {
            place = path.to_owned();
        } else if matches!(line.len(), 40 | 64) && line.bytes().all(|it| it.is_ascii_hexdigit()) {
            commits.push(format!("commit {line} in {place}"));
        } else if let (Some(state), Some(path)) = (line.get(..2), line.get(3..)) {
            files.push((state.to_owned(), format!("{place}/{}", path.trim_matches('"'))));
        }
    }
    Ok((files, commits))
}

/// What no commit has, each with two letters for its state.
async fn status(folder: &Path) -> Result<Vec<(String, String)>> {
    let output = run(folder, ["status", "--porcelain=v1", "-z", "--ignored", "--no-renames"]).await?;
    let files = String::from_utf8_lossy(&output.stdout).into_owned();
    done(output)?;
    let entries = files.split('\0').filter_map(|it| Some((it.get(..2)?.to_owned(), it.get(3..)?.to_owned())));
    Ok(entries.chain(inside(folder).await?.0).collect())
}

async fn on_no_branch(folder: &Path) -> Result<Vec<String>> {
    let lost = run(folder, ["rev-list", "HEAD", "--not", "--branches", "--remotes", "--tags"]).await?;
    let commits = text(&lost.stdout).lines().map(|it| format!("commit {it}")).collect();
    done(lost)?;
    let commits: Vec<String> = commits;
    Ok(commits.into_iter().chain(inside(folder).await?.1).collect())
}

/// Which files keep a worktree from being removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeping {
    /// All that no commit has, except packages that can be fetched again.
    Any,
    /// Not those that Git ignores.
    Changes,
    /// Only those that Git knows.
    Tracked,
}

/// Like [`unsaved`], but files that do not matter to the user are left out.
pub async fn unsaved_but(folder: &Path, keeping: Keeping) -> Result<Vec<String>> {
    let matters = |state: &str, path: &str| match keeping {
        Keeping::Any => !path.split('/').any(|it| it == "node_modules"),
        Keeping::Changes => state != "!!",
        Keeping::Tracked => !matches!(state, "!!" | "??"),
    };
    let mut unsaved = status(folder).await?;
    unsaved.retain(|(state, path)| matters(state, path));
    Ok(unsaved.into_iter().map(|it| it.1).chain(on_no_branch(folder).await?).collect())
}

/// Whether nothing was committed in a worktree that is not where work on it began anyway: at the branch `base`, at
/// what `repository` is on, or at the main branch of the server.
pub async fn adds_nothing(repository: &Path, folder: &Path, base: Option<&str>) -> Result<bool> {
    let mut known: Vec<String> = Vec::new();
    if let Some(base) = base {
        known.extend(tip(repository, base).await?);
    }
    for name in ["HEAD", "refs/remotes/origin/HEAD"] {
        let found =
            run(repository, ["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")]).await?;
        known.extend(found.status.success().then(|| text(&found.stdout)));
    }
    let arguments = ["rev-list", "--max-count=1", "HEAD", "--not"].map(str::to_owned);
    let beyond = run(folder, arguments.into_iter().chain(known)).await?;
    let nothing = text(&beyond.stdout).is_empty();
    done(beyond)?;
    Ok(nothing)
}

/// The commit a folder is on.
pub async fn head(folder: &Path) -> Result<Option<String>> {
    let found = run(folder, ["rev-parse", "--verify", "--quiet", "HEAD"]).await?;
    Ok(found.status.success().then(|| text(&found.stdout)))
}

/// All files of a folder that Git does not ignore, sorted, or `None` if it is in no repository.
pub async fn files(folder: &Path) -> Result<Option<Vec<String>>> {
    if !run(folder, ["rev-parse", "--git-dir"]).await?.status.success() {
        return Ok(None);
    }
    let list = async |kinds: &[&str]| {
        let output = run(folder, ["ls-files", "-z", "--exclude-standard"].iter().chain(kinds)).await?;
        let names = String::from_utf8_lossy(&output.stdout).into_owned();
        done(output)?;
        anyhow::Ok(names.split_terminator('\0').map(str::to_owned).collect::<BTreeSet<_>>())
    };
    let mut found = list(&["--cached", "--others"]).await?;
    for gone in list(&["--deleted"]).await? {
        found.remove(&gone);
    }
    Ok(Some(found.into_iter().collect()))
}

/// The files of a folder that Git ignores, sorted. Folders that it ignores as a whole are left out, since what is in
/// them can be made again. So are folders that it knows nothing of yet.
pub async fn ignored_files(folder: &Path) -> Result<Vec<String>> {
    let kinds = ["--others", "--ignored", "--exclude-standard", "--directory", "--no-empty-directory", "-z"];
    let output = run(folder, ["ls-files"].iter().chain(&kinds)).await?;
    let names = String::from_utf8_lossy(&output.stdout).into_owned();
    done(output)?;
    let mut files: Vec<_> =
        names.split_terminator('\0').filter(|it| !it.ends_with('/')).map(str::to_owned).collect();
    files.sort();
    Ok(files)
}

/// Removes a worktree and keeps its branch. Returns what is not saved, and then removes nothing unless
/// `discard` says that it may be lost.
pub async fn remove_worktree(repository: &Path, folder: &Path, discard: bool) -> Result<Vec<String>> {
    if !discard {
        let unsaved = unsaved(folder).await?;
        if !unsaved.is_empty() {
            return Ok(unsaved);
        }
    }
    let mut arguments: Vec<&OsStr> = vec!["worktree".as_ref(), "remove".as_ref()];
    // Git never removes one with other repositories in it on its own. That nothing is lost was looked at above.
    if discard || folder.join(".gitmodules").exists() {
        arguments.push("--force".as_ref());
    }
    arguments.push(folder.as_os_str());
    let link = std::fs::read_to_string(folder.join(".git")).unwrap_or_default();
    let known = link.trim().strip_prefix("gitdir: ").map(|it| folder.join(it));
    let removed = done(run(repository, arguments).await?);
    // Windows keeps what a program still uses, in the folder or in what Git knows about it. Git has agreed by then.
    let began = |it: &str| it.trim_start_matches("git: ").starts_with("error: failed to delete");
    if let (Err(error), Some(known)) = (&removed, known)
        && error.to_string().lines().any(began)
    {
        clone::remove(folder).await?;
        clone::remove(&known).await?;
        return Ok(Vec::new());
    }
    removed.map(|()| Vec::new())
}

/// The same for a worktree whose repository nobody knows any more, or that is gone itself. Without it, nobody can say
/// what is saved, so everything in the folder counts as unsaved.
pub async fn remove_leftover(folder: &Path, discard: bool) -> Result<Vec<String>> {
    // Without its own link, Git would look for a repository around the folder.
    let linked = folder.join(".git").is_file();
    let found = run(folder, ["rev-parse", "--path-format=absolute", "--git-common-dir"]).await?;
    if linked && found.status.success() {
        return remove_worktree(Path::new(&text(&found.stdout)), folder, discard).await;
    }
    if !discard {
        let entries = std::fs::read_dir(folder)?.flatten().map(|it| it.file_name());
        let mut names: Vec<_> = entries.map(|it| it.to_string_lossy().into_owned()).collect();
        names.retain(|it| it != ".git");
        names.sort();
        if !names.is_empty() {
            return Ok(names);
        }
    }
    std::fs::remove_dir_all(folder)
        .with_context(|| format!("could not delete all of {}", folder.display()))?;
    Ok(Vec::new())
}

/// What changed in a folder, as a patch.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub patch: String,
    /// There was more than fits. The patch ends with a whole file.
    pub cut: bool,
}

/// A copy of Git's index to work with, so that the user's own stays as it is.
struct Scratch<'a> {
    folder: &'a Path,
    index: PathBuf,
    /// Where new objects go and where the known ones are, unless they belong in the repository.
    objects: Option<(PathBuf, OsString)>,
    _dir: TempDir,
}

impl<'a> Scratch<'a> {
    async fn new(folder: &'a Path) -> Result<Self> {
        let found = run(folder, ["rev-parse", "--git-path", "index"]).await?;
        let original = folder.join(text(&found.stdout));
        done(found)?;
        let dir = tempfile::tempdir().context("could not make a temporary folder")?;
        let index = dir.path().join("index");
        if original.exists() {
            let copied = || {
                let modified = std::fs::metadata(&original)?.modified()?;
                std::fs::copy(&original, &index)?;
                // Git only looks into a file that changed in the same second if the index is not newer than that.
                std::fs::File::options().write(true).open(&index)?.set_modified(modified)
            };
            copied().context("could not copy Git's index")?;
        }
        Ok(Self { folder, index, objects: None, _dir: dir })
    }

    /// Leaves nothing behind in the repository.
    async fn without_a_trace(mut self) -> Result<Self> {
        let found = run(self.folder, ["rev-parse", "--git-path", "objects"]).await?;
        let known = self.folder.join(text(&found.stdout));
        done(found)?;
        let own = self._dir.path().join("objects");
        std::fs::create_dir(&own).context("could not make a temporary folder")?;
        // A path with the list's own separator in it cannot be handed over. Git then cleans up later.
        self.objects = std::env::join_paths([known]).ok().map(|known| (own, known));
        Ok(self)
    }

    /// Git, working with this copy.
    fn git(&self) -> Command {
        let mut command = git(self.folder);
        command.env("GIT_INDEX_FILE", &self.index);
        if let Some((own, known)) = &self.objects {
            command.env("GIT_OBJECT_DIRECTORY", own).env("GIT_ALTERNATE_OBJECT_DIRECTORIES", known);
        }
        command
    }

    async fn run(&self, arguments: &[&str]) -> Result<Output> {
        let mut command = self.git();
        command.args(arguments);
        finished(command).await
    }

    /// Tells the copy about every file that is not ignored. What Git cannot take, such as a repository without
    /// a commit inside this one, is left out.
    async fn add(&self) -> Result<()> {
        self.run(&["add", "--all", "--ignore-errors", "--", "."]).await.map(drop)
    }

    /// Gives the files in the folder the content of this copy. They were kept under `before`, and only those at
    /// `paths` differ from it.
    async fn apply(&self, before: &str, paths: &[String]) -> Result<()> {
        let tree = self.run(&["write-tree"]).await?;
        let wanted = text(&tree.stdout);
        done(tree)?;
        replace(self.folder, before, &wanted).await?;
        let mut unstage: Vec<String> = ["reset", "--quiet", "--"].map(String::from).into();
        unstage.extend(paths.iter().map(|it| at(it)));
        done(run(self.folder, &unstage).await?)
    }

    /// `range` is two commits, or `--cached` and the commit to compare this copy with.
    async fn diff(&self, range: &[&str], limit: usize, ignore_space: bool) -> Result<Changes> {
        let patch = async |context: &str| {
            // The user's settings for diffs are meant for people, not for a program that reads them.
            let mut arguments = vec![
                "-c",
                "core.quotePath=false",
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--find-renames",
                "--src-prefix=a/",
                "--dst-prefix=b/",
                context,
            ];
            arguments.extend(ignore_space.then_some("--ignore-all-space"));
            arguments.extend(range);
            arguments.extend(["--", "."]);
            let output = self.run(&arguments).await?;
            let patch = String::from_utf8_lossy(&output.stdout).into_owned();
            done(output)?;
            anyhow::Ok(patch)
        };
        let whole = patch("--unified=1000000").await?;
        if whole.len() <= limit {
            return Ok(Changes { patch: whole, cut: false });
        }
        Ok(clip(patch("--unified=3").await?, limit))
    }
}

/// Everything in `folder` that differs from the commit `since`: committed or not, new files included, ignored
/// ones not. Changes nothing, not even Git's index. If `limit` allows it, the patch has the changed files as a
/// whole, so that a reader can unfold what stayed the same. With `ignore_space`, lines that differ only in spaces
/// count as the same.
pub async fn changes(folder: &Path, since: &str, limit: usize, ignore_space: bool) -> Result<Changes> {
    let scratch = Scratch::new(folder).await?.without_a_trace().await?;
    scratch.add().await?;
    scratch.diff(&["--cached", since], limit, ignore_space).await
}

/// Makes what is not committed in the folder `from` in the folder `to` as well, which has another worktree of the
/// same repository. All of it or nothing, and never over something that is there. What is ignored stays behind.
pub async fn carry(from: &Path, to: &Path) -> Result<()> {
    let top = async |folder: &Path| {
        let output = run(folder, ["rev-parse", "--show-toplevel"]).await?;
        let top = PathBuf::from(text(&output.stdout));
        done(output)?;
        let unmerged = run(&top, ["ls-files", "--unmerged"]).await?;
        ensure!(unmerged.stdout.is_empty(), Refusal::Merging);
        anyhow::Ok(top)
    };
    let (from, to) = (top(from).await?, top(to).await?);
    let patch = uncommitted(&from).await?;
    if patch.is_empty() {
        return Ok(());
    }
    let mut file = tempfile::NamedTempFile::new().context("could not make a temporary file")?;
    file.write_all(&patch)?;
    file.flush()?;
    let apply = ["apply", "--whitespace=nowarn", "--"].map(OsStr::new);
    let applied = run(&to, apply.into_iter().chain([file.path().as_os_str()])).await?;
    ensure!(applied.status.success(), Refusal::NoFit);
    Ok(())
}

/// What is not committed in the worktree `folder`, also new files, as a binary patch against its last commit. What
/// is ignored is left out.
async fn uncommitted(folder: &Path) -> Result<Vec<u8>> {
    let scratch = Scratch::new(folder).await?.without_a_trace().await?;
    scratch.add().await?;
    let patch = scratch
        .run(&[
            "diff",
            "--cached",
            "--binary",
            "--full-index",
            "--no-renames",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            // The user may have chosen others.
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "HEAD",
        ])
        .await?;
    let bytes = patch.stdout.clone();
    done(patch)?;
    Ok(bytes)
}

/// Folders within this one that have a repository of their own. No checkpoint has what is in them.
pub async fn inner_repositories(folder: &Path) -> Result<Vec<String>> {
    let scratch = Scratch::new(folder).await?.without_a_trace().await?;
    scratch.add().await?;
    let listed = async |arguments: &[&str]| {
        let output = scratch.run(arguments).await?;
        let list = String::from_utf8_lossy(&output.stdout).into_owned();
        done(output)?;
        anyhow::Ok(list)
    };
    // Git only notes the commit of one, and leaves out one without a commit.
    let (noted, left) = tokio::try_join!(
        listed(&["ls-files", "--stage", "-z"]),
        listed(&["ls-files", "--others", "--exclude-standard", "-z"])
    )?;
    let noted = noted.split('\0').filter(|it| it.starts_with("160000 ")).filter_map(|it| it.split_once('\t'));
    let paths = noted.map(|it| it.1).chain(left.split('\0').filter_map(|it| it.strip_suffix('/')));
    let mut found: Vec<String> =
        paths.filter(|it| folder.join(it).join(".git").exists()).map(str::to_owned).collect();
    found.sort();
    Ok(found)
}

/// What differs between two commits, such as two checkpoints.
pub async fn changes_between(
    folder: &Path,
    from: &str,
    to: &str,
    limit: usize,
    ignore_space: bool,
) -> Result<Changes> {
    Scratch::new(folder).await?.diff(&[from, to], limit, ignore_space).await
}

/// What one commit changed, compared to the one before it, or to `since`. `None` if there is no such commit.
pub async fn changes_of(
    folder: &Path,
    commit: &str,
    since: Option<&str>,
    limit: usize,
    ignore_space: bool,
) -> Result<Option<Changes>> {
    // Git also understands names and options here, but only an id is meant.
    let an_id = |it: &str| !it.is_empty() && it.bytes().all(|it| it.is_ascii_hexdigit());
    if !an_id(commit) || !since.is_none_or(an_id) {
        return Ok(None);
    }
    let find = async |name: String| -> Result<Option<String>> {
        let found = run(folder, ["rev-parse", "--verify", "--quiet", &name]).await?;
        Ok(found.status.success().then(|| text(&found.stdout)))
    };
    let Some(own) = find(format!("{commit}^{{commit}}")).await? else { return Ok(None) };
    if let Some(since) = since {
        let Some(since) = find(format!("{since}^{{commit}}")).await? else { return Ok(None) };
        return changes_between(folder, &since, &own, limit, ignore_space).await.map(Some);
    }
    let before = match find(format!("{own}^1")).await? {
        Some(before) => before,
        // The very first commit follows on nothing, which Git knows as the empty tree.
        None => text(&run(folder, ["hash-object", "-t", "tree", "--stdin"]).await?.stdout),
    };
    changes_between(folder, &before, &own, limit, ignore_space).await.map(Some)
}

/// Whether some folder above, or this one, has a repository. Asks nobody, so it costs nothing.
pub fn in_repository(folder: &Path) -> bool {
    folder.ancestors().any(|it| it.join(".git").exists())
}

/// Keeps how `folder` looks now under the reference `name`, which must not be a branch: a commit of all files
/// that are not ignored. Its parents are what is checked out and, where that can be told, a commit of the index.
/// Neither the files nor the index nor any branch change.
pub async fn checkpoint(folder: &Path, name: &str) -> Result<()> {
    let head = run(folder, ["rev-parse", "--verify", "HEAD^{commit}"]).await?;
    let commit = text(&head.stdout);
    done(head)?;
    let keep = async |tree: Output, parents: &[&str]| {
        let id = text(&tree.stdout);
        done(tree)?;
        let mut command = git(folder);
        // Nobody sees these commits, and the user wrote none of them.
        for role in ["AUTHOR", "COMMITTER"] {
            command.env(format!("GIT_{role}_NAME"), "Crucible");
            command.env(format!("GIT_{role}_EMAIL"), "checkpoint@crucible.invalid");
        }
        command.args(["commit-tree", &id, "-m", "Crucible checkpoint"]);
        command.args(parents.iter().flat_map(|it| ["-p", it]));
        let output = finished(command).await?;
        let commit = text(&output.stdout);
        done(output)?;
        anyhow::Ok(commit)
    };
    let scratch = Scratch::new(folder).await?;
    // Fails in the middle of a merge, when the index has no single version of a file.
    let staged = keep(scratch.run(&["write-tree"]).await?, &[&commit]).await.ok();
    scratch.add().await?;
    let parents: Vec<&str> = [Some(commit.as_str()), staged.as_deref()].into_iter().flatten().collect();
    let files = keep(scratch.run(&["write-tree"]).await?, &parents).await?;
    done(run(folder, ["update-ref", name, &files]).await?)
}

/// Makes the files in `folder`, which must be a whole worktree, what they were at the checkpoint `name`. How they
/// look now is kept under `before` first. What is checked out stays, so commits made since then are not lost: the
/// files just differ from them. Ignored files stay too, and repositories inside this one.
///
/// Git refuses, and changes nothing, if a file changes after it was kept.
pub async fn restore(folder: &Path, name: &str, before: &str) -> Result<()> {
    checkpoint(folder, before).await?;
    ensure!(staged(folder, before).await?.is_some(), Refusal::Merging);
    replace(folder, before, name).await?;
    if let Some(index) = staged(folder, name).await? {
        stage(folder, &index).await?;
    }
    Ok(())
}

/// The tree of what was in the index at a checkpoint, if that could be kept.
async fn staged(folder: &Path, name: &str) -> Result<Option<String>> {
    let found = run(folder, ["rev-parse", "--verify", "--quiet", &format!("{name}^2^{{tree}}")]).await?;
    Ok(found.status.success().then(|| text(&found.stdout)))
}

async fn stage(folder: &Path, tree: &str) -> Result<()> {
    done(run(folder, ["read-tree", tree]).await?)?;
    // Says which files differ, which is no failure.
    run(folder, ["update-index", "-q", "--refresh"]).await?;
    Ok(())
}

/// Makes only the files at `paths`, counted from the top of the repository, what they were in the commit or
/// checkpoint `since`. How everything looks now is kept under `before` first. Every path has to be one that
/// [`changes`] since then lists.
pub async fn discard(folder: &Path, since: &str, paths: &[String], before: &str) -> Result<()> {
    let target = differing(folder, since, paths, before).await?;
    for path in paths {
        let remove = ["rm", "--cached", "--force", "--quiet", "--ignore-unmatch", "--", &at(path)];
        done(target.run(&remove).await?)?;
        // Nothing if the file is new.
        if let Some(entry) = Entry::of(folder, since, path).await? {
            entry.put(&target).await?;
        }
    }
    target.apply(before, paths).await
}

/// Lines in a row that differ, as a patch shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section {
    /// The number of its first line before and after the change. Without any there, of the line that follows.
    pub old: u32,
    pub new: u32,
    pub removed: Vec<String>,
    pub added: Vec<String>,
}

/// Like [`discard`], but only for one section of the file at `path`. Refused if it is not there any more.
pub async fn discard_section(
    folder: &Path,
    since: &str,
    path: &str,
    section: &Section,
    before: &str,
) -> Result<()> {
    let paths = [path.to_owned()];
    let target = differing(folder, since, &paths, before).await?;
    let (Some(was), Some(is)) =
        (Entry::of(folder, since, path).await?, Entry::of(folder, before, path).await?)
    else {
        bail!(Refusal::Moved)
    };
    // The lines alone do not say where removed ones belong, so Git has to see the same section.
    let compare = ["diff", "--no-color", "--no-ext-diff", "--no-textconv", "--unified=0"];
    let compare = compare.into_iter().chain(["--inter-hunk-context=0", &was.object, &is.object]);
    let patch = run(folder, compare).await?;
    let listed = patch.stdout.split(|it| *it == b'\n').any(|it| section.is_at(&String::from_utf8_lossy(it)));
    done(patch)?;
    let content = section.undone(&was.content(folder).await?, &is.content(folder).await?);
    let content = content.filter(|_| listed).ok_or(Refusal::Moved)?;

    let file = target._dir.path().join("content");
    std::fs::write(&file, content).context("could not write a temporary file")?;
    let name = file.to_str().context("the temporary folder has an unusual name")?;
    let written = target.run(&["hash-object", "-w", "--no-filters", "--", name]).await?;
    let object = text(&written.stdout);
    done(written)?;
    Entry { object, ..is }.put(&target).await?;
    target.apply(before, &paths).await
}

impl Section {
    /// Whether `line` is what a patch without context has above this section.
    fn is_at(&self, line: &str) -> bool {
        let place = |sign: char, first: u32, count: usize| match count {
            // Git names the line before, then.
            0 => format!("{sign}{},0", first.saturating_sub(1)),
            1 => format!("{sign}{first}"),
            _ => format!("{sign}{first},{count}"),
        };
        let (old, new) = (place('-', self.old, self.removed.len()), place('+', self.new, self.added.len()));
        line.starts_with(&format!("@@ {old} {new} @@"))
    }

    /// `is` with the section as it was. `None` if the lines are others.
    fn undone(&self, was: &[u8], is: &[u8]) -> Option<Vec<u8>> {
        let lines = |content| <[u8]>::split_inclusive(content, |it| *it == b'\n').collect::<Vec<_>>();
        let (was, is) = (lines(was), lines(is));
        let place = |lines: &[&[u8]], first: u32, said: &[String]| {
            let start = usize::try_from(first).ok()?.checked_sub(1)?;
            let place = start..start.checked_add(said.len())?;
            let bare = |it: &str| it.trim_end_matches(['\r', '\n']).to_owned();
            let mut pairs = lines.get(place.clone())?.iter().zip(said);
            pairs.all(|(it, said)| bare(&String::from_utf8_lossy(it)) == bare(said)).then_some(place)
        };
        let old = place(&was, self.old, &self.removed)?;
        let new = place(&is, self.new, &self.added)?;
        Some([&is[..new.start], &was[old], &is[new.end..]].concat().concat())
    }
}

/// A file as Git keeps it.
struct Entry<'a> {
    mode: String,
    object: String,
    path: &'a str,
}

impl<'a> Entry<'a> {
    /// The file at `path`, counted from the top of the repository, in a commit.
    async fn of(folder: &Path, commit: &str, path: &'a str) -> Result<Option<Self>> {
        let output = run(folder, ["ls-tree", "-z", "--full-tree", commit, "--", path]).await?;
        let line = String::from_utf8_lossy(&output.stdout).into_owned();
        done(output)?;
        // Mode, kind, object and, after a tab, the path.
        let Some((about, _)) = line.split_once('\t') else { return Ok(None) };
        let about: Vec<&str> = about.split(' ').collect();
        let [mode, _, object] = about[..] else { bail!("could not read {path} as it was") };
        Ok(Some(Self { mode: mode.into(), object: object.into(), path }))
    }

    /// A file or a link, and not a folder or a submodule.
    fn is_file(&self) -> bool {
        self.mode.starts_with("100") || self.mode == "120000"
    }

    async fn content(&self, folder: &Path) -> Result<Vec<u8>> {
        let output = run(folder, ["cat-file", "blob", &self.object]).await?;
        let content = output.stdout.clone();
        done(output)?;
        Ok(content)
    }

    async fn put(&self, target: &Scratch<'_>) -> Result<()> {
        let entry = format!("{},{},{}", self.mode, self.object, self.path);
        done(target.run(&["update-index", "--add", "--cacheinfo", &entry]).await?)
    }
}

/// Keeps how everything in `folder` looks now under `before`, and returns an index of it to change. All `paths`
/// have to differ from the commit `since`.
async fn differing<'a>(folder: &'a Path, since: &str, paths: &[String], before: &str) -> Result<Scratch<'a>> {
    checkpoint(folder, before).await?;
    let merging = run(folder, ["rev-parse", "--verify", "--quiet", &format!("{before}^2")]).await?;
    ensure!(merging.status.success(), Refusal::Merging);
    let target = Scratch::new(folder).await?;
    done(target.run(&["read-tree", before]).await?)?;
    let changed =
        target.run(&["diff", "--name-only", "--no-renames", "-z", before, since, "--", "."]).await?;
    let names = String::from_utf8_lossy(&changed.stdout).into_owned();
    done(changed)?;
    ensure!(!paths.is_empty(), "nothing was chosen");
    for path in paths {
        ensure!(names.split('\0').any(|it| it == path), "{path} has no changes to discard");
    }
    Ok(target)
}

/// What the user can do something about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("finish or abort the merge in this folder first")]
    Merging,
    #[error("the message names an agent as an author")]
    CreditsAgent,
    #[error("this repository has no server to push to")]
    NoServer,
    #[error("no branch is checked out")]
    NoBranch,
    #[error("the file has changed since")]
    Moved,
    #[error("the changes do not fit the files there")]
    NoFit,
    #[error("there is already something in this place")]
    Taken,
    #[error("the commit the work started from is not in this repository, nor on its server")]
    NoStart,
    #[error("the folder it should be in does not exist")]
    NoFolder,
    #[error("it was stopped")]
    Stopped,
    #[error("the server has newer commits on this branch")]
    Behind,
    #[error("the branch is protected on the server")]
    Protected,
    #[error("a commit holds a file that is too large for the server")]
    LargeFile,
    #[error("a commit shows an email address that is private on GitHub")]
    PrivateEmail,
    #[error("this account may not push to this repository")]
    NoPermission,
    #[error("Git could not sign in to the server")]
    NoSignIn,
    #[error("the branch and its branch on the server went apart")]
    Diverged,
}

/// One path from the top of the repository, whatever characters it has.
fn at(path: &str) -> String {
    format!(":(top,literal){path}")
}

/// Changes the files in `folder` from the tree `before`, which is how they are now, to the tree `name`.
async fn replace(folder: &Path, before: &str, name: &str) -> Result<()> {
    let scratch = Scratch::new(folder).await?;
    scratch.add().await?;
    // Git would replace ignored files without a word, and no checkpoint has them.
    let added = ["diff", "--name-only", "--no-renames", "--diff-filter=A", "-z", before, name, "--"];
    let added = scratch.run(&added).await?;
    let paths = String::from_utf8_lossy(&added.stdout).into_owned();
    done(added)?;
    for path in paths.split('\0').filter(|it| !it.is_empty()) {
        ensure!(folder.join(path).symlink_metadata().is_err(), "{path} is ignored now and would be replaced");
    }
    done(scratch.run(&["read-tree", "-m", "-u", before, name]).await?)
}

/// A state of the files that was kept, with the reference to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkpoint {
    pub name: String,
    pub commit: String,
    /// When it was made, in seconds since 1970.
    pub made: u64,
}

/// Everything that was kept in the repository of `folder` under `prefix`, the oldest first.
pub async fn checkpoints(folder: &Path, prefix: &str) -> Result<Vec<Checkpoint>> {
    let format = "--format=%(committerdate:unix) %(objectname) %(refname)";
    let output = run(folder, ["for-each-ref", "--sort=committerdate", format, prefix]).await?;
    let list = text(&output.stdout);
    done(output)?;
    let checkpoint = |line: &str| {
        let mut parts = line.splitn(3, ' ');
        let made = parts.next()?.parse().ok()?;
        Some(Checkpoint { made, commit: parts.next()?.into(), name: parts.next()?.into() })
    };
    Ok(list.lines().filter_map(checkpoint).collect())
}

/// About how many bytes in the repository of `folder` are only there for what was kept under `prefix`, the first
/// of it at `oldest`.
pub async fn checkpoints_size(folder: &Path, prefix: &str, oldest: u64) -> Result<u64> {
    const OTHERS: [&str; 4] = ["--branches", "--remotes", "--tags", "HEAD"];
    let objects = async |arguments: &[&str]| {
        let output =
            run(folder, ["rev-list", "--objects", "--no-object-names"].iter().chain(arguments)).await?;
        let list = text(&output.stdout);
        done(output)?;
        anyhow::Ok(list)
    };
    let (kept, since) = (format!("--glob={prefix}*"), format!("--max-age={oldest}"));
    let kept = [&[kept.as_str(), "--not"], OTHERS.as_slice()].concat();
    // Git leaves out what was committed before, but not what has been committed since.
    let committed = [&[since.as_str()], OTHERS.as_slice()].concat();
    let (kept, committed) = tokio::try_join!(objects(&kept), objects(&committed))?;
    let committed: HashSet<&str> = committed.lines().collect();

    let mut asked = tempfile::tempfile()?;
    for object in kept.lines().filter(|it| !committed.contains(it)) {
        writeln!(asked, "{object}")?;
    }
    asked.rewind()?;
    let mut command = git(folder);
    command.args(["cat-file", "--batch-check=%(objectsize:disk)"]).stdin(asked);
    let output = finished(command).await?;
    let sizes = text(&output.stdout);
    done(output)?;
    Ok(sizes.lines().filter_map(|it| it.parse::<u64>().ok()).sum())
}

/// Removes the references, unless one means something else by now. Git gets rid of the files itself later.
pub async fn forget(folder: &Path, checkpoints: &[Checkpoint]) -> Result<()> {
    for it in checkpoints {
        done(run(folder, ["update-ref", "-d", &it.name, &it.commit]).await?)?;
    }
    Ok(())
}

/// Whether a reference exists.
pub async fn known(folder: &Path, name: &str) -> Result<bool> {
    Ok(run(folder, ["show-ref", "--verify", "--quiet", name]).await?.status.success())
}

fn clip(mut patch: String, limit: usize) -> Changes {
    let cut = patch.len() > limit;
    if cut {
        let end = patch.floor_char_boundary(limit);
        patch.truncate(patch[..end].rfind("\ndiff --git ").map_or(0, |it| it + 1));
    }
    Changes { patch, cut }
}

/// The last commit a worktree has in common with the branch `base`, or without one, or if it is gone, with what
/// `repository` is on now.
pub async fn fork_point(repository: &Path, worktree: &Path, base: Option<&str>) -> Result<String> {
    let chosen = match base {
        Some(base) => tip(repository, base).await?,
        None => None,
    };
    let start = match chosen {
        Some(commit) => commit,
        None => text(&run(repository, ["rev-parse", "HEAD"]).await?.stdout),
    };
    let base = run(worktree, ["merge-base", "HEAD", &start]).await?;
    let commit = text(&base.stdout);
    done(base)?;
    Ok(commit)
}

/// Where a branch is checked out.
async fn checked_out(repository: &Path, name: &str) -> Result<Option<String>> {
    let output = run(repository, ["worktree", "list", "--porcelain"]).await?;
    let list = text(&output.stdout);
    let mut folder = None;
    for line in list.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            folder = Some(path);
        } else if line.strip_prefix("branch ") == Some(name) {
            return Ok(folder.map(str::to_owned));
        }
    }
    Ok(None)
}

async fn run<A: AsRef<OsStr>>(folder: &Path, arguments: impl IntoIterator<Item = A>) -> Result<Output> {
    let mut command = git(folder);
    command.args(arguments);
    finished(command).await
}

/// Where the repository keeps what belongs to `folder`. A program that finds this in `GIT_DIR` need not work in the
/// folder, which Windows would keep for as long.
pub async fn git_dir(folder: &Path) -> Result<PathBuf> {
    let found = run(folder, ["rev-parse", "--absolute-git-dir"]).await?;
    let dir = PathBuf::from(text(&found.stdout));
    done(found).map(|()| dir)
}

async fn finished(mut command: Command) -> Result<Output> {
    command.output().await.context("could not run git")
}

fn git(folder: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder);
    // Set when the daemon itself was started from a Git hook; they would point to the wrong repository.
    for variable in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_PREFIX",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    ] {
        command.env_remove(variable);
    }
    // Some of what Git says is compared here.
    command.env("LC_ALL", "C");
    // Nobody could answer.
    command.env("GIT_TERMINAL_PROMPT", "0").stdin(Stdio::null()).kill_on_drop(true);
    // A look would otherwise lock the index to note what it saw, and a commit of the user or of an agent at the
    // same moment would fail. What has to be locked still is.
    command.env("GIT_OPTIONAL_LOCKS", "0");
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

fn done(output: Output) -> Result<()> {
    if output.status.success() {
        return Ok(());
    }
    let said = text(&output.stderr);
    if said.is_empty() { bail!("git failed: {}", output.status) } else { bail!("git: {said}") }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}

#[cfg(test)]
mod tests;
