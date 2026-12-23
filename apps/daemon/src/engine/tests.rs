use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crucible_agent::Events;
use crucible_agent::scripted::Scripted;
use crucible_core::Decision;
use crucible_proto::{
    Account, AgentSession, AgentSessions, Answer, Clearing, Delivery, Mode, Project, TerminalId, Terms,
    Thread, Tool, ToolClass, ToolState,
};

use super::*;

mod guides;
mod troubles;
mod writing;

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

/// With what is in it.
fn opened(store: Store) -> (Store, State) {
    let state = store.load().unwrap();
    (store, state)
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
    let (engine, stopped) = start(
        opened(store),
        providers,
        &Profile::new(dir.path().to_owned()),
        attachments,
        Terminals::new(),
        None,
    )
    .unwrap();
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

    // The user can also end it, and nothing is lost with it.
    send(&engine, thread, "say three").await;
    engine.run(CommandId::new(), Command::Restart { thread }).await.unwrap();
    assert_eq!(ended(), 2);

    // A turn may take as long as it wants, and a question may wait.
    send(&engine, thread, "ask for a long time").await;
    assert_eq!(provider.opened.load(Ordering::SeqCst), 3);
    assert_eq!(provider.continued.load(Ordering::SeqCst), 2);
    tokio::time::sleep(3 * REST).await;
    let refused = engine.run(CommandId::new(), Command::Restart { thread }).await;
    assert_eq!(refused.err(), Some(Reason::Running.into()));
    assert_eq!(ended(), 2);

    engine.shut_down().await;
    stopped.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_program_is_only_replaced_while_nothing_works_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let provider = Arc::new(Watched::default());
    let providers: Providers = BTreeMap::from([("scripted".into(), provider.clone() as Arc<dyn Provider>)]);
    let attachments = Attachments::new(dir.path().join("attachments"));
    let profile = Profile::new(dir.path().to_owned());
    let store = opened(Store::in_memory().unwrap());
    let (engine, stopped) = start(store, providers, &profile, attachments, Terminals::new(), None).unwrap();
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
    tokio::time::sleep(ROUND).await;
    provider.busy.store(true, Ordering::SeqCst);
    assert_eq!(engine.hold("scripted", true).await, Err(Reason::AgentWorks.into()));
    assert_eq!(engine.rests().await, Ok(false));
    provider.busy.store(false, Ordering::SeqCst);
    assert_eq!(engine.rests().await, Ok(true));

    // The resting session lets go of the program, and no other takes it meanwhile.
    engine.hold("scripted", true).await.unwrap();
    assert_eq!(provider.ended.load(Ordering::SeqCst), 1);
    let again = || Command::Send {
        thread,
        text: "say two".into(),
        attachments: Vec::new(),
        delivery: Delivery::Queue,
    };
    let refused = engine.run(CommandId::new(), again()).await;
    assert_eq!(refused.err(), Some(Reason::Updating.into()));
    engine.hold("scripted", false).await.unwrap();
    engine.run(CommandId::new(), again()).await.unwrap();
    assert_eq!(provider.opened.load(Ordering::SeqCst), 2);

    engine.shut_down().await;
    stopped.await.unwrap();
}

#[tokio::test]
async fn an_account_that_is_switched_off_does_nothing_until_it_is_on_again() {
    let dir = tempfile::tempdir().unwrap();
    let provider = Arc::new(Watched::default());
    let providers: Providers = BTreeMap::from([("scripted".into(), provider.clone() as Arc<dyn Provider>)]);
    let attachments = Attachments::new(dir.path().join("attachments"));
    let profile = Profile::new(dir.path().to_owned());
    let store = opened(Store::in_memory().unwrap());
    let (engine, stopped) = start(store, providers, &profile, attachments, Terminals::new(), None).unwrap();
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
    let send = || Command::Send {
        thread,
        text: "say one".into(),
        attachments: Vec::new(),
        delivery: Delivery::Queue,
    };
    let set = async |off| {
        let setup = AccountSetup { off, ..AccountSetup::default() };
        let Reply::Accounts { accounts } = engine.set_up_account("scripted".into(), setup).await.unwrap()
        else {
            panic!("no accounts")
        };
        accounts[0].off()
    };
    assert!(set(true).await);
    assert_eq!(engine.run(CommandId::new(), send()).await.err(), Some(Reason::AccountOff.into()));
    assert_eq!(provider.opened.load(Ordering::SeqCst), 0);
    assert!(!set(false).await);
    engine.run(CommandId::new(), send()).await.unwrap();
    assert_eq!(provider.opened.load(Ordering::SeqCst), 1);

    // The agent's own login can be called something else as well.
    engine.rename_account("scripted".into(), "Mine".into()).await.unwrap();
    let Ok(Reply::Accounts { accounts }) = engine.accounts().await else { panic!("no accounts") };
    assert_eq!(accounts[0].name, "Mine");
    engine.rename_account("scripted".into(), " ".into()).await.unwrap();

    let Ok(Reply::Upkeep { checked: None, .. }) = engine.upkeep(None).await else { panic!("never checked") };
    engine.check_accounts().await.unwrap();
    let Ok(Reply::Upkeep { checked: Some(_), .. }) = engine.upkeep(None).await else { panic!("checked") };

    engine.shut_down().await;
    stopped.await.unwrap();
}

/// Keeps two sessions, of which it repeats only one.
struct Keeps(Watched, Arc<std::sync::Mutex<Vec<String>>>);

impl crucible_agent::Keeper for Keeps {
    fn list(&self, _: &Path, after: Option<&str>) -> Result<AgentSessions> {
        assert_eq!(after, None);
        let of = |it: &String| AgentSession { session: it.clone(), ..AgentSession::default() };
        Ok(AgentSessions { sessions: self.1.lock().unwrap().iter().map(of).collect(), next: None })
    }

    fn tell(&self, _: &Path, session: &str) -> Result<crucible_agent::past::Past> {
        let mut past = crucible_agent::past::Past::default();
        if session == "told" {
            past.say(true, "Paint it", 5);
            past.say(false, "Blue.", 5);
        }
        Ok(past)
    }

    fn forget(&self, _: &Path, session: &str) -> Result<()> {
        self.1.lock().unwrap().retain(|it| it != session);
        Ok(())
    }

    fn leaves(&self) -> bool {
        false
    }

    fn sign_out(&self) -> Result<()> {
        unreachable!("it does not offer that")
    }
}

impl Provider for Keeps {
    fn account(&self) -> Account {
        let mut account = Scripted.account();
        (account.capabilities.lists, account.capabilities.forgets) = (true, true);
        account
    }

    fn keeper(&self) -> Option<Box<dyn crucible_agent::Keeper>> {
        Some(Box::new(Keeps(Watched::default(), self.1.clone())))
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        self.0.open(spec, events)
    }
}

#[tokio::test]
async fn sessions_that_an_agent_keeps_become_threads() {
    let dir = tempfile::tempdir().unwrap();
    let all = ["told", "silent", "old"].map(str::to_owned).to_vec();
    let provider = Arc::new(Keeps(Watched::default(), Arc::new(std::sync::Mutex::new(all))));
    let providers: Providers = BTreeMap::from([("scripted".into(), provider as Arc<dyn Provider>)]);
    let attachments = Attachments::new(dir.path().join("attachments"));
    let profile = Profile::new(dir.path().to_owned());
    std::fs::create_dir_all(profile.database().parent().unwrap()).unwrap();
    let store = opened(Store::open(&profile.database()).unwrap());
    let (engine, stopped) = start(store, providers, &profile, attachments, Terminals::new(), None).unwrap();
    let project = ProjectId::new();
    let root = dir.path().to_string_lossy().into_owned();
    let create = Command::AddProject { id: project, name: "Boat".into(), root };
    engine.run(CommandId::new(), create).await.unwrap();
    let here = async || {
        let Ok(Reply::AgentSessions(listed)) = engine.agent_sessions("scripted", project, None).await else {
            panic!("no list")
        };
        listed.sessions.into_iter().map(|it| (it.session, it.here)).collect::<Vec<_>>()
    };
    let of = |it: &str| AgentSession { session: it.into(), title: Some("Hull".into()), ..Default::default() };
    for (session, threads) in [("told", 1), ("silent", 1), ("told", 0)] {
        let brought = engine.bring_session("scripted", project, of(session)).await.unwrap();
        assert_eq!(brought, Reply::Brought { threads, failed: 0 });
    }
    // One that a thread goes on with stays.
    let kept = engine.forget_session("scripted", project, "told".into()).await;
    assert_eq!(kept.err(), Some(Reason::SessionInUse.into()));
    engine.forget_session("scripted", project, "old".into()).await.unwrap();
    assert_eq!(here().await, [("told".into(), true), ("silent".into(), true)]);
    assert_eq!(engine.agent_sessions("other", project, None).await.err(), Some(Reason::NoAccount.into()));
    engine.shut_down().await;
    stopped.await.unwrap();

    let state = Store::open(&profile.database()).unwrap().load().unwrap();
    let threads: Vec<_> = state.threads.values().collect();
    assert_eq!(threads.len(), 2);
    assert!(threads.iter().all(|it| it.state == ThreadState::Active && it.title == "Hull"));
}

/// Its login is a file, which its program deletes to forget it.
struct Known(Watched, PathBuf);

impl Provider for Known {
    fn account(&self) -> Account {
        let there = self.1.exists();
        let problem = (!there).then(|| "Scripted is not signed in".to_owned());
        Account { email: there.then(|| "me@example.com".into()), problem, ..Scripted.account() }
    }

    fn sign_out(&self) -> Option<SignIn> {
        let (program, line) = if cfg!(windows) {
            ("cmd.exe", ["/C", "del %LOGIN%"])
        } else {
            ("/bin/sh", ["-c", "rm \"$LOGIN\""])
        };
        Some(SignIn {
            program: program.into(),
            arguments: line.map(str::to_owned).to_vec(),
            environment: vec![("LOGIN".into(), self.1.clone().into())],
        })
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        self.0.open(spec, events)
    }
}

#[tokio::test]
async fn signing_out_ends_what_works_with_the_account() {
    let dir = tempfile::tempdir().unwrap();
    let login = dir.path().join("login");
    std::fs::write(&login, "secret").unwrap();
    let provider = Arc::new(Known(Watched::default(), login.clone()));
    let providers: Providers = BTreeMap::from([("scripted".into(), provider.clone() as Arc<dyn Provider>)]);
    let attachments = Attachments::new(dir.path().join("attachments"));
    let profile = Profile::new(dir.path().to_owned());
    let store = opened(Store::in_memory().unwrap());
    let (engine, stopped) = start(store, providers, &profile, attachments, Terminals::new(), None).unwrap();
    let account = async || {
        let Ok(Reply::Accounts { mut accounts }) = engine.accounts().await else { panic!("no accounts") };
        accounts.remove(0)
    };
    let before = account().await;
    assert!(before.signs_out && before.email.as_deref() == Some("me@example.com"));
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
    let send =
        Command::Send { thread, text: "wait".into(), attachments: Vec::new(), delivery: Delivery::Queue };
    engine.run(CommandId::new(), send).await.unwrap();
    assert_eq!(provider.0.opened.load(Ordering::SeqCst), 1);

    // Its color is nothing that its program has to know.
    let color = |it: &str| AccountSetup { color: it.into(), ..AccountSetup::default() };
    assert!(engine.set_up_account("scripted".into(), color("#25g3eb")).await.is_err());
    engine.set_up_account("scripted".into(), color("#2563eb")).await.unwrap();
    assert_eq!(account().await.setup.unwrap().color, "#2563eb");

    engine.sign_out_account("scripted".into()).await.unwrap();
    assert_eq!(provider.0.ended.load(Ordering::SeqCst), 1);
    let after = account().await;
    assert!(!login.exists() && after.signed_out && !after.signs_out && after.email.is_none());
    // Its agent is not held any longer, and a failure is said.
    let failed = engine.sign_out_account("scripted".into()).await;
    assert!(cfg!(windows) || failed.is_err());

    engine.shut_down().await;
    stopped.await.unwrap();
}

fn git(folder: &Path, arguments: &[&str]) -> String {
    let identity =
        ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false"];
    let mut command = std::process::Command::new("git");
    let output = command.arg("-C").arg(folder).args(identity).args(arguments).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn repository(root: &Path) {
    std::fs::create_dir(root).unwrap();
    git(root, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(root.join(".gitignore"), ".env\n").unwrap();
    git(root, &["add", "."]);
    git(root, &["commit", "--quiet", "--message", "first"]);
}

fn project(root: &Path) -> Project {
    Project {
        id: ProjectId::new(),
        name: "p".into(),
        root: root.to_string_lossy().into_owned(),
        trusted: true,
        folder: None,
        keep_builds: false,
        tracked: Vec::new(),
        actions: Vec::new(),
        own_actions: false,
        setup: None,
        issues: None,
        icon: None,
        pinned: false,
        archived: false,
    }
}

/// A thread with a worktree of its own.
fn settled(project: &Project, tree: &Path, branch: &str) -> Thread {
    Thread {
        id: ThreadId::new(),
        project: Some(project.id),
        title: "t".into(),
        account: "scripted".into(),
        model: None,
        effort: None,
        extras: Default::default(),
        mode: Mode::default(),
        workdir: tree.to_string_lossy().into_owned(),
        branch: Some(branch.into()),
        base: None,
        origin: None,
        state: ThreadState::Settled,
        pinned: false,
        links: Vec::new(),
        watching: None,
        snoozed_until: None,
        resumes: None,
        stays: false,
        revived: None,
        settled: Some(1),
        restored: false,
        moved: false,
        work_on: None,
        was_away: false,
        lost: false,
        dropped: Vec::new(),
        kept: Vec::new(),
        background: Vec::new(),
        goal: None,
        unread: false,
        queue: Vec::new(),
        from: None,
        rewound: None,
        side: None,
        ahead: false,
        gone: None,
        forked: None,
        merged: Vec::new(),
        came: None,
        ran_on: None,
        brought: None,
        remote: None,
        native: None,
        generation: 0,
        created: 0,
        updated: 0,
    }
}

#[tokio::test]
async fn a_worktree_that_nobody_needs_goes_only_if_nothing_in_it_is_lost() {
    let dir = tempfile::tempdir().unwrap();
    let (root, profile) = (dir.path().join("project"), Profile::new(dir.path().join("data")));
    repository(&root);
    let tree = profile.worktrees().join("one");
    crucible_git::add_worktree(&root, &tree, "work", None).await.unwrap();

    let project = project(&root);
    let thread = settled(&project, &tree, "work");
    let place = TerminalPlace::Thread { thread: thread.id };
    let mut store = Store::in_memory().unwrap();
    let events = vec![Event::Project(project), Event::Thread(thread.clone())];
    store.commit(1, None, &Decision { events, ..Decision::default() }).unwrap();
    let providers: Providers = BTreeMap::from([("scripted".into(), Arc::new(Scripted) as Arc<dyn Provider>)]);
    let (attachments, terminals) = (Attachments::new(profile.attachments()), Terminals::new());
    let (engine, stopped) =
        start(opened(store), providers, &profile, attachments, terminals.clone(), None).unwrap();
    let tidied = async || {
        engine.clean_unused().await;
        match engine.last_storage().await.unwrap() {
            Reply::Storage(found) => found.tidied.first().map(|it| it.kept.as_ref().and_then(|it| it.reason)),
            other => panic!("{other:?}"),
        }
    };

    assert_eq!(tidied().await, None, "only if the user wants that");
    let set = async |clearing: Clearing| {
        let trees = Box::new(Trees { clearing, ..Trees::default() });
        engine.run(CommandId::new(), Command::SetTrees { trees }).await.unwrap();
    };
    let rules = Clearing { settled: Some(3), keep: Keep::Any, ..Clearing::default() };
    set(rules).await;
    std::fs::write(tree.join(".env"), "secret").unwrap();
    assert_eq!(tidied().await, Some(Some(Reason::Unsaved)));
    // What Git ignores does not matter to everybody, but new files do.
    set(Clearing { keep: Keep::Changes, ..rules }).await;
    std::fs::write(tree.join("new.txt"), "new").unwrap();
    assert_eq!(tidied().await, Some(Some(Reason::Unsaved)));
    std::fs::remove_file(tree.join("new.txt")).unwrap();
    let open = TerminalId::new();
    terminals.open(open, place, tree.clone(), (80, 24), None, Starts::Shell).unwrap();
    assert_eq!(tidied().await, Some(Some(Reason::Open)));
    terminals.close_in(place);
    assert!(tree.join(".gitignore").exists());
    assert_eq!(tidied().await, Some(None));
    assert!(!tree.exists());
    assert_eq!(git(&root, &["branch", "--list", "work"]).trim(), "work");

    // The next message makes it again, which takes Git as long as it takes.
    let mut live = engine.subscribe(None).await.unwrap().1;
    let (text, delivery) = ("say back".into(), Delivery::Queue);
    let message = Command::Send { thread: thread.id, text, attachments: Vec::new(), delivery };
    engine.run(CommandId::new(), message).await.unwrap();
    let ended = async {
        while !matches!(live.live.recv().await.unwrap().1, Event::Turn(turn) if turn.ended.is_some()) {}
    };
    tokio::time::timeout(Duration::from_secs(60), ended).await.expect("the turn did not end");
    assert!(tree.join(".gitignore").exists());

    // With a deleted thread goes what was kept of its files, but not its branch.
    let kept = || git(&root, &["for-each-ref", "refs/crucible"]);
    let soon = async |done: &dyn Fn() -> bool| {
        for _ in 0..600 {
            if done() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    };
    assert!(soon(&|| kept().contains("/end")).await);
    engine.run(CommandId::new(), Command::DeleteThread { thread: thread.id }).await.unwrap();
    assert!(soon(&|| kept().is_empty()).await);
    assert_eq!(git(&root, &["branch", "--list", "work"]).trim_matches(['+', ' ', '\n']), "work");
    engine.shut_down().await;
    stopped.await.unwrap();
}

#[tokio::test]
async fn a_project_takes_what_is_new_on_its_server_only_if_the_user_wants_it() {
    let dir = tempfile::tempdir().unwrap();
    let [root, server, other] = ["project", "server", "other"].map(|it| dir.path().join(it));
    repository(&root);
    let at = |it: &Path| it.to_string_lossy().into_owned();
    git(dir.path(), &["clone", "--quiet", "--bare", &at(&root), &at(&server)]);
    git(dir.path(), &["clone", "--quiet", &at(&server), &at(&other)]);
    git(&root, &["remote", "add", "origin", &at(&server)]);
    git(&root, &["fetch", "--quiet"]);
    git(&root, &["branch", "--quiet", "--set-upstream-to", "origin/main"]);
    std::fs::write(other.join("new.txt"), "new").unwrap();
    git(&other, &["add", "."]);
    git(&other, &["commit", "--quiet", "--message", "second"]);
    git(&other, &["push", "--quiet"]);

    let project = project(&root);
    let mut store = Store::in_memory().unwrap();
    let events = vec![Event::Project(project.clone())];
    store.commit(1, None, &Decision { events, ..Decision::default() }).unwrap();
    let profile = Profile::new(dir.path().join("data"));
    let attachments = Attachments::new(profile.attachments());
    let (engine, stopped) =
        start(opened(store), Providers::new(), &profile, attachments, Terminals::new(), None).unwrap();
    // The screen may be locked while this runs.
    let chores = Chores { locked: false, saving: false, ..Chores::default() };
    let terms = Command::SetTerms { terms: Terms { chores, ..Terms::default() } };
    engine.run(CommandId::new(), terms).await.unwrap();
    let behind = async || {
        let Reply::Tracking { tracking } = engine.tracking(project.id, true).await.unwrap() else { panic!() };
        tracking.unwrap().behind
    };
    assert_eq!((behind().await, root.join("new.txt").exists()), (1, false));
    let repos = Repos { pull: true, ..Repos::default() };
    engine.run(CommandId::new(), Command::SetRepos { repos: Box::new(repos) }).await.unwrap();
    assert_eq!((behind().await, root.join("new.txt").exists()), (0, true));
    engine.shut_down().await;
    let _ = stopped.await;
}

#[tokio::test]
async fn a_worktree_is_made_where_the_user_wants_it_and_goes_with_its_thread() {
    let dir = tempfile::tempdir().unwrap();
    let [root, server, other, place] = ["project", "server", "other", "trees"].map(|it| dir.path().join(it));
    let profile = Profile::new(dir.path().join("data"));
    repository(&root);
    let at = |it: &Path| it.to_string_lossy().into_owned();
    git(dir.path(), &["clone", "--quiet", "--bare", &at(&root), &at(&server)]);
    git(&root, &["remote", "add", "origin", &at(&server)]);
    // Somebody else went on meanwhile.
    git(dir.path(), &["clone", "--quiet", &at(&server), &at(&other)]);
    std::fs::write(other.join("new.txt"), "new").unwrap();
    git(&other, &["add", "."]);
    git(&other, &["commit", "--quiet", "--message", "second"]);
    git(&other, &["push", "--quiet"]);

    let project = project(&root);
    let mut store = Store::in_memory().unwrap();
    let events = vec![Event::Project(project.clone())];
    store.commit(1, None, &Decision { events, ..Decision::default() }).unwrap();
    let providers: Providers = BTreeMap::from([("scripted".into(), Arc::new(Scripted) as Arc<dyn Provider>)]);
    let attachments = Attachments::new(profile.attachments());
    let (engine, stopped) =
        start(opened(store), providers, &profile, attachments, Terminals::new(), None).unwrap();
    let set = async |folder: String| {
        let clearing = Clearing { deleted: true, ..Clearing::default() };
        let trees = Box::new(Trees { folder, clearing, ..Trees::default() });
        engine.run(CommandId::new(), Command::SetTrees { trees }).await
    };
    assert_eq!(set("trees".into()).await.unwrap_err().reason, Some(Reason::NoWholePath));
    set(at(&place)).await.unwrap();

    let mut live = engine.subscribe(None).await.unwrap().1;
    let mut begin = async |branch: &str| {
        let thread = ThreadId::new();
        let create = Command::CreateThread {
            id: thread,
            project: Some(project.id),
            account: "scripted".into(),
            workdir: at(&root),
            model: None,
            effort: None,
            mode: Mode::Supervised,
            branch: Some(branch.into()),
            base: None,
            origin: None,
            beside: None,
            remote: None,
        };
        engine.run(CommandId::new(), create).await.unwrap();
        let (text, delivery) = ("say back".into(), Delivery::Queue);
        let message = Command::Send { thread, text, attachments: Vec::new(), delivery };
        engine.run(CommandId::new(), message).await.unwrap();
        let mut folder = None;
        let ended = async {
            loop {
                match live.live.recv().await.unwrap().1 {
                    Event::Thread(it) if it.id == thread => folder = Some(PathBuf::from(it.workdir)),
                    Event::Turn(turn) if turn.ended.is_some() => break,
                    _ => {}
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(60), ended).await.expect("the turn did not end");
        (thread, folder.unwrap())
    };
    let (thread, tree) = begin("work").await;
    assert_eq!(tree.parent(), Some(place.as_path()));
    assert!(tree.join("new.txt").exists() && !root.join("new.txt").exists());
    let gone = async |tree: &Path| {
        for _ in 0..600 {
            if !tree.exists() {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    };
    engine.run(CommandId::new(), Command::DeleteThread { thread }).await.unwrap();
    assert!(gone(&tree).await);

    // One with something new in it stays, and so does what else is in a folder of the user's.
    let (thread, tree) = begin("more").await;
    std::fs::write(tree.join("mine.txt"), "mine").unwrap();
    std::fs::create_dir(place.join("photos")).unwrap();
    engine.run(CommandId::new(), Command::DeleteThread { thread }).await.unwrap();
    let told = async {
        loop {
            let Reply::Storage(found) = engine.last_storage().await.unwrap() else { unreachable!() };
            let news = found.tidied.into_iter().find(|it| Path::new(&it.path) == tree);
            match news {
                Some(it) => break it,
                None => tokio::time::sleep(Duration::from_millis(20)).await,
            }
        }
    };
    let told = tokio::time::timeout(Duration::from_secs(60), told).await.unwrap();
    assert_eq!(told.kept.and_then(|it| it.reason), Some(Reason::Unsaved));
    assert!(tree.join("mine.txt").exists());
    assert!(engine.remove_leftover(&place.join("photos"), true).await.is_err());
    engine.remove_leftover(&tree, true).await.unwrap();
    assert!(!tree.exists() && place.join("photos").exists());
    engine.shut_down().await;
    stopped.await.unwrap();
}

#[tokio::test]
async fn a_worktree_goes_right_after_another_thread_was_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let (root, profile) = (dir.path().join("project"), Profile::new(dir.path().join("data")));
    repository(&root);
    let project = project(&root);
    let mut threads = Vec::new();
    for name in ["one", "two", "three"] {
        let tree = profile.worktrees().join(name);
        crucible_git::add_worktree(&root, &tree, name, None).await.unwrap();
        threads.push(settled(&project, &tree, name));
    }
    let [deleted, next, last] = threads.try_into().unwrap();
    git(&root, &["update-ref", &format!("{PREFIX}{}/kept", deleted.id), "HEAD"]);
    let mut store = Store::in_memory().unwrap();
    let mut events = vec![Event::Project(project)];
    events.extend([&deleted, &next, &last].map(|it| Event::Thread(it.clone())));
    store.commit(1, None, &Decision { events, ..Decision::default() }).unwrap();
    let providers: Providers = BTreeMap::from([("scripted".into(), Arc::new(Scripted) as Arc<dyn Provider>)]);
    let attachments = Attachments::new(profile.attachments());
    let (engine, stopped) =
        start(opened(store), providers, &profile, attachments, Terminals::new(), None).unwrap();

    engine.run(CommandId::new(), Command::DeleteThread { thread: deleted.id }).await.unwrap();
    engine.remove_worktree(next.id, false).await.unwrap();
    assert!(!Path::new(&next.workdir).exists());

    // However long the other one takes, up to a limit.
    let placing = engine.ask(|reply| Message::Owners { reply }).await.unwrap().placing;
    let left = Path::new(&deleted.workdir);
    let held = placing.clone().lock_owned().await;
    tokio::time::pause();
    for refused in [
        engine.remove_worktree(last.id, false).await,
        engine.move_thread(last.id, None, false).await,
        engine.remove_leftover(left, false).await,
    ] {
        assert_eq!(refused.unwrap_err().reason, Some(Reason::Placing));
    }
    tokio::time::resume();
    let freed = async |held| {
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(left.exists() && Path::new(&last.workdir).exists());
        drop(held);
    };
    tokio::join!(engine.move_thread(last.id, None, false), freed(held)).0.unwrap();
    // It is in the project now, and nobody owns its worktree any more.
    let held = placing.clone().lock_owned().await;
    tokio::join!(engine.remove_leftover(Path::new(&last.workdir), false), freed(held)).0.unwrap();
    assert!(!Path::new(&last.workdir).exists());
    engine.remove_leftover(left, false).await.unwrap();
    assert!(!left.exists());
    engine.shut_down().await;
    stopped.await.unwrap();
}

#[tokio::test]
async fn sizes_are_measured_again_after_a_turn_but_not_all_the_time() {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().to_owned());
    let providers: Providers = BTreeMap::from([("scripted".into(), Arc::new(Scripted) as Arc<dyn Provider>)]);
    let attachments = Attachments::new(dir.path().join("attachments"));
    let store = Store::open(&profile.database()).unwrap();
    let (engine, _stopped) =
        start(opened(store), providers, &profile, attachments, Terminals::new(), None).unwrap();
    let at = async || match engine.last_storage().await.unwrap() {
        Reply::Storage(found) => found.at,
        other => panic!("{other:?}"),
    };
    let until = async |wanted: Option<Time>| {
        let changed = async {
            while at().await == wanted {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), changed).await.expect("nothing was measured");
    };
    // The daily one comes first.
    engine.inbox.send(Message::Round).await.unwrap();
    until(None).await;

    let old = |at: Time| Message::Measured(Measured { at: Some(at), ..Measured::default() });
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
    let mut live = engine.subscribe(None).await.unwrap().1;
    let delivery = Delivery::Queue;
    let go = Command::Send { thread, text: "say done".into(), attachments: Vec::new(), delivery };
    engine.run(CommandId::new(), go).await.unwrap();
    while !matches!(live.live.recv().await.unwrap().1, Event::Turn(turn) if turn.ended.is_some()) {}

    let recent = now() - MEASURE / 2;
    engine.inbox.send(old(recent)).await.unwrap();
    engine.inbox.send(Message::Round).await.unwrap();
    assert_eq!(at().await, Some(recent), "not again so soon");
    engine.inbox.send(old(1)).await.unwrap();
    engine.inbox.send(Message::Round).await.unwrap();
    until(Some(1)).await;
    // Nothing was built since.
    engine.inbox.send(old(2)).await.unwrap();
    engine.inbox.send(Message::Round).await.unwrap();
    assert_eq!(at().await, Some(2));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(at().await, Some(2));
}

#[test]
fn a_thread_brought_back_is_settled_only_by_a_pull_request_that_ended_later() {
    assert!(ended_since(None, None));
    assert!(ended_since(Some(5), None));
    assert!(ended_since(Some(5), Some(4)));
    assert!(!ended_since(Some(4), Some(5)));
    assert!(!ended_since(None, Some(5)));
}

#[test]
fn the_second_account_with_the_same_login_says_so() {
    let account = |id: &str, provider: &str, own: bool, who: Option<u64>| Account {
        id: id.into(),
        provider: provider.into(),
        own,
        who,
        ..Scripted.account()
    };
    // The agent's own login counts as the first one, wherever it stands.
    let mut accounts = [
        account("a", "claude", true, Some(1)),
        account("claude", "claude", false, Some(1)),
        account("b", "claude", true, Some(2)),
        account("codex", "codex", false, Some(2)),
        account("c", "claude", true, None),
        account("d", "claude", true, None),
    ];
    same_logins(&mut accounts);
    let same: Vec<_> = accounts.iter().map(|it| it.same_as.as_deref()).collect();
    assert_eq!(same, [Some("claude"), None, None, None, None, None]);
    // Who it is stays here.
    assert!(!serde_json::to_string(&accounts[0]).unwrap().contains("who"));
}

#[tokio::test]
async fn images_of_a_tool_are_kept_as_files() {
    let folder = tempfile::tempdir().unwrap();
    let (events, reports) = mpsc::channel(8);
    let (inbox, mut messages) = mpsc::channel(8);
    let attachments = Attachments::new(folder.path().into());
    tokio::spawn(collect(ThreadId::new(), 1, reports, inbox, attachments));
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(2, 2).write_to(&mut png, image::ImageFormat::Png).unwrap();
    let png = png.into_inner();
    let all = vec![crucible_proto::Blob(png.clone()), crucible_proto::Blob(b"none".to_vec())];
    events.send(ProviderEvent::Pictures { call: "a".into(), all }).await.unwrap();
    for (call, count) in [("a", 1), ("b", 0), ("a", 1)] {
        let tool = Tool {
            call: call.into(),
            name: "Read".into(),
            class: ToolClass::Read,
            title: "a.png".into(),
            input: Default::default(),
            output: String::new(),
            diff: None,
            state: ToolState::Done,
            parent: None,
            images: Vec::new(),
        };
        events.send(ProviderEvent::Item { id: ItemId::new(), kind: ItemKind::Tool(tool) }).await.unwrap();
        let Some(Message::Provider { event: ProviderEvent::Item { kind: ItemKind::Tool(tool), .. }, .. }) =
            messages.recv().await
        else {
            panic!("the tool comes on")
        };
        assert_eq!(tool.images.len(), count);
        for it in tool.images {
            assert_eq!(std::fs::read(it.path).unwrap(), png);
        }
    }
}
