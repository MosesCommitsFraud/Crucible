//! Guides through pull requests, with an agent that answers from a script.

use crucible_agent::question::{Purpose, Question};
use crucible_proto::{GuideNow, GuideRun, OwnWriting, Pull, PullDetail, Writing};
use serde_json::json;

use super::writing::Place;
use super::*;

/// A project whose server has a branch for a pull request. Says what the forge knows of that.
fn changed(dir: &Path) -> (PathBuf, PullDetail) {
    let (server, root) = (dir.join("server"), dir.join("project"));
    repository(&server);
    git(dir, &["clone", "--quiet", &server.to_string_lossy(), &root.to_string_lossy()]);
    git(&server, &["switch", "--quiet", "--create", "logs"]);
    std::fs::write(server.join("log.rs"), "one\ntwo\nthree\n").unwrap();
    git(&server, &["add", "."]);
    git(&server, &["commit", "--quiet", "--message", "Add logs"]);
    let head = git(&server, &["rev-parse", "HEAD"]).trim().to_owned();
    let pull = Pull {
        number: 7,
        title: "Add logs".into(),
        url: "https://github.com/acme/widgets/pull/7".into(),
        base: "main".into(),
        branch: "logs".into(),
        head,
        ..Pull::default()
    };
    (root, PullDetail { pull: Some(Box::new(pull)), ..PullDetail::default() })
}

async fn begin(place: &Place, root: &Path, detail: &PullDetail) -> GuideNow {
    let guiding =
        place.engine.ask(|reply| Message::Guiding { project: ProjectId::new(), reply }).await.unwrap();
    let Reply::Guide(now) = place.engine.begin_guide(root.to_owned(), guiding, detail.clone()).await.unwrap()
    else {
        panic!()
    };
    *now
}

async fn ended(place: &Place, detail: &PullDetail) -> GuideNow {
    loop {
        let Reply::Guide(now) = place.engine.guide(&detail.pull.as_ref().unwrap().url) else { panic!() };
        if !now.is_running() {
            return *now;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn tour(question: &Question) -> Result<serde_json::Value> {
    // It is there while the agent looks around, and only then.
    let read = std::fs::read_to_string(question.folder.join("log.rs"))?;
    anyhow::ensure!(read.lines().count() == 3 && question.purpose == Purpose::Guide);
    let excerpt = json!({ "path": "log.rs", "side": "new", "start": 2, "end": 9, "caption": "" });
    let stop = json!({ "title": "Logs", "summary": "", "attention": null, "excerpts": [excerpt],
        "files": [], "notes": [], "questions": [] });
    Ok(json!({ "stops": [stop] }))
}

#[tokio::test]
async fn an_agent_writes_a_guide_in_a_checkout_that_is_gone_afterwards() {
    let place = Place::new(Duration::from_millis(100), tour).await;
    let (root, detail) = changed(place.dir.path());
    let refused = place.engine.ask(|reply| Message::Guiding { project: ProjectId::new(), reply }).await;
    assert!(refused.is_err(), "the user did not switch them on");
    let on = Writing { guides: true, guide_words: "Short.".into(), ..Writing::default() };
    let Reply::Writing(now) = place.engine.writing(Some(on)).await.unwrap() else { panic!() };
    assert_eq!(now.guide_writer.unwrap().model, "mini");
    let refs = git(&root, &["for-each-ref"]);

    assert!(begin(&place, &root, &detail).await.is_running());
    assert!(begin(&place, &root, &detail).await.is_running());
    let now = ended(&place, &detail).await;
    let guide = now.guide.unwrap();
    assert_eq!((guide.head.as_str(), now.run), (detail.pull.as_ref().unwrap().head.as_str(), None));
    let excerpt = &guide.stops[0].excerpts[0];
    assert_eq!((guide.stops.len(), excerpt.from, excerpt.to), (1, 2, 3));
    let asked = place.asked();
    assert_eq!(asked.len(), 1, "the second one found the first at work");
    assert!(asked[0].prompt.text.contains("preferences for guides:\nShort."));
    assert!(!asked[0].folder.exists());
    assert_eq!(git(&root, &["for-each-ref"]), refs);
}

#[tokio::test]
async fn a_file_of_a_pull_request_is_read_from_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let (root, detail) = changed(dir.path());
    let head = detail.pull.unwrap().head;
    assert_eq!(crucible_git::resolve(&root, &head).await.unwrap(), None);
    let refs = git(&root, &["for-each-ref"]);
    assert_eq!(super::super::guides::fetched(&root, 7, &head).await.as_ref(), Some(&head));
    let text = crucible_git::file_at(&root, &head, "log.rs").await.unwrap().unwrap();
    assert_eq!(text, b"one\ntwo\nthree\n");
    assert_eq!(git(&root, &["for-each-ref"]), refs);
    assert_eq!(super::super::guides::fetched(&root, 7, &"0".repeat(40)).await, None);
}

#[tokio::test]
async fn a_project_has_guides_written_as_it_says() {
    let place = Place::new(Duration::ZERO, tour).await;
    let (root, detail) = changed(place.dir.path());
    let project = ProjectId::new();
    let own = OwnWriting { guide_words: Some("Long.".into()), ..OwnWriting::default() };
    let on = Writing { guides: true, guide_words: "Short.".into(), ..Writing::default() };
    place.engine.writing(Some(Writing { projects: [(project, own)].into(), ..on })).await.unwrap();
    let guiding = place.engine.ask(|reply| Message::Guiding { project, reply }).await.unwrap();
    place.engine.begin_guide(root, guiding, detail.clone()).await.unwrap();
    ended(&place, &detail).await;
    let asked = place.asked();
    assert!(asked[0].prompt.text.contains("preferences for guides:\nLong."));
}

#[tokio::test]
async fn an_agent_reads_a_guide_and_has_them_written_only_where_they_are_on() {
    let place = Place::new(Duration::ZERO, tour).await;
    let (root, detail) = changed(place.dir.path());
    let pull = detail.pull.clone().unwrap();
    let asks = json!({ "numbers": [7, 8] });
    let refused = place.engine.begin_guides(ProjectId::new(), &asks).await.unwrap_err();
    assert!(refused.message.contains("are off"));
    assert_eq!(place.engine.told_guide(&pull), "Pull request #7 has no guide.");

    place.engine.writing(Some(Writing { guides: true, ..Writing::default() })).await.unwrap();
    // One that cannot be written does not keep the others from it.
    let said = place.engine.begin_guides(ProjectId::new(), &asks).await.unwrap();
    assert!(said.starts_with("- #7: failed, ") && said.contains("\n- #8: failed, "), "{said}");
    begin(&place, &root, &detail).await;
    ended(&place, &detail).await;
    let told = place.engine.told_guide(&pull);
    assert!(told.contains("1. Logs") && told.contains("- log.rs:2-3"), "{told}");
    assert!(!told.contains("other commits"));
}

#[tokio::test]
async fn a_guide_that_fails_leaves_the_one_before() {
    let first = std::sync::atomic::AtomicBool::new(true);
    let place = Place::new(Duration::ZERO, move |it| {
        if first.swap(false, Ordering::SeqCst) { tour(it) } else { anyhow::bail!("You've hit your limit") }
    })
    .await;
    let (root, detail) = changed(place.dir.path());
    place.engine.writing(Some(Writing { guides: true, ..Writing::default() })).await.unwrap();
    begin(&place, &root, &detail).await;
    assert!(ended(&place, &detail).await.run.is_none());
    begin(&place, &root, &detail).await;
    let now = ended(&place, &detail).await;
    assert!(now.guide.is_some());
    assert!(matches!(now.run, Some(GuideRun::Failed { said, .. }) if said == "You've hit your limit"));
}

#[tokio::test]
async fn an_account_writes_no_guides_where_it_is_off() {
    let place = Place::new(Duration::ZERO, tour).await;
    place.engine.writing(Some(Writing { guides: true, ..Writing::default() })).await.unwrap();
    let (without, other) = (ProjectId::new(), ProjectId::new());
    let setup = AccountSetup { projects: [(without, false)].into(), ..AccountSetup::default() };
    place.engine.set_up_account("scripted".into(), setup).await.unwrap();
    let guiding = async |project| place.engine.ask(|reply| Message::Guiding { project, reply }).await;
    assert_eq!(guiding(without).await.err(), Some(Reason::NoWriter.into()));
    assert!(guiding(other).await.is_ok());
}
