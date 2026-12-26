//! Texts that a model writes, with a provider that answers from a script.

use std::sync::Mutex;

use crucible_agent::question::{Answering, Purpose, Question};
use crucible_proto::{Model, Naming, OwnWriting, Writing};
use serde_json::{Value, json};

use super::*;

type Script = Box<dyn Fn(&Question) -> Result<Value> + Send + Sync>;

/// The scripted agent, which can also write.
struct Author {
    asked: Mutex<Vec<Question>>,
    script: Script,
    /// How long it thinks.
    slow: Duration,
}

impl Provider for Author {
    fn account(&self) -> Account {
        let mut account = Scripted.account();
        (account.capabilities.writes, account.capabilities.studies) = (true, true);
        account.models = vec![Model::new("mini", "Mini")];
        account
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        Scripted.open(spec, events)
    }

    fn question(&self, question: Question) -> Option<Answering> {
        let (answer, slow) = ((self.script)(&question), self.slow);
        self.asked.lock().unwrap().push(question);
        Some(Box::pin(async move {
            tokio::time::sleep(slow).await;
            answer
        }))
    }
}

/// A daemon with one thread.
pub(super) struct Place {
    pub dir: tempfile::TempDir,
    author: Arc<Author>,
    pub engine: Engine,
    thread: ThreadId,
}

impl Place {
    pub async fn new(
        slow: Duration,
        script: impl Fn(&Question) -> Result<Value> + Send + Sync + 'static,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let author = Arc::new(Author { asked: Mutex::default(), script: Box::new(script), slow });
        let providers: Providers = BTreeMap::from([("scripted".into(), author.clone() as Arc<dyn Provider>)]);
        let attachments = Attachments::new(dir.path().join("attachments"));
        let profile = Profile::new(dir.path().to_owned());
        let opened = opened(Store::in_memory().unwrap());
        let (engine, _) = start(opened, providers, &profile, attachments, Terminals::new(), None).unwrap();
        let thread = ThreadId::new();
        let create = Command::CreateThread {
            id: thread,
            project: None,
            account: "scripted".into(),
            workdir: dir.path().to_string_lossy().into_owned(),
            model: None,
            effort: None,
            mode: Mode::Supervised,
            branch: None,
            base: None,
            origin: None,
            beside: None,
            remote: None,
        };
        engine.run(CommandId::new(), create).await.unwrap();
        Self { dir, author, engine, thread }
    }

    async fn title(&self) -> String {
        let Ok((Reply::Snapshot { overview, .. }, _)) = self.engine.subscribe(None).await else { panic!() };
        overview.threads.into_iter().find(|it| it.id == self.thread).unwrap().title
    }

    pub fn asked(&self) -> Vec<Question> {
        self.author.asked.lock().unwrap().clone()
    }
}

fn titled(title: &str) -> Result<Value> {
    Ok(json!({ "title": title }))
}

#[tokio::test(start_paused = true)]
async fn a_new_thread_gets_a_title_and_later_messages_change_nothing() {
    let place = Place::new(Duration::from_secs(5), |_| titled("\"Login Page\"")).await;
    let set = Writing { titles: "Two words.".into(), ..Writing::default() };
    place.engine.writing(Some(set)).await.unwrap();
    send(&place.engine, place.thread, "say please fix the page\nwhere people log in").await;
    assert_eq!(place.title().await, "say please fix the page", "until the model has one");
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(place.title().await, "Login Page");
    send(&place.engine, place.thread, "say and now something else").await;
    let asked = place.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!((asked[0].purpose, asked[0].model.as_str()), (Purpose::Title, "mini"));
    assert!(
        asked[0].prompt.text.contains("where people log in\n\nTitle instructions from the user:\nTwo words.")
    );
    assert!(asked[0].folder.is_dir(), "the programs start there");
}

#[tokio::test(start_paused = true)]
async fn a_name_from_the_user_stays() {
    let place = Place::new(Duration::from_secs(5), |_| titled("From the model")).await;
    send(&place.engine, place.thread, "say one").await;
    let rename = Command::Rename { thread: place.thread, title: "Mine".into() };
    place.engine.run(CommandId::new(), rename).await.unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(place.title().await, "Mine");
    // It is only replaced when the user asks for that, and then from all that was said.
    place.engine.write_title(place.thread).await.unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(place.title().await, "From the model");
    let asked = &place.asked()[1].prompt.text;
    assert!(
        asked.contains("The previous title was \"Mine\"")
            && asked.contains("USER:\nsay one\n\nASSISTANT:\none")
    );
}

#[tokio::test(start_paused = true)]
async fn the_first_line_stays_if_nothing_can_be_written() {
    let place = Place::new(Duration::ZERO, |_| anyhow::bail!("status 500")).await;
    assert!(place.engine.write_title(place.thread).await.is_err(), "nothing was said yet");
    send(&place.engine, place.thread, "say one").await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!((place.title().await.as_str(), place.asked().len()), ("say one", 3));
    let failure = place.engine.write_title(place.thread).await.unwrap_err();
    assert_eq!(failure.message, "status 500");

    let place = Place::new(Duration::ZERO, |_| anyhow::bail!("You've hit your usage limit")).await;
    send(&place.engine, place.thread, "say one").await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert_eq!(place.asked().len(), 1, "it would say the same again");
}

#[tokio::test(start_paused = true)]
async fn a_scripted_thread_never_reaches_a_real_model() {
    let dir = tempfile::tempdir().unwrap();
    let asked = Arc::new(AtomicUsize::new(0));
    struct Real(Arc<AtomicUsize>);
    impl Provider for Real {
        fn account(&self) -> Account {
            let mut account = Scripted.account();
            (account.id, account.provider) = ("codex".into(), "codex".into());
            account.capabilities.writes = true;
            account.models = vec![Model::new("gpt-6-luna", "Luna")];
            account
        }
        fn open(&self, _: &SessionSpec, _: Events) -> Result<Box<dyn Session>> {
            anyhow::bail!("not in this test")
        }
        fn question(&self, _: Question) -> Option<Answering> {
            self.0.fetch_add(1, Ordering::SeqCst);
            None
        }
    }
    let providers: Providers = BTreeMap::from([
        ("scripted".into(), Arc::new(Scripted) as Arc<dyn Provider>),
        ("codex".into(), Arc::new(Real(asked.clone())) as Arc<dyn Provider>),
    ]);
    let attachments = Attachments::new(dir.path().join("attachments"));
    let profile = Profile::new(dir.path().to_owned());
    let opened = opened(Store::in_memory().unwrap());
    let (engine, _) = start(opened, providers, &profile, attachments, Terminals::new(), None).unwrap();
    let Reply::Writing(now) = engine.writing(None).await.unwrap() else { panic!() };
    assert_eq!(now.writer.unwrap().model, "gpt-6-luna", "others would get it");
    let thread = ThreadId::new();
    let create = Command::CreateThread {
        id: thread,
        project: None,
        account: "scripted".into(),
        workdir: dir.path().to_string_lossy().into_owned(),
        model: None,
        effort: None,
        mode: Mode::Supervised,
        branch: None,
        base: None,
        origin: None,
        beside: None,
        remote: None,
    };
    engine.run(CommandId::new(), create).await.unwrap();
    send(&engine, thread, "say one").await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(engine.write_title(thread).await.is_err());
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}

/// A project with a repository, and a daemon in it.
struct Yard {
    place: Place,
    root: PathBuf,
    project: ProjectId,
}

impl Yard {
    async fn new(
        slow: Duration,
        script: impl Fn(&Question) -> Result<Value> + Send + Sync + 'static,
    ) -> Self {
        let place = Place::new(slow, script).await;
        let root = place.dir.path().join("project");
        repository(&root);
        let project = ProjectId::new();
        let folder = root.to_string_lossy().into_owned();
        let add = Command::AddProject { id: project, name: "p".into(), root: folder };
        place.engine.run(CommandId::new(), add).await.unwrap();
        place.engine.run(CommandId::new(), Command::TrustProject { project, trusted: true }).await.unwrap();
        Self { place, root, project }
    }

    /// A new thread with a worktree, once its first turn has ended.
    async fn thread(&self, branch: impl Fn(&str) -> String, text: &str) -> Thread {
        let thread = self.create(branch).await;
        self.say(thread, text).await
    }

    async fn create(&self, branch: impl Fn(&str) -> String) -> ThreadId {
        let thread = ThreadId::new();
        let id = thread.to_string();
        let create = Command::CreateThread {
            id: thread,
            project: Some(self.project),
            account: "scripted".into(),
            workdir: self.place.dir.path().join("trees").join(&id).to_string_lossy().into_owned(),
            model: None,
            effort: None,
            mode: Mode::Supervised,
            branch: Some(branch(&id[id.len() - 6..])),
            base: None,
            origin: None,
            beside: None,
            remote: None,
        };
        self.place.engine.run(CommandId::new(), create).await.unwrap();
        thread
    }

    /// Git takes the time it needs, so this waits for the end of the turn.
    async fn say(&self, thread: ThreadId, text: &str) -> Thread {
        let (text, attachments, delivery) = (text.into(), Vec::new(), Delivery::Queue);
        let command = Command::Send { thread, text, attachments, delivery };
        self.place.engine.run(CommandId::new(), command).await.unwrap();
        loop {
            let Ok((Reply::Snapshot { overview, .. }, _)) = self.place.engine.subscribe(None).await else {
                panic!()
            };
            if overview.turns.iter().any(|it| it.thread == thread && !it.state.is_active()) {
                return overview.threads.into_iter().find(|it| it.id == thread).unwrap();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    fn branches(&self) -> String {
        git(&self.root, &["branch", "--list", "--format=%(refname:short)"])
    }
}

fn answered(question: &Question, branch: &str) -> Result<Value> {
    match question.purpose {
        Purpose::Branch => Ok(json!({ "branch": branch })),
        _ => anyhow::bail!("not asked here"),
    }
}

fn all(message: &str, write: bool) -> Part {
    Part { message: message.into(), write, paths: None, apart: false }
}

#[tokio::test]
async fn a_new_worktree_gets_a_branch_with_a_name_that_fits() {
    let yard = Yard::new(Duration::ZERO, |it| answered(it, "Fix the Login")).await;
    let made_up = |end: &str| format!("crucible/say-{end}");
    let first = yard.thread(made_up, "say one").await;
    assert_eq!(first.branch.as_deref(), Some("crucible/fix-the-login"));
    assert_eq!(
        git(Path::new(&first.workdir), &["branch", "--show-current"]).trim(),
        "crucible/fix-the-login"
    );
    let second = yard.thread(made_up, "say one").await;
    assert_eq!(second.branch.as_deref(), Some("crucible/fix-the-login-2"));
    // Those that say more than words of the message stay.
    let issue = yard.thread(|end| format!("crucible/issue-7-crash-{end}"), "Issue #7: Crash\nsay one").await;
    let chosen = yard.thread(|_| "mine".into(), "say one").await;
    assert!(issue.branch.unwrap().starts_with("crucible/issue-7-crash-"));
    assert_eq!(chosen.branch.as_deref(), Some("mine"));
    // The pull request would close an issue that has nothing to do with it.
    let words = yard.thread(|end| format!("crucible/issue-2-of-{end}"), "Issue 2 of the list\nsay one").await;
    assert_eq!(words.branch.as_deref(), Some("crucible/fix-the-login-3"));
    assert_eq!(yard.branches().lines().count(), 6, "with main, and nothing is left over");
    // Later messages find the worktree and its name.
    let asked = |yard: &Yard| yard.place.asked().iter().filter(|it| it.purpose == Purpose::Branch).count();
    let before = asked(&yard);
    yard.say(first.id, "say two").await;
    assert_eq!((before, asked(&yard)), (3, 3));
}

#[tokio::test]
async fn the_users_way_of_naming_holds_without_a_model_too() {
    let yard = Yard::new(Duration::ZERO, |_| anyhow::bail!("status 403")).await;
    let ways = |naming, prefix: &str| Writing { naming, prefix: prefix.into(), ..Writing::default() };
    let made_up = |end: &str| format!("crucible/say-one-{end}");
    yard.place.engine.writing(Some(ways(Naming::Prefix, "me/work/"))).await.unwrap();
    let thread = yard.thread(made_up, "say one").await;
    let end = &thread.id.to_string()[30..];
    assert_eq!(thread.branch.unwrap(), format!("me/work/say-one-{end}"));
    let own = OwnWriting { prefix: Some("team".into()), ..OwnWriting::default() };
    let projects = [(yard.project, own)].into();
    let writing = Writing { projects, ..ways(Naming::Prefix, "me") };
    yard.place.engine.writing(Some(writing)).await.unwrap();
    assert!(yard.thread(made_up, "say one").await.branch.unwrap().starts_with("team/say-one-"));
    yard.place.engine.writing(Some(ways(Naming::Kind, "me"))).await.unwrap();
    assert!(yard.thread(made_up, "say one").await.branch.unwrap().starts_with("crucible/say-one-"));
}

#[tokio::test]
async fn a_name_that_git_does_not_take_is_none() {
    let yard = Yard::new(Duration::ZERO, |it| answered(it, "not a name")).await;
    yard.place.engine.writing(Some(Writing { naming: Naming::Own, ..Writing::default() })).await.unwrap();
    let thread = yard.thread(|end| format!("crucible/say-{end}"), "say one").await;
    assert!(thread.branch.unwrap().starts_with("crucible/say-"));
}

#[tokio::test]
async fn nobody_has_to_wait_for_a_name() {
    let yard = Yard::new(Duration::from_secs(600), |it| answered(it, "too late")).await;
    let thread = yard.create(|end| format!("crucible/say-{end}")).await;
    let (text, attachments, delivery) = ("say one".into(), Vec::new(), Delivery::Queue);
    let engine = &yard.place.engine;
    engine.run(CommandId::new(), Command::Send { thread, text, attachments, delivery }).await.unwrap();
    while yard.branches().lines().count() < 2 {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    engine.run(CommandId::new(), Command::Stop { thread }).await.unwrap();
    // The worktree is there now, so the next message begins at once.
    let thread = yard.say(thread, "say two").await;
    assert!(thread.branch.unwrap().starts_with("crucible/say-"));
    let asked = yard.place.asked();
    assert_eq!(asked.iter().filter(|it| it.purpose == Purpose::Branch).count(), 1);
}

#[tokio::test]
async fn a_commit_without_a_message_says_what_changed() {
    let yard = Yard::new(Duration::ZERO, |it| match it.purpose {
        Purpose::Commit if it.prompt.text.contains("+secret") => anyhow::bail!("status 403"),
        Purpose::Commit => Ok(json!({ "subject": "Add a page.", "body": "- one\n- two" })),
        _ => anyhow::bail!("not asked here"),
    })
    .await;
    let engine = &yard.place.engine;
    let thread = yard.thread(|_| "work".into(), "say one").await;
    let tree = Path::new(&thread.workdir);
    git(&yard.root, &["config", "user.name", "Test"]);
    git(&yard.root, &["config", "user.email", "test@example.invalid"]);
    git(&yard.root, &["config", "commit.gpgsign", "false"]);
    let last = || git(tree, &["log", "-1", "--format=%B"]).trim().to_owned();

    std::fs::write(tree.join("page"), "hello").unwrap();
    assert!(engine.commit(thread.id, all(" ", false)).await.is_err(), "nobody asked for a message");
    engine.commit(thread.id, all(" ", true)).await.unwrap();
    assert_eq!(last(), "Add a page\n\n- one\n- two");
    let asked = |yard: &Yard| -> Vec<String> {
        let asked = yard.place.asked().into_iter().filter(|it| it.purpose == Purpose::Commit);
        asked.map(|it| it.prompt.text).collect()
    };
    let first = asked(&yard).remove(0);
    assert!(first.contains("from this repository:\nfirst\n\nBranch: work\n"), "{first}");
    assert!(first.contains("Staged files:\nA\tpage\n") && first.contains("+hello"));

    std::fs::write(tree.join("page"), "mine").unwrap();
    engine.commit(thread.id, all("My own words", true)).await.unwrap();
    assert_eq!((last().as_str(), asked(&yard).len()), ("My own words", 1));
    // Without a model it is called like the thread, and nothing is said about that.
    std::fs::write(tree.join("page"), "secret").unwrap();
    engine.commit(thread.id, all("", true)).await.unwrap();
    assert_eq!((last().as_str(), asked(&yard).len()), ("say one", 2));

    // What only this project wants counts for it alone.
    let own = OwnWriting {
        style: Some(crucible_proto::Style::Own),
        style_words: Some("Always rhyme.".into()),
        ..OwnWriting::default()
    };
    let writing = Writing { projects: [(yard.project, own)].into(), ..Writing::default() };
    let Ok(Reply::Writing(now)) = engine.writing(Some(writing)).await else { panic!() };
    assert_eq!(now.projects.keys().collect::<Vec<_>>(), [&yard.project]);
    assert!(now.projects[&yard.project].forge_writer.is_some());
    std::fs::write(tree.join("page"), "again").unwrap();
    engine.commit(thread.id, all("", true)).await.unwrap();
    assert!(asked(&yard)[2].contains("Always rhyme."));
}

#[tokio::test]
async fn a_pull_request_is_described_by_what_its_branch_changes() {
    let yard = Yard::new(Duration::ZERO, |it| match it.purpose {
        Purpose::Pull if it.prompt.text.contains("+secret") => anyhow::bail!("status 403"),
        Purpose::Pull => Ok(json!({ "title": "Add a page\n", "body": "## Why\nIt was missing." })),
        _ => anyhow::bail!("not asked here"),
    })
    .await;
    let engine = &yard.place.engine;
    let server = yard.place.dir.path().join("server");
    std::fs::create_dir(&server).unwrap();
    git(&server, &["init", "--quiet", "--bare"]);
    std::fs::write(yard.root.join("pull_request_template.md"), "## Why\n<!-- say it -->").unwrap();
    git(&yard.root, &["add", "."]);
    git(&yard.root, &["commit", "--quiet", "--message", "Add a form"]);
    git(&yard.root, &["remote", "add", "origin", &server.to_string_lossy()]);
    git(&yard.root, &["push", "--quiet", "origin", "main"]);
    let thread = yard.thread(|end| format!("crucible/issue-7-page-{end}"), "Issue #7: Page\nsay one").await;
    let tree = Path::new(&thread.workdir);
    let commit = |content: &str, title: &str| {
        std::fs::write(tree.join("page"), content).unwrap();
        git(tree, &["add", "."]);
        git(tree, &["commit", "--quiet", "--message", title]);
    };
    let words = async || {
        let Ok(Reply::Outgoing { outgoing: Some(found) }) = engine.outgoing(thread.id, false).await else {
            panic!()
        };
        engine.pull_words(thread.id, tree, &found).await.unwrap()
    };
    commit("hello", "Begin");
    let (title, body) = words().await;
    assert_eq!((title.as_str(), body.as_str()), ("Add a page", "Closes #7\n\n## Why\nIt was missing."));
    let asked = yard.place.asked().into_iter().rfind(|it| it.purpose == Purpose::Pull).unwrap().prompt.text;
    assert!(asked.contains("change request template:\n## Why\n<!-- say it -->"), "{asked}");
    assert!(
        asked.contains("USER:\nIssue #7: Page\nsay one\n\nASSISTANT:\n")
            && asked.contains("Base branch: main\n")
    );
    assert!(asked.contains(" Begin\n\nDiff stat:\n page | 1 +") && asked.contains("+hello"));

    commit("secret", "Go on");
    assert_eq!(words().await, ("Issue #7: Page".into(), "Closes #7\n\n- Begin\n- Go on".into()));
}

#[tokio::test(start_paused = true)]
async fn a_missing_sign_in_is_told_once_in_the_thread() {
    let place = Place::new(Duration::ZERO, |_| titled("Any")).await;
    send(&place.engine, place.thread, "server notes\nserver notes\nsay done").await;
    send(&place.engine, place.thread, "server notes").await;
    let Ok(Reply::Conversation(said)) = place.engine.conversation(place.thread).await else { panic!() };
    let told = said.items.iter().filter(|it| match &it.kind {
        ItemKind::Notice { text } => crucible_proto::wants_sign_in(text) == Some("notes"),
        _ => false,
    });
    assert_eq!(told.count(), 1);
}
