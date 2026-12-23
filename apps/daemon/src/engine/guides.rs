//! Guides through pull requests: an agent looks into the changes in the background, in a checkout of its own.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result};
use crucible_client::Profile;
use crucible_forge::{Forge, Remote};
use crucible_git::{Study, Wanted};
use crucible_proto::{
    Failure, FailureKind, Guide, GuideNow, GuideRun, ProjectId, Pull, PullDetail, Reason, Reply, Stop,
};

use super::{Answered, Engine, Message, Worker, now};
use crate::own::MOST_GUIDES;
use crate::writing::{self, Desk, guide};

/// About how many pull requests the server is asked at the same time.
const AT_ONCE: usize = 4;

/// What was written, a file for each pull request, and what is being written.
pub struct Guides {
    folder: PathBuf,
    runs: Mutex<HashMap<String, GuideRun>>,
}

impl Guides {
    pub fn open(profile: &Profile) -> Self {
        let folder = profile.data().join("guides");
        // Checkouts of a daemon that was ended in the middle of it.
        let _ = std::fs::remove_dir_all(folder.join("work"));
        Self { folder, runs: Mutex::default() }
    }

    fn runs(&self) -> MutexGuard<'_, HashMap<String, GuideRun>> {
        self.runs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, url: &str) -> PathBuf {
        // Two addresses never get the same name, on systems that do not tell capitals apart either.
        let name = url.bytes().map(|it| match it {
            b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' => (it as char).to_string(),
            _ => format!("_{it:02x}"),
        });
        self.folder.join(format!("{}.json", name.collect::<String>()))
    }

    fn guide(&self, url: &str) -> Option<Guide> {
        serde_json::from_slice(&std::fs::read(self.file(url)).ok()?).ok()
    }

    fn keep(&self, url: &str, guide: &Guide) -> Result<()> {
        std::fs::create_dir_all(&self.folder)?;
        Ok(std::fs::write(self.file(url), serde_json::to_vec(guide)?)?)
    }

    fn known(&self, url: &str) -> GuideNow {
        GuideNow { guide: self.guide(url), run: self.runs().get(url).cloned() }
    }

    /// Whether nobody writes one for the same commit already.
    fn claim(&self, url: &str, run: &GuideRun) -> bool {
        let mut runs = self.runs();
        if let (Some(GuideRun::Running { head: now, .. }), GuideRun::Running { head, .. }) =
            (runs.get(url), run)
            && now == head
        {
            return false;
        }
        runs.insert(url.to_owned(), run.clone());
        true
    }

    /// Unless a newer commit has another one written meanwhile.
    fn finish(&self, url: &str, run: &GuideRun, written: Result<Guide>) {
        let mut runs = self.runs();
        if runs.get(url) != Some(run) {
            return;
        }
        match written.and_then(|it| self.keep(url, &it)) {
            Ok(()) => drop(runs.remove(url)),
            Err(error) => {
                log::warn!("the guide for {url} was not written: {error:#}");
                let (GuideRun::Running { head, .. } | GuideRun::Failed { head, .. }) = run.clone();
                runs.insert(url.to_owned(), GuideRun::Failed { head, at: now(), said: format!("{error:#}") });
            }
        }
    }
}

/// Who writes, and what the user wants of it.
pub struct Guiding {
    desk: Desk,
    wishes: String,
}

impl Engine {
    pub fn guide(&self, url: &str) -> Reply {
        Reply::Guide(Box::new(self.guides.known(url)))
    }

    pub async fn write_guide(&self, project: ProjectId, number: u64) -> Answered {
        let root = self.ask(|reply| Message::Root { project, reply }).await?;
        let guiding = self.ask(|reply| Message::Guiding { project, reply }).await?;
        let detail = crate::forge::detail(&root, number).await?;
        self.begin_guide(root, guiding, detail).await
    }

    /// The guide through a pull request, for an agent.
    pub(super) fn told_guide(&self, pull: &Pull) -> String {
        crate::own::guide(pull.number, &pull.head, &self.guides.known(&pull.url))
    }

    /// Has the guides written that an agent asks for. That takes minutes, so it only says which began.
    pub(super) async fn begin_guides(
        &self,
        project: ProjectId,
        arguments: &serde_json::Value,
    ) -> Result<String, Failure> {
        let numbers = asked(arguments)?;
        // What stands in the way of all of them is said once.
        self.ask(|reply| Message::Guiding { project, reply }).await?;
        let mut said = Vec::new();
        for some in numbers.chunks(AT_ONCE) {
            let begins: Vec<_> = some
                .iter()
                .map(|number| {
                    let (engine, number) = (self.clone(), *number);
                    tokio::spawn(async move { engine.write_guide(project, number).await })
                })
                .collect();
            for (number, begins) in some.iter().zip(begins) {
                said.push(match begins.await {
                    Ok(Ok(_)) => format!("- #{number}: is being written"),
                    Ok(Err(failure)) => format!("- #{number}: failed, {}", failure.message),
                    Err(_) => format!("- #{number}: failed"),
                });
            }
        }
        Ok(said.join("\n"))
    }

    pub(super) async fn begin_guide(&self, root: PathBuf, guiding: Guiding, detail: PullDetail) -> Answered {
        let unknown = || Failure::from(Reason::Unknown);
        let pull = detail.pull.clone().filter(|it| !it.head.is_empty()).ok_or_else(unknown)?;
        let run = GuideRun::Running { head: pull.head.clone(), since: now() };
        let url = pull.url.clone();
        if self.guides.claim(&url, &run) {
            let (guides, url) = (self.guides.clone(), url.clone());
            tokio::spawn(async move {
                let work = guides.folder.join("work");
                let written = guiding.write(&root, &work, &pull, &detail).await;
                guides.finish(&url, &run, written);
            });
        }
        Ok(self.guide(&url))
    }
}

impl Guiding {
    async fn write(&self, root: &Path, work: &Path, pull: &Pull, detail: &PullDetail) -> Result<Guide> {
        std::fs::create_dir_all(work).context("there is no place for the checkout")?;
        let around = tempfile::Builder::new().prefix("guide-").tempdir_in(work)?;
        let stops = self.stops(root, around.path(), pull, detail).await?;
        Ok(Guide { head: pull.head.clone(), at: now(), writer: Some(self.desk.writer.clone()), stops })
    }

    async fn stops(&self, root: &Path, around: &Path, pull: &Pull, detail: &PullDetail) -> Result<Vec<Stop>> {
        let remotes = crucible_git::remotes(root).await?;
        let own = remotes.iter().find(|it| holds(&it.1, &pull.url)).or(remotes.first());
        let remote = own.context("this project's checkout has no server")?.0.clone();
        // The name of a folder is what Git knows a checkout by.
        let folder = around.join(around.file_name().unwrap_or_default());
        let number = pull.number;
        let kept = kept(root, number).await;
        let sources: Vec<String> = [format!("refs/heads/{}", pull.branch)].into_iter().chain(kept).collect();
        let wanted = Wanted { remote: &remote, onto: &pull.base, head: &pull.head, sources: &sources };
        let study = Study::new(root, &folder, wanted).await?;
        let written = guide::write(&self.desk, &study, pull, detail, &self.wishes).await;
        study.clear().await;
        written
    }
}

/// The pull requests that an agent names, each once.
fn asked(arguments: &serde_json::Value) -> Result<Vec<u64>, Failure> {
    let invalid = |said: String| Failure::new(FailureKind::Invalid, said);
    let all = arguments.get("numbers").and_then(serde_json::Value::as_array);
    let all: Option<Vec<u64>> = all.and_then(|it| it.iter().map(serde_json::Value::as_u64).collect());
    let mut numbers = Vec::new();
    for number in all.unwrap_or_default() {
        if !numbers.contains(&number) {
            numbers.push(number);
        }
    }
    match numbers.len() {
        0 => Err(invalid("give the numbers of the pull requests".into())),
        1..=MOST_GUIDES => Ok(numbers),
        _ => Err(invalid(format!("at most {MOST_GUIDES} at once"))),
    }
}

/// Under which name the server has the commits of a pull request, if it has one.
async fn kept(root: &Path, number: u64) -> Option<String> {
    match Forge::of(root).await {
        Some(it) => it.pull_ref(number),
        None => Some(format!("refs/pull/{number}/head")),
    }
}

/// The whole name of a commit of a pull request, which comes from whichever server has it.
pub(super) async fn fetched(root: &Path, number: u64, commit: &str) -> Option<String> {
    let sources: Vec<String> = kept(root, number).await.into_iter().collect();
    let mut problem = None;
    for (remote, _) in crucible_git::remotes(root).await.ok()? {
        match crucible_git::find(root, &remote, commit, &sources).await {
            Ok(found) => return Some(found),
            Err(error) => problem = Some(error),
        }
    }
    if let Some(error) = problem {
        log::info!("the commit {commit} of the pull request {number} did not come: {error:#}");
    }
    None
}

/// Whether the pull request at `url` belongs to the repository at `address`. A fork has its own server and the other.
fn holds(address: &str, url: &str) -> bool {
    let Some(remote) = Remote::read(address) else { return false };
    let url = url.split_once("://").map_or(url, |it| it.1).to_lowercase();
    url.starts_with(&format!("{}/{}/", remote.host, remote.path.to_lowercase()))
}

impl Worker {
    pub(super) fn guiding(&self, project: ProjectId) -> Result<Guiding, Failure> {
        let writing = self.choices.now().of(Some(project));
        if !writing.guides {
            return Err(Failure::new(FailureKind::Conflict, "guides through pull requests are off"));
        }
        let writer = self.guide_writer(Some(project)).ok_or(Reason::NoWriter)?;
        let provider = self.providers.get(&writer.account).ok_or(Reason::NoWriter)?.clone();
        let desk = Desk { provider, writer, folder: writing::folder(&self.profile) };
        Ok(Guiding { desk, wishes: writing.guide_words })
    }

    /// The agent for them. Whoever writes everything else may not be able to look into a folder.
    pub(super) fn guide_writer(&self, project: Option<ProjectId>) -> Option<crucible_proto::Chosen> {
        let (mut accounts, writing) = (self.writers(project), self.choices.now().of(project));
        accounts.retain(|it| it.capabilities.studies);
        let chosen = writing.guide_writer.as_ref();
        let chosen = chosen.or(writing.forge_writer.as_ref()).or(writing.writer.as_ref());
        writing::pick(&accounts, &self.classes.of(&accounts), chosen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pull_request_belongs_to_its_repository() {
        let url = "https://github.com/Acme/Widgets/pull/7";
        assert!(
            holds("git@github.com:acme/widgets.git", url) && holds("https://github.com/acme/widgets", url)
        );
        assert!(
            !holds("https://github.com/acme/widget", url) && !holds("https://github.com/me/widgets", url)
        );
        assert!(!holds("/srv/widgets", url));
    }

    #[test]
    fn an_agent_names_each_pull_request_once() {
        let asked = |numbers| asked(&serde_json::json!({ "numbers": numbers })).ok();
        assert_eq!(asked(serde_json::json!([7, 8, 7])), Some(vec![7, 8]));
        assert_eq!(asked(serde_json::json!([])), None);
        assert_eq!(asked(serde_json::json!(["7"])), None);
        assert_eq!(asked(serde_json::json!((0..=20).collect::<Vec<_>>())), None);
    }

    #[test]
    fn only_one_is_written_for_a_commit_and_the_newest_counts() {
        let dir = tempfile::tempdir().unwrap();
        let guides = Guides::open(&Profile::new(dir.path()));
        let running = |head: &str| GuideRun::Running { head: head.into(), since: 1 };
        let guide = |head: &str| Guide { head: head.into(), ..Guide::default() };
        assert!(guides.claim("a", &running("1")) && !guides.claim("a", &running("1")));
        assert!(guides.claim("A", &running("1")));
        assert!(guides.claim("a", &running("2")));
        guides.finish("a", &running("1"), Ok(guide("1")));
        assert_eq!(guides.known("a"), GuideNow { guide: None, run: Some(running("2")) });
        guides.finish("a", &running("2"), Ok(guide("2")));
        assert_eq!(guides.known("a"), GuideNow { guide: Some(guide("2")), run: None });
        guides.finish("A", &running("1"), Err(anyhow::anyhow!("no")));
        let known = guides.known("A");
        assert!(
            known.guide.is_none() && matches!(known.run, Some(GuideRun::Failed { said, .. }) if said == "no")
        );
    }
}
