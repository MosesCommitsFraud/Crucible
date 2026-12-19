use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crucible_agent::Events;
use crucible_agent::scripted::Scripted;
use crucible_proto::{Account, Answer, Delivery, Mode};

use super::*;

/// Counts the sessions of the scripted provider and says what the test wants about their background work.
#[derive(Default)]
struct Watched {
    opened: AtomicUsize,
    continued: AtomicUsize,
    ended: Arc<AtomicUsize>,
    busy: Arc<AtomicBool>,
}

struct Watch {
    session: Box<dyn Session>,
    ended: Arc<AtomicUsize>,
    busy: Arc<AtomicBool>,
}

impl Provider for Watched {
    fn account(&self) -> Account {
        Scripted.account()
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        self.opened.fetch_add(1, Ordering::SeqCst);
        self.continued.fetch_add(usize::from(spec.native.is_some()), Ordering::SeqCst);
        let session = Scripted.open(spec, events)?;
        Ok(Box::new(Watch { session, ended: self.ended.clone(), busy: self.busy.clone() }))
    }
}

impl Session for Watch {
    fn send(&mut self, prompt: Prompt) -> Result<()> {
        self.session.send(prompt)
    }

    fn steer(&mut self, prompt: Prompt) -> Result<()> {
        self.session.steer(prompt)
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Result<()> {
        self.session.answer(native, answer)
    }

    fn interrupt(&mut self) -> Result<()> {
        self.session.interrupt()
    }

    fn busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    fn kill(&mut self) {
        self.ended.fetch_add(1, Ordering::SeqCst);
        self.session.kill();
    }
}

async fn send(engine: &Engine, thread: ThreadId, text: &str) {
    let command =
        Command::Send { thread, text: text.into(), attachments: Vec::new(), delivery: Delivery::Queue };
    engine.run(CommandId::new(), command).await.unwrap();
    // Time stands still in this test, unless everything waits for it.
    tokio::time::sleep(Duration::from_secs(1)).await;
}

#[tokio::test(start_paused = true)]
async fn a_resting_session_ends_and_the_next_message_continues_it() {
    let dir = tempfile::tempdir().unwrap();
    let provider = Arc::new(Watched::default());
    let providers: Providers = BTreeMap::from([("scripted".into(), provider.clone() as Arc<dyn Provider>)]);
    let store = Store::in_memory().unwrap();
    let attachments = Attachments::new(dir.path().join("attachments"));
    let (engine, stopped) =
        start(store, providers, &Profile::new(dir.path().to_owned()), attachments).unwrap();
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
    };
    engine.run(CommandId::new(), create).await.unwrap();
    let ended = || provider.ended.load(Ordering::SeqCst);

    send(&engine, thread, "say one").await;
    tokio::time::sleep(REST / 2).await;
    send(&engine, thread, "say two").await;
    tokio::time::sleep(REST - 2 * ROUND).await;
    assert_eq!(ended(), 0, "the second message counts");
    provider.busy.store(true, Ordering::SeqCst);
    tokio::time::sleep(2 * REST).await;
    assert_eq!(ended(), 0, "a command still runs in the background");
    provider.busy.store(false, Ordering::SeqCst);
    tokio::time::sleep(2 * ROUND).await;
    assert_eq!(ended(), 1);

    // A turn may take as long as it wants, and a question may wait.
    send(&engine, thread, "ask for a long time").await;
    assert_eq!(provider.opened.load(Ordering::SeqCst), 2);
    assert_eq!(provider.continued.load(Ordering::SeqCst), 1);
    tokio::time::sleep(3 * REST).await;
    assert_eq!(ended(), 1);

    engine.shut_down().await;
    stopped.await.unwrap();
}
