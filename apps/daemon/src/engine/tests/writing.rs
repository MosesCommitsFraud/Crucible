//! Texts that a model writes, with a provider that answers from a script.

use std::sync::Mutex;

use crucible_agent::question::{Answering, Purpose, Question};
use crucible_proto::{Model, Writing};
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
        account.capabilities.writes = true;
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
struct Place {
    _dir: tempfile::TempDir,
    author: Arc<Author>,
    engine: Engine,
    thread: ThreadId,
}

impl Place {
    async fn new(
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
        };
        engine.run(CommandId::new(), create).await.unwrap();
        Self { _dir: dir, author, engine, thread }
    }

    async fn title(&self) -> String {
        let Ok((Reply::Snapshot { overview, .. }, _)) = self.engine.subscribe(None).await else { panic!() };
        overview.threads.into_iter().find(|it| it.id == self.thread).unwrap().title
    }

    fn asked(&self) -> Vec<Question> {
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
    };
    engine.run(CommandId::new(), create).await.unwrap();
    send(&engine, thread, "say one").await;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(engine.write_title(thread).await.is_err());
    assert_eq!(asked.load(Ordering::SeqCst), 0);
}
