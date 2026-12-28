//! The daemon over its real socket, with a scripted provider.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use crucible_agent::Provider;
use crucible_agent::scripted::Scripted;
use crucible_client::connection::greet;
use crucible_client::{Client, ClientError, Profile, Update, Watching, transport};
use crucible_proto::*;
use crucible_term::Screen;
use crucibled::{Home, Providers, serve};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::task::JoinHandle;

/// Fails instead of hanging. On a busy computer a push alone may take half a minute.
async fn soon<F: Future>(future: F) -> F::Output {
    tokio::time::timeout(Duration::from_secs(60), future).await.expect("it took too long")
}

struct Daemon {
    profile: Profile,
    task: JoinHandle<()>,
}

impl Daemon {
    fn start(profile: &Profile) -> Self {
        let scripted: Arc<dyn Provider> = Arc::new(Scripted);
        let providers = Providers::from([("scripted".to_owned(), scripted)]);
        // The scripted agent only says the token; nothing runs the program.
        let home = Home::claim(profile.clone()).unwrap().with_own_tools(std::env::current_exe().unwrap());
        let task = tokio::spawn(async move { serve(home, providers).await.unwrap() });
        Self { profile: profile.clone(), task }
    }

    async fn stop(self) {
        let (client, _updates) = Client::start(&self.profile, "test");
        // The daemon may still be opening its socket.
        let stop = async {
            while client.call(Call::Shutdown).await.is_err() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            self.task.await.unwrap();
        };
        soon(stop).await;
    }
}

struct App {
    client: Client,
    updates: UnboundedReceiver<Update>,
    thread: ThreadId,
}

impl App {
    async fn open(profile: &Profile) -> Self {
        let (client, updates) = Client::start(profile, "test");
        let thread = ThreadId::new();
        soon(client.run(create(thread))).await.unwrap();
        Self { client, updates, thread }
    }

    /// The token of Crucible's own tools, as the scripted agent said it.
    async fn token(&self) -> String {
        let items = self.conversation().await.items;
        let token = items.iter().find_map(|it| match &it.kind {
            ItemKind::Text { text } => text.strip_prefix("token ").map(str::to_owned),
            _ => None,
        });
        token.expect("the session got a token")
    }

    async fn another_thread(&self) -> ThreadId {
        let thread = ThreadId::new();
        soon(self.client.run(create(thread))).await.unwrap();
        thread
    }

    async fn send(&self, text: &str) {
        let command = Command::Send {
            thread: self.thread,
            text: text.into(),
            attachments: Vec::new(),
            delivery: Delivery::Queue,
        };
        soon(self.client.run(command)).await.unwrap();
    }

    /// Reads updates until `wanted` finds what it looks for.
    async fn until<T>(&mut self, mut wanted: impl FnMut(&Update) -> Option<T>) -> T {
        let search = async {
            loop {
                let update = self.updates.recv().await.unwrap();
                if let Some(found) = wanted(&update) {
                    return found;
                }
            }
        };
        soon(search).await
    }

    /// What the agent asks next.
    async fn asked(&mut self) -> crucible_proto::Request {
        self.until(|update| match update {
            Update::Event { event: Event::RequestOpened(request), .. } => Some(request.clone()),
            _ => None,
        })
        .await
    }

    async fn turn(&mut self, state: TurnState) {
        self.until(|update| match update {
            Update::Event { event: Event::Turn(turn), .. } if turn.state == state => Some(()),
            _ => None,
        })
        .await;
    }

    async fn conversation(&self) -> Conversation {
        match soon(self.client.call(Call::Conversation {
            thread: self.thread,
            short: false,
            parts: false,
            before: None,
        }))
        .await
        .unwrap()
        {
            Reply::Conversation(conversation) => conversation,
            other => panic!("{other:?}"),
        }
    }
}

fn create(id: ThreadId) -> Command {
    Command::CreateThread {
        id,
        project: None,
        account: "scripted".into(),
        workdir: "/work".into(),
        branch: None,
        base: None,
        origin: None,
        beside: None,
        remote: None,
        model: None,
        effort: None,
        mode: Mode::Supervised,
    }
}

fn profile() -> (tempfile::TempDir, Profile) {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::new(dir.path().join("data"));
    (dir, profile)
}

#[tokio::test]
async fn a_turn_runs_from_message_to_answer() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("think about it\ntool ls\nsay all of these words arrive in order").await;
    app.turn(TurnState::Finished).await;
    let items = app.conversation().await.items;
    assert!(matches!(&items[1].kind, ItemKind::Thinking { done: true, .. }));
    assert!(matches!(&items[2].kind, ItemKind::Tool(tool) if tool.state == ToolState::Done));
    assert_eq!(items[3].kind, ItemKind::Text { text: "all of these words arrive in order".into() });
    daemon.stop().await;
}

#[tokio::test]
async fn a_command_repeated_after_a_lost_connection_counts_once() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let id = CommandId::new();
    let body = Command::AddProject { id: ProjectId::new(), name: "p".into(), root: "/p".into() };
    let message =
        |body| Frame::control(&ClientMessage { id: 1, call: Call::Run { command: id, body } }).unwrap();
    let hello = Hello::new("test", "0");

    let mut answers = Vec::new();
    for read_answer in [false, true, true] {
        let stream = transport::connect(&profile.endpoint()).await.unwrap();
        let (mut reader, mut writer, ..) = greet(stream, &hello, true).await.unwrap();
        writer.send(&message(body.clone())).await.unwrap();
        if read_answer {
            answers.push(soon(reader.next()).await.unwrap().unwrap().payload);
        }
        // Otherwise the connection ends without anyone knowing whether the command arrived.
    }
    assert_eq!(answers[0], answers[1]);
    assert!(String::from_utf8_lossy(&answers[0]).contains("accepted"));

    let other = Command::AddProject { id: ProjectId::new(), name: "q".into(), root: "/q".into() };
    let error = soon(app.client.call(Call::Run { command: id, body: other })).await.unwrap_err();
    assert!(matches!(error, ClientError::Refused(Failure { kind: FailureKind::Conflict, .. })));
    let (_client, mut updates) = Client::start(&profile, "second");
    assert!(matches!(soon(updates.recv()).await.unwrap(), Update::Met { .. }));
    match soon(updates.recv()).await.unwrap() {
        Update::Snapshot { overview, .. } => assert_eq!(overview.projects.len(), 1),
        other => panic!("{other:?}"),
    }
    daemon.stop().await;
}

#[tokio::test]
async fn a_restarted_daemon_shows_the_turn_as_interrupted_and_continues_on_request() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("ask rm -r build").await;
    app.turn(TurnState::Waiting).await;
    daemon.stop().await;

    // Sent while nobody listens: it is kept and delivered once the daemon is back.
    let (client, thread) = (app.client.clone(), app.thread);
    let rename =
        tokio::spawn(async move { client.run(Command::Rename { thread, title: "Renamed".into() }).await });
    let daemon = Daemon::start(&profile);
    soon(rename).await.unwrap().unwrap();
    let conversation = app.conversation().await;
    assert_eq!(conversation.turns.len(), 1);
    assert_eq!(conversation.turns[0].state, TurnState::Interrupted);

    app.send("say back again").await;
    app.turn(TurnState::Finished).await;
    assert_eq!(app.conversation().await.turns.len(), 2);
    daemon.stop().await;
}

#[tokio::test]
async fn a_turn_that_ended_with_the_daemon_goes_on_by_itself() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    daemon.stop().await;

    let daemon = Daemon::start(&profile);
    app.turn(TurnState::Finished).await;
    let turns = app.conversation().await.turns;
    assert_eq!(
        turns.iter().map(|it| it.state).collect::<Vec<_>>(),
        [TurnState::Interrupted, TurnState::Finished]
    );
    daemon.stop().await;
}

#[tokio::test]
async fn a_session_that_cannot_be_continued_is_replaced_by_one_that_hears_what_was_said() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("say The bridge is green.\nforget").await;
    app.turn(TurnState::Finished).await;
    daemon.stop().await;

    let daemon = Daemon::start(&profile);
    app.send("What did you say?").await;
    app.turn(TurnState::Finished).await;
    let conversation = app.conversation().await;
    assert_eq!(conversation.turns.len(), 2);
    let last = conversation.items.iter().filter(|it| it.turn == conversation.turns[1].id);
    let last: Vec<_> = last.map(|it| &it.kind).collect();
    assert_eq!(last.iter().filter(|it| matches!(it, ItemKind::User { .. })).count(), 1);
    assert!(last.contains(&&ItemKind::Notice { text: LOST.into() }));
    // It repeats what it hears.
    let hears =
        |what: &str| last.iter().any(|it| matches!(it, ItemKind::Text { text } if text.contains(what)));
    assert!(hears("Agent: The bridge is green.") && hears("What did you say?"));
    daemon.stop().await;
}

#[tokio::test]
async fn a_thread_that_a_limit_stopped_goes_on_once_it_is_over() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("limit 200").await;
    app.turn(TurnState::Failed).await;
    let turn = app.conversation().await.turns[0].id;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let resume = Command::Resume { thread: app.thread, turn, resumes: true };
    soon(app.client.run(resume.clone())).await.unwrap();
    app.turn(TurnState::Finished).await;
    assert_eq!(app.conversation().await.turns.len(), 2);
    assert!(soon(app.client.run(resume)).await.is_err(), "another turn is the last one now");
    daemon.stop().await;
}

#[tokio::test]
async fn closing_the_app_leaves_the_turn_running() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("ask make\nsay made").await;
    app.turn(TurnState::Waiting).await;
    let thread = app.thread;
    drop(app);

    let (client, updates) = Client::start(&profile, "again");
    let mut app = App { client, updates, thread };
    let request = app
        .until(|update| match update {
            Update::Snapshot { overview, .. } => Some(overview.requests.clone()),
            _ => None,
        })
        .await;
    assert_eq!(request.len(), 1);
    let answer = Command::Answer { thread, request: request[0].id, answer: Answer::Allow };
    soon(app.client.run(answer.clone())).await.unwrap();
    assert!(soon(app.client.run(answer)).await.is_err());
    app.turn(TurnState::Finished).await;
    let texts =
        app.conversation().await.items.iter().filter(|it| matches!(it.kind, ItemKind::Text { .. })).count();
    assert_eq!(texts, 1);
    daemon.stop().await;
}

#[tokio::test]
async fn a_stop_and_a_crash_end_only_their_own_turn() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut stopped = App::open(&profile).await;
    let mut crashed = App::open(&profile).await;
    let mut working = App::open(&profile).await;
    stopped.send("wait").await;
    working.send("ask ls").await;
    crashed.send("crash").await;
    soon(stopped.client.run(Command::Stop { thread: stopped.thread })).await.unwrap();
    stopped.turn(TurnState::Stopped).await;
    crashed.turn(TurnState::Interrupted).await;
    let thread = working.thread;
    working
        .until(|update| match update {
            Update::Event { event: Event::Turn(turn), .. } if turn.thread == thread => {
                (turn.state == TurnState::Waiting).then_some(())
            }
            _ => None,
        })
        .await;
    assert_eq!(working.conversation().await.turns[0].state, TurnState::Waiting);
    daemon.stop().await;
}

#[tokio::test]
async fn eight_threads_work_at_once_and_stopping_one_leaves_the_others() {
    const THREADS: usize = 8;
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let words = |of: usize| (0..40).map(|at| format!("t{of}w{at}")).collect::<Vec<_>>().join(" ");
    let mut apps = Vec::new();
    for of in 0..THREADS {
        let app = App::open(&profile).await;
        // Each asks first, so that all eight turns are open at the same moment, whatever the machine is busy with.
        app.send(&format!("ask make {of}\nslowly {}", words(of))).await;
        apps.push(app);
    }
    let state = |thread: ThreadId, wanted: TurnState| {
        move |update: &Update| match update {
            Update::Event { event: Event::Turn(turn), .. } if turn.thread == thread => {
                (turn.state == wanted).then_some(())
            }
            _ => None,
        }
    };
    for app in &mut apps {
        app.until(state(app.thread, TurnState::Waiting)).await;
    }
    // Someone who looks now sees eight turns that wait, each with its own question.
    let (client, mut updates) = Client::start(&profile, "looks");
    let overview = soon(async {
        loop {
            if let Some(Update::Snapshot { overview, .. }) = updates.recv().await {
                return overview;
            }
        }
    })
    .await;
    let waiting = overview.turns.iter().filter(|it| it.state == TurnState::Waiting).count();
    assert_eq!((waiting, overview.requests.len()), (THREADS, THREADS));

    // One is stopped, the others are allowed to go on, and they all write at once.
    let stopped = apps[0].thread;
    soon(client.run(Command::Stop { thread: stopped })).await.unwrap();
    for request in overview.requests.iter().filter(|it| it.thread != stopped) {
        let answer = Command::Answer { thread: request.thread, request: request.id, answer: Answer::Allow };
        soon(client.run(answer)).await.unwrap();
    }
    for (of, app) in apps.iter_mut().enumerate() {
        let ends = if of == 0 { TurnState::Stopped } else { TurnState::Finished };
        app.until(state(app.thread, ends)).await;
        let conversation = app.conversation().await;
        assert_eq!(conversation.turns[0].state, ends, "thread {of}");
        let said: Vec<_> = conversation
            .items
            .iter()
            .filter_map(|it| match &it.kind {
                ItemKind::Text { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        // Nobody's words end up with someone else, and none are lost on the way.
        if of == 0 {
            assert!(said.is_empty(), "thread {of}: {said:?}");
        } else {
            assert_eq!(said, [words(of).as_str()], "thread {of}");
        }
    }
    daemon.stop().await;
}

/// Fills the data folder named in `CRUCIBLE_FILL` with a project of ten threads that have talked, so that the
/// app can be measured with them by hand (`docs/measurements.md`). `CRUCIBLE_FILL_ROOT` names the project's folder.
#[tokio::test]
#[ignore = "fills a data folder for a measurement by hand"]
async fn fill_a_data_folder_with_ten_threads() {
    let (Ok(data), Ok(root)) = (std::env::var("CRUCIBLE_FILL"), std::env::var("CRUCIBLE_FILL_ROOT")) else {
        panic!("name the data folder in CRUCIBLE_FILL and the project's folder in CRUCIBLE_FILL_ROOT");
    };
    let profile = Profile::new(data);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let project = ProjectId::new();
    let add = Command::AddProject { id: project, name: "measured".into(), root: root.clone() };
    soon(app.client.run(add)).await.unwrap();
    soon(app.client.run(Command::TrustProject { project, trusted: true })).await.unwrap();
    let said = "say The writer kept its lines in a buffer and dropped them when the program ended. \
                It now flushes on drop, and a test reads the last line back from the file.";
    for of in 0..10 {
        app.thread = ThreadId::new();
        let Command::CreateThread { account, model, effort, mode, .. } = create(app.thread) else {
            unreachable!()
        };
        let create = Command::CreateThread {
            id: app.thread,
            project: Some(project),
            account,
            workdir: root.clone(),
            branch: None,
            base: None,
            origin: None,
            beside: None,
            remote: None,
            model,
            effort,
            mode,
        };
        soon(app.client.run(create)).await.unwrap();
        // Three turns each, with thoughts, tools and answers: about what a short piece of work leaves behind.
        for turn in 0..3 {
            let steps = [
                format!("think about part {turn} of task {of}"),
                "tool cargo test".into(),
                said.to_owned(),
                "tool git status".into(),
                said.to_owned(),
            ];
            app.send(&steps.join("\n")).await;
            let thread = app.thread;
            app.until(|update| match update {
                Update::Event { event: Event::Turn(turn), .. } if turn.thread == thread => {
                    (turn.state == TurnState::Finished).then_some(())
                }
                _ => None,
            })
            .await;
        }
    }
    daemon.stop().await;
}

#[tokio::test]
async fn only_one_daemon_runs_per_profile() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    assert!(Home::claim(profile.clone()).is_err());
    daemon.stop().await;
    assert!(Home::claim(profile).is_ok());
}

#[tokio::test]
async fn an_unknown_request_is_refused_without_ending_the_connection() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let _app = App::open(&profile).await;
    let stream = transport::connect(&profile.endpoint()).await.unwrap();
    let (mut reader, mut writer, ..) = greet(stream, &Hello::new("newer", "9"), true).await.unwrap();
    for payload in [r#"{"id":1,"call":"teleport"}"#, r#"{"id":2,"call":"status"}"#] {
        let frame = Frame { channel: Channel::CONTROL, payload: payload.into() };
        writer.send(&frame).await.unwrap();
    }
    let first = String::from_utf8(soon(reader.next()).await.unwrap().unwrap().payload).unwrap();
    let second = String::from_utf8(soon(reader.next()).await.unwrap().unwrap().payload).unwrap();
    assert!(first.contains("\"invalid\"") && second.contains("\"status\""), "{first} {second}");
    daemon.stop().await;
}

fn git(folder: &std::path::Path, arguments: &[&str]) -> String {
    let identity =
        ["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "commit.gpgsign=false"];
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(identity)
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// Adds `root` as a trusted project, and a thread in it that works on its own branch.
async fn on_a_branch(app: &mut App, root: &std::path::Path) -> std::path::PathBuf {
    branch_in(app, root, ProjectId::new()).await
}

async fn branch_in(app: &mut App, root: &std::path::Path, project: ProjectId) -> std::path::PathBuf {
    app.thread = ThreadId::new();
    let root = root.to_string_lossy().into_owned();
    let Command::CreateThread { account, model, effort, mode, .. } = create(app.thread) else {
        unreachable!()
    };
    for command in [
        Command::AddProject { id: project, name: "p".into(), root: root.clone() },
        Command::TrustProject { project, trusted: true },
        Command::CreateThread {
            id: app.thread,
            project: Some(project),
            account,
            workdir: root,
            branch: Some("crucible/work".into()),
            base: None,
            origin: None,
            beside: None,
            remote: None,
            model,
            effort,
            mode,
        },
    ] {
        soon(app.client.run(command)).await.unwrap();
    }
    let wanted = app.thread;
    let thread = app
        .until(|update| match update {
            Update::Event { event: Event::Thread(thread), .. } if thread.id == wanted => Some(thread.clone()),
            _ => None,
        })
        .await;
    thread.workdir.into()
}

#[tokio::test]
async fn a_thread_works_in_a_worktree_of_its_own() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let project = ProjectId::new();
    let tree = branch_in(&mut app, &root, project).await;
    assert!(tree.starts_with(profile.worktrees()));
    // It is made with the first message, and again if someone deleted it.
    for _ in 0..2 {
        assert!(!tree.exists());
        app.send("say done").await;
        app.turn(TurnState::Finished).await;
        assert_eq!(git(&tree, &["branch", "--show-current"]), "crucible/work");
        std::fs::write(tree.join("notes"), "found").unwrap();
        match soon(app.client.call(Call::Changes {
            thread: app.thread,
            span: Span::All,
            ignore_space: false,
            against: None,
        }))
        .await
        .unwrap()
        {
            Reply::Changes { changes: Some(changes) } => assert!(changes.patch.contains("+found")),
            other => panic!("{other:?}"),
        }
        // How the turn left the files is still being kept. Windows removes no folder that Git works in.
        let turn = app.conversation().await.turns.last().unwrap().id;
        let name = format!("refs/crucible/{}/{turn}/end", app.thread);
        soon(async {
            while git(&root, &["for-each-ref", &name]).is_empty() || std::fs::remove_dir_all(&tree).is_err() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
    }
    // Another one of the project can go on there, and the folder stays until the last of them goes.
    let thread = ThreadId::new();
    let Command::CreateThread { account, model, effort, mode, .. } = create(thread) else { unreachable!() };
    let shared = Command::CreateThread {
        id: thread,
        project: Some(project),
        account,
        workdir: root.to_str().unwrap().into(),
        branch: None,
        base: None,
        origin: None,
        beside: Some(app.thread),
        remote: None,
        model,
        effort,
        mode,
    };
    soon(app.client.run(shared)).await.unwrap();
    let second = app
        .until(|update| match update {
            Update::Event { event: Event::Thread(it), .. } if it.id == thread => Some(it.clone()),
            _ => None,
        })
        .await;
    assert_eq!((second.workdir.into(), second.branch.as_deref()), (tree.clone(), Some("crucible/work")));
    let nothing = Reply::Changes { changes: None };
    assert_eq!(
        soon(app.client.call(Call::Changes {
            thread: app.thread,
            span: Span::All,
            ignore_space: false,
            against: None
        }))
        .await
        .unwrap(),
        nothing
    );
    assert_eq!(git(&root, &["branch", "--show-current"]), "main");
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn actions_run_by_themselves_in_a_new_worktree_and_when_its_thread_is_done() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let project = ProjectId::new();
    let tree = branch_in(&mut app, &root, project).await;
    let action = |name: &str| ProjectAction {
        name: name.into(),
        command: format!("echo x>{name}"),
        ..Default::default()
    };
    let actions = vec![
        ProjectAction { on_worktree: true, first: true, ..action("first") },
        ProjectAction { on_worktree: true, ends: true, ..action("beside") },
        ProjectAction { on_settle: true, ..action("last") },
        action("never"),
    ];
    soon(app.client.run(Command::SetActions { project, actions })).await.unwrap();
    let there = async |name: &str| {
        while !tree.join(name).exists() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };

    app.send("say done").await;
    // It goes on in a terminal of the thread, which is there before the agent begins.
    let place = TerminalPlace::Thread { thread: app.thread };
    let open = terminals(&mut app, |it| !it.is_empty()).await;
    assert!(open.len() == 1 && open[0].place == place);
    app.turn(TurnState::Finished).await;
    assert!(tree.join("first").exists());
    soon(there("beside")).await;
    assert!(!tree.join("last").exists());

    // While someone else still works in the folder, nothing is cleaned up there.
    let (thread, beside) = (app.thread, ThreadId::new());
    let fork = Command::Fork { id: beside, thread, before: None, branch: None, side: false };
    soon(app.client.run(fork)).await.unwrap();
    for thread in [beside, thread] {
        let settle = Command::SetState { thread, state: ThreadState::Settled };
        assert!(!tree.join("last").exists());
        soon(app.client.run(settle)).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    soon(there("last")).await;
    terminals(&mut app, <[_]>::is_empty).await;
    assert!(!tree.join("never").exists());
    daemon.stop().await;
}

#[tokio::test]
async fn a_worktree_is_made_ready_the_way_the_user_agreed_to() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(root.join(".gitignore"), ".env\nready\nagain\n").unwrap();
    std::fs::write(root.join(".env"), "A=1").unwrap();
    git(&root, &["add", ".gitignore"]);
    git(&root, &["commit", "--quiet", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let project = ProjectId::new();
    let tree = branch_in(&mut app, &root, project).await;
    let save = async |app: &App, command: &str| {
        let setup = WorktreeSetup { setup: command.into(), copy: vec![".env".into()], ..Default::default() };
        let saved = soon(app.client.call(Call::SaveWorktreeSetup { project, setup: setup.clone() })).await;
        assert_eq!(saved.unwrap(), Reply::Done);
        setup
    };
    let remove = async |app: &App, discard| {
        soon(app.client.call(Call::RemoveWorktree { thread: app.thread, discard })).await.unwrap()
    };
    let steps = async |app: &App| {
        let items = app.conversation().await.items;
        let tools = items.into_iter().filter_map(|it| match it.kind {
            ItemKind::Tool(tool) if tool.name == "setup" => Some((tool.state, tool.output)),
            _ => None,
        });
        tools.collect::<Vec<_>>()
    };

    save(&app, "echo prepared&& echo x>ready").await;
    app.send("say done").await;
    app.turn(TurnState::Finished).await;
    assert!(tree.join("ready").exists());
    assert_eq!(std::fs::read_to_string(tree.join(".env")).unwrap(), "A=1");
    let shown = steps(&app).await;
    assert!(shown.len() == 1 && shown[0].0 == ToolState::Done, "{shown:?}");
    assert_eq!(shown[0].1.trim(), "prepared");
    // Only once, and a copy that is still the same is no loss.
    std::fs::remove_file(tree.join("ready")).unwrap();
    app.send("say done").await;
    app.turn(TurnState::Finished).await;
    assert!(!tree.join("ready").exists());
    assert_eq!(remove(&app, false).await, Reply::RemovedWorktree { unsaved: Vec::new() });

    // Someone else changed the file, so nothing in it runs.
    let other = r#"{ "setup": "echo x>ready", "copy": [".env"] }"#;
    std::fs::write(root.join(".crucible/worktree.json"), other).unwrap();
    app.send("say done").await;
    app.turn(TurnState::Finished).await;
    assert!(!tree.join("ready").exists() && !tree.join(".env").exists());
    assert_eq!(steps(&app).await.last().unwrap().0, ToolState::Cancelled);
    remove(&app, true).await;

    // It fails until that is mended, or the user goes on without it.
    save(&app, "echo broken&& exit 3").await;
    for _ in 0..2 {
        app.send("say done").await;
        app.turn(TurnState::Failed).await;
        let error = app.conversation().await.turns.last().unwrap().error.clone();
        assert_eq!(error.as_deref(), Some(crucible_proto::SETUP_FAILED));
    }
    assert_eq!(steps(&app).await.last().unwrap().0, ToolState::Failed);
    save(&app, "echo x>again").await;
    app.send("say done").await;
    app.turn(TurnState::Finished).await;
    assert!(tree.join("again").exists());
    remove(&app, true).await;
    save(&app, "exit 3").await;
    app.send("say done").await;
    app.turn(TurnState::Failed).await;
    assert_eq!(soon(app.client.call(Call::SkipSetup { thread: app.thread })).await.unwrap(), Reply::Done);
    app.send("say done").await;
    app.turn(TurnState::Finished).await;
    remove(&app, true).await;

    // It can be stopped.
    save(&app, if cfg!(windows) { "ping -n 60 127.0.0.1" } else { "sleep 60" }).await;
    app.send("say done").await;
    app.until(|it| match it {
        Update::Event { event: Event::Item(it), .. } => {
            matches!(&it.kind, ItemKind::Tool(it) if it.state == ToolState::Running).then_some(())
        }
        _ => None,
    })
    .await;
    soon(app.client.run(Command::Stop { thread: app.thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;
    daemon.stop().await;
}

#[tokio::test]
async fn an_agent_goes_on_in_a_worktree_after_its_turn() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(root.join("file"), "one\n").unwrap();
    git(&root, &["add", "file"]);
    git(&root, &["commit", "--quiet", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let project = ProjectId::new();
    branch_in(&mut app, &root, project).await;
    let mut create = create(ThreadId::new());
    if let Command::CreateThread { id, project: of, workdir, .. } = &mut create {
        (*of, *workdir) = (Some(project), root.to_string_lossy().into_owned());
        app.thread = *id;
    }
    soon(app.client.run(create)).await.unwrap();
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let using = |arguments| Call::UseTool { token: token.clone(), name: "thread_worktree".into(), arguments };
    let enter = serde_json::json!({ "act": "enter", "branch": "crucible/apart", "then": "say arrived" });
    let entered = soon(app.client.call(using(enter))).await.unwrap();
    assert!(matches!(entered, Reply::Used { failed: false, .. }), "{entered:?}");
    soon(app.client.run(Command::Stop { thread: app.thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;
    // Nobody but the agent itself asked it to go on.
    app.turn(TurnState::Finished).await;
    let status = soon(app.client.call(using(serde_json::json!({ "act": "status" })))).await.unwrap();
    let Reply::Used { text, failed: false } = status else { panic!("{status:?}") };
    assert!(text.contains("(branch crucible/apart)") && text.contains("(branch main)"), "{text}");
    let items = app.conversation().await.items;
    let told =
        |it: &ItemKind| matches!(it, ItemKind::User { text, .. } if text.contains("This thread has moved"));
    assert!(items.iter().any(|it| told(&it.kind)), "{items:?}");
    daemon.stop().await;
}

#[tokio::test]
async fn a_thread_moves_to_a_worktree_and_back_with_its_changes() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(root.join("file"), "one\n").unwrap();
    git(&root, &["add", "file"]);
    git(&root, &["commit", "--quiet", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let project = ProjectId::new();
    branch_in(&mut app, &root, project).await;
    // Another one, in the folder itself.
    app.thread = ThreadId::new();
    let workdir = root.to_string_lossy().into_owned();
    let Command::CreateThread { account, model, effort, mode, .. } = create(app.thread) else {
        unreachable!()
    };
    let (base, origin) = (None, None);
    let project = Some(project);
    let create = Command::CreateThread {
        id: app.thread,
        project,
        account,
        workdir,
        branch: None,
        base,
        origin,
        beside: None,
        remote: None,
        model,
        effort,
        mode,
    };
    soon(app.client.run(create)).await.unwrap();
    let go = async |app: &App, branch: Option<&str>, carry| {
        let branch = branch.map(str::to_owned);
        soon(app.client.call(Call::MoveThread { thread: app.thread, branch, carry })).await
    };
    let arrived = async |app: &mut App, own: bool| {
        let id = app.thread;
        app.until(|update| match update {
            Update::Event { event: Event::Thread(it), .. } if it.id == id && it.branch.is_some() == own => {
                Some((std::path::PathBuf::from(&it.workdir), it.moved))
            }
            _ => None,
        })
        .await
    };
    // Git writes the line ends of the system.
    let read = |folder: &std::path::Path, name: &str| {
        std::fs::read_to_string(folder.join(name)).ok().map(|it| it.replace("\r\n", "\n"))
    };

    app.send("wait").await;
    app.turn(TurnState::Running).await;
    assert!(go(&app, Some("crucible/moved"), true).await.is_err());
    soon(app.client.run(Command::Stop { thread: app.thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;

    std::fs::write(root.join("file"), "two\n").unwrap();
    std::fs::write(root.join("new"), "new\n").unwrap();
    assert!(go(&app, None, true).await.is_err(), "it is there already");
    go(&app, Some("crucible/moved"), true).await.unwrap();
    let (tree, moved) = arrived(&mut app, true).await;
    assert!(moved);
    assert_eq!(git(&tree, &["branch", "--show-current"]), "crucible/moved");
    for folder in [&root, &tree] {
        assert_eq!(read(folder, "file").as_deref(), Some("two\n"));
        assert_eq!(read(folder, "new").as_deref(), Some("new\n"));
    }
    // The agent hears of it once. This one says everything it does not understand.
    let thread = app.thread;
    for _ in 0..2 {
        app.send("say done").await;
        app.turn(TurnState::Finished).await;
    }
    let items = app.conversation().await.items;
    let told = items.iter().filter(|it| format!("{:?}", it.kind).contains("moved this conversation"));
    let told: Vec<_> = told.collect();
    assert!(matches!(told[..], [Item { kind: ItemKind::Text { .. }, .. }]), "{told:?}");

    // What is there is never replaced, and then nothing has moved.
    std::fs::write(tree.join("file"), "three\n").unwrap();
    let refused = go(&app, None, true).await.unwrap_err();
    assert!(format!("{refused:?}").contains("do not fit"), "{refused:?}");
    assert_eq!(read(&root, "file").as_deref(), Some("two\n"));
    git(&root, &["checkout", "--quiet", "file"]);
    std::fs::remove_file(root.join("new")).unwrap();
    go(&app, None, true).await.unwrap();
    assert_eq!(arrived(&mut app, false).await.0, root);
    assert_eq!(read(&root, "file").as_deref(), Some("three\n"));
    assert_eq!(read(&root, "new").as_deref(), Some("new\n"));

    // It comes back to the worktree as it left it.
    go(&app, Some("crucible/other"), false).await.unwrap();
    assert_eq!(arrived(&mut app, true).await.0, tree);
    assert_eq!(git(&tree, &["branch", "--show-current"]), "crucible/moved");
    assert_eq!(read(&tree, "file").as_deref(), Some("three\n"));
    assert_eq!(app.thread, thread);
    daemon.stop().await;
}

#[tokio::test]
async fn a_thread_moves_to_another_project_and_leaves_its_files() {
    let (dir, profile) = profile();
    let (root, next) = (dir.path().join("project"), dir.path().join("next"));
    for folder in [&root, &next] {
        std::fs::create_dir(folder).unwrap();
        git(folder, &["init", "--quiet", "--initial-branch", "main"]);
        git(folder, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    }
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let (from, to) = (ProjectId::new(), ProjectId::new());
    let tree = branch_in(&mut app, &root, from).await;
    let written = next.to_string_lossy().into_owned();
    let add = Command::AddProject { id: to, name: "next".into(), root: written.clone() };
    soon(app.client.run(add)).await.unwrap();
    let trust = Command::TrustProject { project: to, trusted: true };
    soon(app.client.run(trust)).await.unwrap();
    app.send("say done").await;
    app.turn(TurnState::Finished).await;

    let id = app.thread;
    let go =
        async |app: &App, project| soon(app.client.call(Call::MoveThreadTo { thread: id, project })).await;
    let arrived = async |app: &mut App, project: Option<ProjectId>| {
        app.until(|update| match update {
            Update::Event { event: Event::Thread(it), .. } if it.id == id && it.project == project => {
                Some((std::path::PathBuf::from(&it.workdir), it.branch.clone(), it.moved))
            }
            _ => None,
        })
        .await
    };
    std::fs::write(tree.join("idea"), "one").unwrap();
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    assert_eq!(
        crucible_proto::Failure::from(go(&app, Some(to)).await.unwrap_err()).reason,
        Some(Reason::Running)
    );
    soon(app.client.run(Command::Stop { thread: id })).await.unwrap();
    app.turn(TurnState::Stopped).await;

    go(&app, Some(to)).await.unwrap();
    assert_eq!(arrived(&mut app, Some(to)).await, (next.clone(), None, true));
    assert!(tree.join("idea").exists() && !next.join("idea").exists());
    assert!(go(&app, Some(to)).await.is_err(), "it is there already");
    app.send("say done").await;
    app.turn(TurnState::Finished).await;

    go(&app, None).await.unwrap();
    let (folder, branch, _) = arrived(&mut app, None).await;
    assert_eq!((branch, folder.read_dir().unwrap().count()), (None, 0));
    daemon.stop().await;
}

#[tokio::test]
async fn a_project_goes_on_in_another_folder_when_its_own_is_gone() {
    let (dir, profile) = profile();
    let (root, next) = (dir.path().join("project"), dir.path().join("next"));
    std::fs::create_dir(&root).unwrap();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let project = ProjectId::new();
    branch_in(&mut app, &root, project).await;
    let beside = ThreadId::new();
    let create = Command::CreateThread {
        id: beside,
        project: Some(project),
        account: "scripted".into(),
        workdir: root.to_string_lossy().into_owned(),
        branch: None,
        base: None,
        origin: None,
        beside: None,
        remote: None,
        model: None,
        effort: None,
        mode: Mode::Full,
    };
    soon(app.client.run(create)).await.unwrap();
    let go = async |app: &App| {
        let root = next.to_string_lossy().into_owned();
        soon(app.client.call(Call::MoveProject { project, root })).await
    };
    assert!(go(&app).await.is_err(), "its folder is still there");
    std::fs::rename(&root, dir.path().join("away")).unwrap();
    let refused = crucible_proto::Failure::from(go(&app).await.unwrap_err());
    assert_eq!(refused.reason, Some(Reason::NoFolder));
    std::fs::create_dir(&next).unwrap();
    go(&app).await.unwrap();

    let written = next.to_string_lossy().into_owned();
    let mut trusted = None;
    let mut threads = Vec::new();
    app.until(|update| {
        match update {
            Update::Event { event: Event::Project(it), .. } if it.root == written => {
                trusted = Some(it.trusted);
            }
            Update::Event { event: Event::Thread(it), .. } if it.workdir == written => threads.push(it.id),
            _ => {}
        }
        (!threads.is_empty()).then_some(())
    })
    .await;
    // The one with a worktree of its own stays there.
    assert_eq!((trusted, threads), (Some(false), vec![beside]));
    daemon.stop().await;
}

// Windows gives a new folder the time of the one that had its name a moment ago.
#[cfg(unix)]
#[tokio::test]
async fn trust_stays_with_the_folder_it_was_given_to() {
    let (dir, profile) = profile();
    let (root, away) = (dir.path().join("project"), dir.path().join("away"));
    std::fs::create_dir(&root).unwrap();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    on_a_branch(&mut app, &root).await;
    let send = || Command::Send {
        thread: app.thread,
        text: "say done".into(),
        attachments: Vec::new(),
        delivery: Delivery::Queue,
    };
    std::fs::rename(&root, &away).unwrap();
    std::fs::create_dir(&root).unwrap();
    for _ in 0..2 {
        let refused = soon(app.client.run(send())).await.unwrap_err();
        assert!(format!("{refused:?}").contains("trust this project"), "{refused:?}");
    }
    daemon.stop().await;
}

#[tokio::test]
async fn a_worktree_that_cannot_be_made_ends_the_turn_with_the_reason() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    on_a_branch(&mut app, &root).await;
    app.send("say done").await;
    app.turn(TurnState::Interrupted).await;
    let error = app.conversation().await.turns[0].error.clone().unwrap();
    assert!(error.contains("git"), "{error}");
    daemon.stop().await;
}

#[tokio::test]
async fn a_worktree_is_removed_only_at_rest_and_comes_back_with_the_next_message() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let plain = app.thread;
    let remove = async |app: &App, thread, discard| {
        soon(app.client.call(Call::RemoveWorktree { thread, discard })).await
    };
    let gone = Reply::RemovedWorktree { unsaved: Vec::new() };
    let tree = on_a_branch(&mut app, &root).await;
    // A thread in a folder of the user's has nothing that Crucible may remove.
    assert!(matches!(remove(&app, plain, true).await, Err(ClientError::Refused(_))));

    app.send("wait").await;
    app.turn(TurnState::Running).await;
    assert!(matches!(remove(&app, app.thread, true).await, Err(ClientError::Refused(_))));
    soon(app.client.run(Command::Stop { thread: app.thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;

    std::fs::write(tree.join("notes"), "").unwrap();
    let unsaved = Reply::RemovedWorktree { unsaved: vec!["notes".into()] };
    assert_eq!(remove(&app, app.thread, false).await.unwrap(), unsaved);
    assert!(tree.join("notes").exists());
    assert_eq!(remove(&app, app.thread, true).await.unwrap(), gone);
    assert!(!tree.exists());
    assert_eq!(remove(&app, app.thread, false).await.unwrap(), gone);

    app.send("say back").await;
    app.turn(TurnState::Finished).await;
    assert_eq!(git(&tree, &["branch", "--show-current"]), "crucible/work");

    // Even without its branch it goes on where the server has it.
    let server = dir.path().join("server");
    git(&root, &["init", "--quiet", "--bare", server.to_str().unwrap()]);
    git(&root, &["remote", "add", "origin", server.to_str().unwrap()]);
    git(&tree, &["commit", "--quiet", "--allow-empty", "--message", "pushed"]);
    git(&tree, &["push", "--quiet", "origin", "crucible/work"]);
    assert_eq!(remove(&app, app.thread, false).await.unwrap(), gone);
    git(&root, &["branch", "--quiet", "-D", "crucible/work"]);
    app.send("say again").await;
    app.turn(TurnState::Finished).await;
    assert_eq!(git(&tree, &["log", "-1", "--format=%s"]), "pushed");
    assert_eq!(git(&tree, &["branch", "--show-current"]), "crucible/work");
    daemon.stop().await;
}

#[tokio::test]
async fn a_turn_knows_its_own_changes_also_after_others() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let tree = on_a_branch(&mut app, &root).await;
    let patch = async |app: &App, turn| {
        let call = Call::Changes {
            thread: app.thread,
            span: Span::Turn { turn },
            ignore_space: false,
            against: None,
        };
        match soon(app.client.call(call)).await.unwrap() {
            Reply::Changes { changes } => changes.map(|it| it.patch),
            other => panic!("{other:?}"),
        }
    };

    app.send("say one").await;
    app.turn(TurnState::Finished).await;
    let first = app.conversation().await.turns[0].id;
    // The next turn begins only after the end of this one was kept.
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let second = app.conversation().await.turns[1].id;
    std::fs::write(tree.join("during"), "").unwrap();
    assert!(patch(&app, second).await.unwrap().contains("b/during"));
    soon(app.client.run(Command::Stop { thread: app.thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;
    // The answer waits until its end is kept.
    assert!(patch(&app, second).await.is_some());
    std::fs::write(tree.join("after"), "").unwrap();

    let kept = patch(&app, second).await.unwrap();
    assert!(kept.contains("b/during") && !kept.contains("b/after"), "{kept}");
    assert_eq!(patch(&app, first).await.as_deref(), Some(""));
    assert_eq!(patch(&app, TurnId::new()).await, None);
    // The user's own history shows none of it.
    assert_eq!(git(&tree, &["log", "--oneline", "--branches"]).lines().count(), 1);

    // What an agent does without a message is a turn like any other: it can be stopped and has its own changes.
    app.send("later wait").await;
    let own = soon(async {
        loop {
            let last = app.conversation().await.turns.pop().unwrap();
            if last.on_its_own {
                return last;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert_eq!(own.state, TurnState::Running);
    soon(async {
        while patch(&app, own.id).await.is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    std::fs::write(tree.join("alone"), "").unwrap();
    assert!(patch(&app, own.id).await.unwrap().contains("b/alone"));
    soon(app.client.run(Command::Stop { thread: app.thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;
    // Both can be chosen, beside the commits, which are counted from another branch if the user wants that.
    git(&root, &["branch", "old"]);
    let new =
        ["-c", "user.name=T", "-c", "user.email=t@example.invalid", "commit", "--quiet", "--allow-empty"];
    git(&tree, &[&new[..], &["--message", "More"]].concat());
    let compared = async |against: Option<&str>| {
        let call = Call::Compared { thread: app.thread, against: against.map(str::to_owned) };
        match soon(app.client.call(call)).await {
            Ok(Reply::Compared { compared: Some(it) }) => it,
            other => panic!("{other:?}"),
        }
    };
    let found = compared(None).await;
    assert_eq!((found.head.as_deref(), found.base.as_deref()), (Some("crucible/work"), Some("main")));
    assert_eq!(found.commits.iter().map(|it| it.title.as_str()).collect::<Vec<_>>(), ["More"]);
    assert!(found.turns.contains(&first) && found.turns.contains(&second) && !found.more);
    assert_eq!(compared(Some("old")).await.base.as_deref(), Some("old"));
    let gone = Call::Compared { thread: app.thread, against: Some("gone".into()) };
    assert!(matches!(soon(app.client.call(gone)).await, Err(ClientError::Refused(_))));
    daemon.stop().await;
}

#[tokio::test]
async fn what_goes_on_in_the_background_can_be_stopped_alone() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let thread = app.thread;
    let background = async |app: &mut App, count| {
        app.until(|update| match update {
            Update::Event { event: Event::Thread(thread), .. } if thread.background.len() == count => {
                Some(thread.background.clone())
            }
            _ => None,
        })
        .await
    };
    app.send("background npm run dev\nbackground tail log").await;
    let [first, second] = &background(&mut app, 2).await[..] else { panic!() };
    assert_eq!(first.title, "npm run dev");
    assert!(first.since > 0);
    let written = async |app: &App, id: &str| {
        let call = Call::Written { thread, task: id.to_owned() };
        match soon(app.client.call(call)).await {
            Ok(Reply::Written { text }) => text,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(written(&app, &first.id).await, "", "it does not say where it writes to");
    app.turn(TurnState::Finished).await;
    let file = profile.data().join("b1.output");
    std::fs::write(&file, "started\nready\n").unwrap();
    app.send(&format!("writes {}", file.display())).await;
    app.until(|update| match update {
        Update::Event { event: Event::Thread(it), .. } => {
            it.background.iter().any(|it| it.file.is_some()).then_some(())
        }
        _ => None,
    })
    .await;
    assert_eq!(written(&app, &second.id).await, "started\nready");
    assert_eq!(written(&app, "b9").await, "", "there is no such task");
    // These are only names, nothing listens.
    let Ok(Reply::Listening { programs }) = soon(app.client.call(Call::Listening { thread })).await else {
        panic!("no answer");
    };
    assert_eq!(programs, []);
    let (pid, since) = (std::process::id(), 0);
    let end = soon(app.client.call(Call::EndProgram { thread, pid, since })).await;
    assert!(end.is_err(), "it belongs to nobody here");
    soon(app.client.run(Command::StopBackground { thread, id: first.id.clone() })).await.unwrap();
    let left = Background { file: Some(file.to_string_lossy().into_owned()), ..second.clone() };
    assert_eq!(background(&mut app, 1).await, [left]);

    // Other permissions need a new session, and the old one takes along what it had started.
    let configure = Command::Configure { thread, model: None, effort: None, mode: Mode::Full };
    soon(app.client.run(configure)).await.unwrap();
    app.send("say done").await;
    background(&mut app, 0).await;
    app.turn(TurnState::Finished).await;
    daemon.stop().await;
}

#[tokio::test]
async fn a_turn_knows_its_changes_before_the_first_commit() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(root.join("mine"), "").unwrap();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.thread = ThreadId::new();
    let mut create = create(app.thread);
    let Command::CreateThread { workdir, .. } = &mut create else { unreachable!() };
    *workdir = root.to_string_lossy().into_owned();
    soon(app.client.run(create)).await.unwrap();
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let turn = app.conversation().await.turns[0].id;
    let name = format!("refs/crucible/{}/{turn}/start", app.thread);
    soon(async {
        while git(&root, &["for-each-ref", &name]).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    std::fs::write(root.join("during"), "").unwrap();
    soon(app.client.run(Command::Stop { thread: app.thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;
    let call =
        Call::Changes { thread: app.thread, span: Span::Turn { turn }, ignore_space: false, against: None };
    let Reply::Changes { changes: Some(changes) } = soon(app.client.call(call)).await.unwrap() else {
        panic!("the turn was kept")
    };
    assert!(changes.patch.contains("b/during") && !changes.patch.contains("mine"), "{}", changes.patch);
    daemon.stop().await;
}

#[tokio::test]
async fn files_go_back_to_before_a_turn_only_at_rest_and_never_for_good() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let plain = app.thread;
    let restore = async |app: &App, thread, to| soon(app.client.call(Call::Restore { thread, to })).await;
    let tree = on_a_branch(&mut app, &root).await;
    app.send("say one").await;
    app.turn(TurnState::Finished).await;
    std::fs::write(tree.join("mine"), "before").unwrap();

    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let turn = app.conversation().await.turns[1].id;
    let start = Kept::Before { turn };
    // The turn runs once its start was kept. From here on, everything counts as its change.
    let name = format!("refs/crucible/{}/{turn}/start", app.thread);
    soon(async {
        while git(&root, &["for-each-ref", &name]).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    std::fs::write(tree.join("mine"), "after").unwrap();
    std::fs::write(tree.join("new"), "").unwrap();
    assert!(matches!(restore(&app, app.thread, start).await, Err(ClientError::Refused(_))));
    soon(app.client.run(Command::Stop { thread: app.thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;

    let call = Call::ChangesSince { thread: app.thread, since: start };
    let Reply::Changes { changes: Some(changes) } = soon(app.client.call(call)).await.unwrap() else {
        panic!("the start was kept")
    };
    assert!(changes.patch.contains("+after") && changes.patch.contains("b/new"), "{}", changes.patch);
    // The user works in the project's folder, so nothing is put back there.
    assert!(matches!(restore(&app, plain, start).await, Err(ClientError::Refused(_))));
    let unknown = Kept::Before { turn: TurnId::new() };
    assert!(matches!(restore(&app, app.thread, unknown).await, Err(ClientError::Refused(_))));

    let Reply::Restored { before } = restore(&app, app.thread, start).await.unwrap() else { panic!() };
    assert_eq!(std::fs::read_to_string(tree.join("mine")).unwrap(), "before");
    assert!(!tree.join("new").exists());
    restore(&app, app.thread, before).await.unwrap();
    assert_eq!(std::fs::read_to_string(tree.join("mine")).unwrap(), "after");
    assert!(tree.join("new").exists());

    // Only one file, and the same way back.
    let discard = async |since, section| {
        let call =
            Call::Discard { thread: app.thread, since, paths: vec!["mine".into()], section, against: None };
        soon(app.client.call(call)).await
    };
    let Reply::Restored { before } = discard(None, None).await.unwrap() else { panic!() };
    assert!(!tree.join("mine").exists() && tree.join("new").exists());
    assert!(matches!(discard(None, None).await, Err(ClientError::Refused(_))));
    discard(Some(before), None).await.unwrap();
    assert_eq!(std::fs::read_to_string(tree.join("mine")).unwrap(), "after");

    // Or only one section of it.
    let section =
        |added: &str| Section { old: 1, new: 1, removed: vec!["before".into()], added: vec![added.into()] };
    let Err(ClientError::Refused(failure)) = discard(Some(start), Some(section("other"))).await else {
        panic!()
    };
    assert_eq!(failure.reason, Some(Reason::Moved));
    let Reply::Restored { before } = discard(Some(start), Some(section("after"))).await.unwrap() else {
        panic!()
    };
    assert_eq!(std::fs::read_to_string(tree.join("mine")).unwrap(), "before");
    discard(Some(before), None).await.unwrap();
    assert_eq!(std::fs::read_to_string(tree.join("mine")).unwrap(), "after");

    // Back to the last commit, which only goes for single files.
    git(&tree, &["add", "mine"]);
    git(&tree, &["commit", "--quiet", "--message", "mine"]);
    std::fs::write(tree.join("mine"), "later").unwrap();
    discard(Some(Kept::Committed), None).await.unwrap();
    assert_eq!(std::fs::read_to_string(tree.join("mine")).unwrap(), "after");
    let all = Call::Restore { thread: app.thread, to: Kept::Committed };
    let Err(ClientError::Refused(failure)) = soon(app.client.call(all)).await else { panic!() };
    assert_eq!(failure.reason, Some(Reason::NotKept));

    // The agent is told once, and the user's message stays as they wrote it.
    for (message, told) in [("say back", true), ("say again", false)] {
        app.send(message).await;
        app.turn(TurnState::Finished).await;
        let conversation = app.conversation().await;
        let turn = conversation.turns.last().unwrap().id;
        let items = conversation.items.iter().filter(|it| it.turn == turn);
        let (mut heard, mut said) = (String::new(), Vec::new());
        for item in items {
            match &item.kind {
                ItemKind::Text { text } => heard.push_str(text),
                ItemKind::User { text, .. } => said.push(text.as_str()),
                _ => {}
            }
        }
        assert_eq!(heard.contains("earlier state"), told, "{heard}");
        assert_eq!(said, [message]);
    }
    // The agent hears of it even if its files cannot be kept this time.
    restore(&app, app.thread, start).await.unwrap();
    let kept = root.join(".git/refs/crucible").join(app.thread.to_string());
    std::fs::remove_dir_all(&kept).unwrap();
    std::fs::write(&kept, "").unwrap();
    app.send("say three").await;
    app.turn(TurnState::Finished).await;
    let items = app.conversation().await.items;
    let last = items.iter().rposition(|it| matches!(it.kind, ItemKind::User { .. })).unwrap();
    let is_notice =
        |it: &Item| matches!(&it.kind, ItemKind::Notice { text } if text == crucible_proto::UNKEPT);
    assert!(items[last..].iter().any(is_notice));
    let heard =
        |it: &Item| matches!(&it.kind, ItemKind::Text { text, .. } if text.contains("Note from the app"));
    assert!(items[last..].iter().any(heard), "{items:?}");
    daemon.stop().await;
}

#[tokio::test]
async fn some_files_are_committed_on_a_branch_of_their_own() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    for (key, value) in
        [("user.name", "Test"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false")]
    {
        git(&root, &["config", key, value]);
    }
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let tree = on_a_branch(&mut app, &root).await;
    let thread = app.thread;
    app.send("go").await;
    app.turn(TurnState::Finished).await;
    std::fs::write(tree.join("one"), "1\n").unwrap();
    std::fs::write(tree.join("two"), "2\n").unwrap();
    let files = async || match soon(app.client.call(Call::Uncommitted { thread })).await.unwrap() {
        Reply::Uncommitted { files } => files.into_iter().map(|it| (it.path, it.lines)).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(files().await, [("one".to_owned(), Some((1, 0))), ("two".to_owned(), Some((1, 0)))]);

    let part = |message: &str| Call::CommitPart {
        thread,
        message: message.into(),
        write: false,
        paths: Some(vec!["two".into()]),
        apart: true,
    };
    // What cannot be committed leaves no branch behind.
    let signed = "Add two\n\nCo-Authored-By: Claude <noreply@anthropic.com>";
    assert!(matches!(soon(app.client.call(part(signed))).await, Err(ClientError::Refused(_))));
    assert_eq!(git(&tree, &["branch", "--show-current"]).trim(), "crucible/work");
    assert_eq!(git(&tree, &["branch", "--list", "feature/*"]), "");

    match soon(app.client.call(part("Add two"))).await.unwrap() {
        Reply::Outgoing { outgoing: Some(found) } => {
            assert_eq!((found.branch.as_deref(), found.uncommitted), (Some("feature/add-two"), true));
            assert_eq!(found.commits[0].title, "Add two");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(files().await, [("one".to_owned(), Some((1, 0)))]);
    app.until(|update| match update {
        Update::Event { event: Event::Thread(it), .. } => {
            (it.branch.as_deref() == Some("feature/add-two")).then_some(())
        }
        _ => None,
    })
    .await;
    daemon.stop().await;
}

#[tokio::test]
async fn a_folder_without_git_becomes_a_repository_for_the_first_commit() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let (project, folder) = (ProjectId::new(), root.to_string_lossy().into_owned());
    app.thread = ThreadId::new();
    let thread = app.thread;
    let Command::CreateThread { account, model, effort, mode, .. } = create(thread) else { unreachable!() };
    let make = Command::CreateThread {
        id: thread,
        project: Some(project),
        account,
        workdir: folder.clone(),
        branch: None,
        base: None,
        origin: None,
        model,
        effort,
        mode,
        beside: None,
        remote: None,
    };
    let add = Command::AddProject { id: project, name: "p".into(), root: folder };
    for command in [add, Command::TrustProject { project, trusted: true }, make] {
        soon(app.client.run(command)).await.unwrap();
    }
    let git_of = async |call| match soon(app.client.call(call)).await.unwrap() {
        Reply::Repository { repository, fresh } => (repository.is_some(), fresh),
        other => panic!("{other:?}"),
    };
    assert_eq!(git_of(Call::Repository { project }).await, (false, false));
    assert_eq!(git_of(Call::InitRepository { project }).await, (false, true));
    // A second time changes nothing.
    assert_eq!(git_of(Call::InitRepository { project }).await, (false, true));
    for (key, value) in
        [("user.name", "Test"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false")]
    {
        git(&root, &["config", key, value]);
    }
    std::fs::write(root.join("one"), "1\n").unwrap();
    let ask = async |call| match soon(app.client.call(call)).await.unwrap() {
        Reply::Outgoing { outgoing: Some(it) } => (it.fresh, it.uncommitted, it.commits.len()),
        other => panic!("{other:?}"),
    };
    assert_eq!(ask(Call::Outgoing { thread, fetch: false }).await, (true, true, 0));
    let commit = Call::Commit { thread, message: "Begin".into(), write: false };
    assert_eq!(ask(commit).await, (false, false, 1));
    assert_eq!(git_of(Call::Repository { project }).await, (true, false));
    daemon.stop().await;
}

#[tokio::test]
async fn other_repositories_of_a_project_are_worked_with_too() {
    let (dir, profile) = profile();
    let place = |name: &str| dir.path().join(name);
    for name in ["project/app", "docs", "notes", "strange"] {
        let folder = place(name);
        std::fs::create_dir_all(&folder).unwrap();
        if name != "notes" {
            git(&folder, &["init", "--quiet", "--initial-branch", "main"]);
            for (key, value) in
                [("user.name", "Test"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false")]
            {
                git(&folder, &["config", key, value]);
            }
            git(&folder, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
            std::fs::write(folder.join("one"), "1\n").unwrap();
        }
    }
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let (project, folder) = (ProjectId::new(), place("project").to_string_lossy().into_owned());
    app.thread = ThreadId::new();
    let thread = app.thread;
    let Command::CreateThread { account, model, effort, mode, .. } = create(thread) else { unreachable!() };
    let make = Command::CreateThread {
        id: thread,
        project: Some(project),
        account,
        workdir: folder.clone(),
        branch: None,
        base: None,
        beside: None,
        remote: None,
        origin: None,
        model,
        effort,
        mode,
    };
    let track = |names: &[&str]| {
        let folder = |it: &&str| place(it).to_string_lossy().into_owned();
        let folders = names.iter().map(|it| TrackedFolder { path: folder(it), name: (*it).to_owned() });
        Command::TrackFolders { project, folders: folders.collect() }
    };
    let add = Command::AddProject { id: project, name: "p".into(), root: folder };
    for command in [add, Command::TrustProject { project, trusted: true }, make, track(&["docs", "notes"])] {
        soon(app.client.run(command)).await.unwrap();
    }
    assert!(soon(app.client.run(track(&["docs", "docs"]))).await.is_err());
    let folders =
        match soon(app.client.call(Call::ProjectFolders { project, addresses: false })).await.unwrap() {
            Reply::ProjectFolders { folders, file: None, offered } if offered.is_empty() => folders,
            other => panic!("{other:?}"),
        };
    let said: Vec<_> = folders.iter().map(|it| (it.name.as_str(), it.found, it.state)).collect();
    use crucible_proto::FolderState::{Git, Plain};
    assert_eq!(said, [("docs", false, Git), ("notes", false, Plain), ("app", true, Git)]);
    let within = |path: &str, ask: Call| Call::Within { repository: path.to_owned(), ask: Box::new(ask) };
    for it in folders.iter().filter(|it| it.state == Git) {
        let commit = Call::Commit { thread, message: "Second".into(), write: false };
        match soon(app.client.call(within(&it.path, commit))).await.unwrap() {
            Reply::Outgoing { outgoing: Some(it) } => assert!(!it.uncommitted),
            other => panic!("{other:?}"),
        }
        let span = Span::Uncommitted;
        let look = Call::Changes { thread, span, ignore_space: false, against: None };
        match soon(app.client.call(within(&it.path, look))).await.unwrap() {
            Reply::Changes { changes: Some(it) } => assert_eq!(it.patch, ""),
            other => panic!("{other:?}"),
        }
        assert_eq!(git(Path::new(&it.path), &["log", "--format=%s"]).trim(), "Second\nfirst");
    }
    // Nothing else is reached that way, and nothing else is done there.
    let strange = place("strange").to_string_lossy().into_owned();
    let push = within(&strange, Call::Push { thread });
    let restore = within(&folders[0].path, Call::Restore { thread, to: Kept::Committed });
    for (call, reason) in [(push, Reason::NoFolder), (restore, Reason::NotOffered)] {
        match soon(app.client.call(call)).await {
            Err(ClientError::Refused(it)) => assert_eq!(it.reason, Some(reason)),
            other => panic!("{other:?}"),
        }
    }
    daemon.stop().await;
}

#[tokio::test]
async fn a_project_gets_another_repository_cloned_beside_it() {
    let (dir, profile) = profile();
    let place = |name: &str| dir.path().join(name);
    let said = |name: &str| place(name).to_string_lossy().into_owned();
    std::fs::create_dir_all(place("work/project")).unwrap();
    let source = place("source");
    std::fs::create_dir(&source).unwrap();
    git(&source, &["init", "--quiet", "--initial-branch", "main"]);
    for (key, value) in
        [("user.name", "Test"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false")]
    {
        git(&source, &["config", key, value]);
    }
    git(&source, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let project = ProjectId::new();
    let add = Command::AddProject { id: project, name: "p".into(), root: said("work/project") };
    soon(app.client.run(add)).await.unwrap();
    let clone = async |folder: String| {
        let address = source.to_string_lossy().into_owned();
        let call = Call::CloneBeside { project, clone: ProjectId::new(), address, folder };
        soon(app.client.call(call)).await
    };
    // Two at once, the first with other signs between the folders.
    let docs = said("work").replace('\\', "/") + "/docs";
    let (one, two, inner) =
        tokio::join!(clone(docs), clone(said("work/tool")), clone(said("work/project/packages/app")));
    for it in [one, two, inner] {
        assert!(matches!(it, Ok(Reply::Done)), "{it:?}");
    }
    // The same one again is taken as it is, but nothing else is touched.
    assert!(clone(said("work/docs")).await.is_ok());
    std::fs::create_dir(place("work/taken")).unwrap();
    std::fs::write(place("work/taken/mine"), "").unwrap();
    assert!(clone(said("work/taken")).await.is_err());
    let call = Call::ProjectFolders { project, addresses: true };
    let folders = match soon(app.client.call(call)).await.unwrap() {
        Reply::ProjectFolders { folders, .. } => folders,
        other => panic!("{other:?}"),
    };
    let mut names: Vec<_> = folders.iter().map(|it| (it.name.as_str(), it.found)).collect();
    names.sort();
    assert_eq!(names, [("app", true), ("docs", false), ("tool", false)]);
    // A folder of this computer is no address for another one.
    assert!(folders.iter().all(|it| it.address.is_none()));
    git(
        &place("work/docs"),
        &["remote", "set-url", "origin", "https://me:secret@github.com/example/docs.git"],
    );
    let call = Call::ProjectFolders { project, addresses: true };
    let Reply::ProjectFolders { folders, .. } = soon(app.client.call(call)).await.unwrap() else { panic!() };
    let docs = folders.iter().find(|it| it.name == "docs").unwrap();
    assert_eq!(docs.address.as_deref(), Some("https://github.com/example/docs.git"));
    daemon.stop().await;
}

#[tokio::test]
async fn what_cannot_be_published_leaves_no_server_behind() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    for (key, value) in [("user.name", "Test"), ("user.email", "test@example.invalid")] {
        git(&root, &["config", key, value]);
    }
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    on_a_branch(&mut app, &root).await;
    let thread = app.thread;
    app.send("go").await;
    app.turn(TurnState::Finished).await;
    let publish = |repository: &str| {
        let host = ForgeHost { kind: HostKind::Azure, name: "example.invalid".into(), account: None };
        let (repository, remote) = (repository.to_owned(), "origin".to_owned());
        Call::Publish { thread, publish: Publish { host, repository, private: true, remote, ssh: true } }
    };
    // Such a server also wants to know the project.
    for repository in ["app", "/app", "team/", "team/app"] {
        match soon(app.client.call(publish(repository))).await {
            Err(ClientError::Refused(it)) => {
                assert_eq!(it.kind, FailureKind::Invalid, "{repository}: {it:?}")
            }
            other => panic!("{repository}: {other:?}"),
        }
    }
    assert_eq!(git(&root, &["remote"]), "");
    match soon(app.client.call(Call::CatchUp { thread })).await {
        Ok(Reply::CaughtUp { taken, .. }) => assert_eq!(taken, 0),
        other => panic!("{other:?}"),
    }
    daemon.stop().await;
}

#[tokio::test]
async fn a_thread_changes_its_branch_or_goes_where_that_is() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    git(&root, &["branch", "spare"]);
    let _daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let tree = on_a_branch(&mut app, &root).await;
    let thread = app.thread;
    app.send("say one").await;
    app.turn(TurnState::Finished).await;
    let go = async |app: &App, branch: &str, create| {
        soon(app.client.call(Call::SwitchThread { thread, branch: branch.into(), create })).await
    };
    let place = async |app: &mut App, branch: Option<&str>| {
        app.until(|update| match update {
            Update::Event { event: Event::Thread(it), .. }
                if it.id == thread && it.branch.as_deref() == branch =>
            {
                Some(std::path::PathBuf::from(&it.workdir))
            }
            _ => None,
        })
        .await
    };
    go(&app, "spare", false).await.unwrap();
    assert_eq!(place(&mut app, Some("spare")).await, tree);
    go(&app, "next", true).await.unwrap();
    assert_eq!(place(&mut app, Some("next")).await, tree);
    assert!(go(&app, "nowhere", false).await.is_err());

    // Where the branch is checked out already, the thread goes there, but not while its agent works.
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let refused = crucible_proto::Failure::from(go(&app, "main", false).await.unwrap_err());
    assert_eq!(refused.reason, Some(Reason::Running));
    soon(app.client.run(Command::Stop { thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;
    go(&app, "main", false).await.unwrap();
    assert_eq!(place(&mut app, None).await, root);
    assert!(tree.exists());
}

#[tokio::test]
async fn work_is_committed_at_rest_and_pushed() {
    let (dir, profile) = profile();
    let (root, server) = (dir.path().join("project"), dir.path().join("server"));
    for folder in [&root, &server] {
        std::fs::create_dir(folder).unwrap();
    }
    git(&server, &["init", "--quiet", "--bare"]);
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    for (key, value) in
        [("user.name", "Test"), ("user.email", "test@example.invalid"), ("commit.gpgsign", "false")]
    {
        git(&root, &["config", key, value]);
    }
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    git(&root, &["remote", "add", "origin", &server.to_string_lossy()]);
    git(&root, &["push", "--quiet", "origin", "main"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let tree = on_a_branch(&mut app, &root).await;
    let thread = app.thread;
    let ask = async |app: &App, call| match soon(app.client.call(call)).await {
        Ok(Reply::Outgoing { outgoing }) => Ok(outgoing),
        Ok(other) => panic!("{other:?}"),
        Err(error) => Err(error),
    };
    assert_eq!(ask(&app, Call::Outgoing { thread, fetch: false }).await.unwrap(), None);

    app.send("wait").await;
    app.turn(TurnState::Running).await;
    std::fs::write(tree.join("new"), "").unwrap();
    let commit = |message: &str| Call::Commit { thread, message: message.into(), write: false };
    let found = ask(&app, commit("Add it while an agent works")).await.unwrap().unwrap();
    assert_eq!((found.uncommitted, found.commits.len()), (false, 1));
    git(&tree, &["reset", "--quiet", "--soft", "HEAD~1"]);
    soon(app.client.run(Command::Stop { thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;

    let found = ask(&app, Call::Outgoing { thread, fetch: false }).await.unwrap().unwrap();
    assert_eq!((found.uncommitted, found.commits.len()), (true, 0));
    assert_eq!((found.branch.as_deref(), found.remote.as_deref()), (Some("crucible/work"), Some("origin")));
    let found = ask(&app, commit("Add a file")).await.unwrap().unwrap();
    assert_eq!((found.uncommitted, found.commits[0].title.as_str()), (false, "Add a file"));

    // The commit is one part of the thread's changes, and what came after it another.
    let commit = found.commits[0].id.clone();
    std::fs::write(tree.join("later"), "later\n").unwrap();
    let part = async |span| match soon(app.client.call(Call::Changes {
        thread,
        span,
        ignore_space: false,
        against: None,
    }))
    .await
    .unwrap()
    {
        Reply::Changes { changes } => {
            changes.map(|it| (it.patch.contains("b/new"), it.patch.contains("b/later")))
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(part(Span::All).await, Some((true, true)));
    assert_eq!(part(Span::Commit { id: commit }).await, Some((true, false)));
    assert_eq!(part(Span::Uncommitted).await, Some((false, true)));
    assert_eq!(part(Span::Commit { id: "main".into() }).await, None);

    // A hook or a server may take long. Everything else goes on meanwhile.
    let (hook, go) = (root.join(".git/hooks/pre-push"), dir.path().join("go"));
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    let path = go.to_string_lossy().replace('\\', "/");
    std::fs::write(
        &hook,
        // It gives up by itself, since nothing would end the test that failed meanwhile.
        format!(
            "#!/bin/sh\necho 'testing the push' >&2\nn=0\n\
             while [ ! -e '{path}' ] && [ $n -lt 1200 ]; do sleep 0.05; n=$((n+1)); done\n"
        ),
    )
    .unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let meanwhile = async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(matches!(soon(app.client.call(Call::Status)).await, Ok(Reply::Status(_))));
        assert_eq!(git(&server, &["branch", "--list", "crucible/work"]), "");
        // The window can tell what it waits for.
        let way = async || match soon(app.client.call(Call::Underway { thread })).await.unwrap() {
            Reply::Underway { underway } => underway.unwrap_or_default(),
            other => panic!("{other:?}"),
        };
        let start = std::time::Instant::now();
        while way().await.hook.is_none() {
            assert!(start.elapsed() < Duration::from_secs(45), "{:?}", way().await);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let way = way().await;
        assert_eq!(way.hook.map(|it| it.0).as_deref(), Some("pre-push"));
        // Some versions of Git hold back what this hook says until it ends.
        assert!(way.said.is_none_or(|it| it == "testing the push"));
        std::fs::write(&go, "").unwrap();
    };
    let (pushed, ()) = tokio::join!(ask(&app, Call::Push { thread }), meanwhile);
    let pushed = pushed.unwrap().unwrap();
    assert!(pushed.commits.is_empty());
    let after = soon(app.client.call(Call::Underway { thread })).await.unwrap();
    assert!(matches!(after, Reply::Underway { underway: None }), "{after:?}");
    // It is on the server, but not in its main branch.
    assert_eq!((pushed.onto.as_deref(), pushed.beyond.len()), (Some("main"), 1));
    // This server is no forge, so nothing is said about a pull request.
    let said = soon(app.client.call(Call::Pull { thread })).await.unwrap();
    assert!(matches!(said, Reply::Pull { pull: None, missing: false }), "{said:?}");
    let open = |title: &str, body: &str| Call::OpenPull {
        thread,
        title: title.into(),
        body: body.into(),
        draft: false,
        write: false,
    };
    assert!(soon(app.client.call(open(" ", ""))).await.is_err());
    let signed = open("Add a file", "Co-Authored-By: Claude <noreply@example.invalid>");
    let refused = soon(app.client.call(signed)).await;
    assert!(matches!(refused, Err(ClientError::Refused(it)) if it.reason == Some(Reason::CreditsAgent)));
    assert_eq!(git(&server, &["log", "-1", "--format=%an: %s", "crucible/work"]), "Test: Add a file");
    daemon.stop().await;
}

#[tokio::test]
async fn the_files_of_a_tag_are_read_without_checking_it_out() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(root.join("notes.md"), "old\n").unwrap();
    std::fs::write(root.join("dot.png"), [0x89, b'P', b'N', b'G', 0, 1]).unwrap();
    git(&root, &["add", "--all"]);
    git(&root, &["commit", "--quiet", "--message", "first"]);
    git(&root, &["tag", "v1"]);
    std::fs::write(root.join("notes.md"), "new\n").unwrap();
    git(&root, &["commit", "--quiet", "--all", "--message", "second"]);
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let project = ProjectId::new();
    let command =
        Command::AddProject { id: project, name: "p".into(), root: root.to_string_lossy().into_owned() };
    soon(app.client.run(command)).await.unwrap();

    let names = match soon(app.client.call(Call::Names { project })).await.unwrap() {
        Reply::Names { names } => names,
        other => panic!("{other:?}"),
    };
    assert!(names.contains(&Named { name: "v1".into(), kind: NameKind::Tag }), "{names:?}");
    let at =
        async |at: &str| match soon(app.client.call(Call::FilesAt { project, at: at.into() })).await.unwrap()
        {
            Reply::FilesAt { commit, files } => (commit, files.paths),
            other => panic!("{other:?}"),
        };
    let (commit, paths) = at("v1").await;
    assert_eq!(paths, ["dot.png", "notes.md"]);
    assert_eq!(at("--help").await, (None, Vec::new()));
    let file = async |commit: &str, path: &str| match soon(app.client.call(Call::FileAt {
        project,
        commit: commit.into(),
        path: path.into(),
        pull: None,
    }))
    .await
    .unwrap()
    {
        Reply::FileAt { content, data } => (content, data),
        other => panic!("{other:?}"),
    };
    let commit = commit.unwrap();
    let (content, _) = file(&commit, "notes.md").await;
    assert_eq!(content, Some(Content::Text { text: "old\n".into(), version: commit.clone() }));
    let (content, data) = file(&commit, "dot.png").await;
    assert!(matches!(content, Some(Content::Binary { bytes: 6, .. })), "{content:?}");
    assert_eq!(data.map(|it| it.0.len()), Some(6));
    // Only by what the commit is: a name may have moved since the files were listed.
    assert_eq!(file("v1", "notes.md").await, (None, None));
    assert_eq!(file(&commit, "nowhere").await, (None, None));
    daemon.stop().await;
}

#[tokio::test]
async fn a_look_at_a_repository_keeps_only_its_folder_waiting() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let tree = on_a_branch(&mut app, &root).await;
    let thread = app.thread;
    // Its folder is made for the first turn. How the turn left it is kept after that, and nothing here is to
    // wait for that.
    app.send("say done").await;
    app.turn(TurnState::Finished).await;
    let turn = app.conversation().await.turns.last().unwrap().id;
    let name = format!("refs/crucible/{thread}/{turn}/end");
    soon(async {
        while git(&root, &["for-each-ref", &name]).is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;

    // Git asks this program what has changed. It answers when the test says so, and gives up by itself, so that
    // nothing is left running if the test fails.
    let [watcher, asked, go] = ["watcher", "asked", "go"].map(|it| dir.path().join(it));
    let path = |it: &std::path::Path| it.to_string_lossy().replace('\\', "/");
    let (asked_path, go_path) = (path(&asked), path(&go));
    let wait = format!("n=0\nwhile [ ! -e '{go_path}' ] && [ $n -lt 120 ]; do sleep 0.05; n=$((n+1)); done");
    let script = format!("#!/bin/sh\n: > '{asked_path}'\n{wait}\nexit 1\n");
    std::fs::write(&watcher, script).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(&watcher, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    git(&root, &["config", "core.fsmonitor", &path(&watcher)]);

    let meanwhile = async {
        let waits = async {
            while !asked.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        soon(waits).await;
        // What a window asks when it opens a thread.
        let conversation =
            app.client.call(Call::Conversation { thread, short: false, parts: false, before: None });
        let conversation = tokio::time::timeout(Duration::from_secs(3), conversation).await;
        std::fs::write(&go, "").unwrap();
        assert!(matches!(conversation, Ok(Ok(Reply::Conversation(_)))), "{conversation:?}");
    };
    let (outgoing, ()) =
        tokio::join!(soon(app.client.call(Call::Outgoing { thread, fetch: false })), meanwhile);
    assert!(matches!(outgoing, Ok(Reply::Outgoing { .. })), "{outgoing:?}");

    // What puts files back waits until nobody looks at the folder any more.
    for file in [&asked, &go] {
        std::fs::remove_file(file).unwrap();
    }
    std::fs::write(tree.join("mine"), "").unwrap();
    let discarding = async {
        let waits = async {
            while !asked.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        soon(waits).await;
        // Only the look that is at it already is held up.
        git(&root, &["config", "--unset", "core.fsmonitor"]);
        let call =
            Call::Discard { thread, since: None, paths: vec!["mine".into()], section: None, against: None };
        let discarding = app.client.call(call);
        tokio::pin!(discarding);
        // Long enough to do it, were it not waiting.
        let early = tokio::time::timeout(Duration::from_secs(2), &mut discarding).await;
        std::fs::write(&go, "").unwrap();
        assert!(early.is_err(), "{early:?}");
        soon(discarding).await
    };
    let (outgoing, discarded) =
        tokio::join!(soon(app.client.call(Call::Outgoing { thread, fetch: false })), discarding);
    assert!(matches!(outgoing, Ok(Reply::Outgoing { .. })), "{outgoing:?}");
    assert!(matches!(discarded, Ok(Reply::Restored { .. })), "{discarded:?}");
    assert!(!tree.join("mine").exists());
    daemon.stop().await;
}

#[tokio::test]
async fn build_folders_are_measured_and_deleted_only_at_rest() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let built = |folder: &std::path::Path, size: usize| {
        let target = folder.join("target");
        std::fs::create_dir_all(target.join("debug")).unwrap();
        std::fs::write(target.join("CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55\n").unwrap();
        std::fs::write(target.join(".rustc_info.json"), "{}").unwrap();
        std::fs::write(target.join("debug/program"), vec![1; size]).unwrap();
        target
    };
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let tree = on_a_branch(&mut app, &root).await;
    let storage = async |app: &App| match soon(app.client.call(Call::Storage)).await.unwrap() {
        Reply::Storage(found) => {
            assert!(found.at.is_some() && found.free.is_some_and(|it| it > 0));
            found.folders
        }
        other => panic!("{other:?}"),
    };
    let clean = async |app: &App, path: &std::path::Path| {
        soon(app.client.call(Call::CleanStorage { path: path.to_string_lossy().into_owned() })).await
    };
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let (own, theirs) = (built(&tree, 2_000_000), built(&root, 1_000_000));
    let left = built(&profile.worktrees().join("left-over"), 500_000);
    let last = async |app: &App| match soon(app.client.call(Call::LastStorage)).await.unwrap() {
        Reply::Storage(found) => found,
        other => panic!("{other:?}"),
    };
    assert_eq!(last(&app).await, Default::default());
    let found = storage(&app).await;
    assert_eq!(last(&app).await.folders, found);
    let trees = last(&app).await.worktrees;
    let known: Vec<_> = trees.iter().map(|it| (std::path::Path::new(&it.path), it.threads.len())).collect();
    assert_eq!(known, [(tree.as_path(), 1), (left.parent().unwrap(), 0)]);
    assert!(trees[0].bytes >= found[0].bytes && last(&app).await.own.database > 0);
    let paths: Vec<_> = found.iter().map(|it| std::path::Path::new(&it.path)).collect();
    assert_eq!(paths, [own.as_path(), theirs.as_path(), left.as_path()]);
    assert_eq!((&found[0].threads, found[0].owner.as_str()), (&vec![app.thread], tree.to_str().unwrap()));
    assert!(found[0].bytes >= 2_000_000 && found[0].used.is_some());
    assert!(found[0].kept.as_ref().is_some_and(|it| it.reason == Some(Reason::Working)));
    assert_eq!((&found[1].kept, &found[2].kept, found[2].project), (&None, &None, None));
    assert!(matches!(clean(&app, &own).await, Err(ClientError::Refused(_))));

    // Only build folders go, and only where Crucible knows them.
    for other in [root.join(".git"), root.clone(), dir.path().to_owned(), profile.worktrees()] {
        assert!(matches!(clean(&app, &other).await, Err(ClientError::Refused(_))), "{other:?}");
        assert!(other.exists());
    }
    assert!(matches!(clean(&app, &left).await, Ok(Reply::Cleaned { bytes }) if bytes >= 500_000));

    // What no thread knows any more goes as a whole, but nothing else does.
    let leave = async |path: &std::path::Path, discard| {
        let path = path.to_string_lossy().into_owned();
        soon(app.client.call(Call::RemoveLeftover { path, discard })).await
    };
    let left = left.parent().unwrap();
    for other in [&tree, &root, &profile.worktrees(), &left.join("..").join("left-over/x")] {
        assert!(matches!(leave(other, true).await, Err(ClientError::Refused(_))), "{other:?}");
    }
    std::fs::write(left.join("note"), "").unwrap();
    let unsaved = |it: Result<Reply, ClientError>| match it.unwrap() {
        Reply::RemovedWorktree { unsaved } => unsaved,
        other => panic!("{other:?}"),
    };
    assert_eq!(unsaved(leave(left, false).await), ["note"]);
    assert!(unsaved(leave(left, true).await).is_empty() && !left.exists() && tree.exists());

    soon(app.client.run(Command::Stop { thread: app.thread })).await.unwrap();
    app.turn(TurnState::Stopped).await;
    assert!(matches!(clean(&app, &own).await, Ok(Reply::Cleaned { .. })));
    assert!(!own.exists() && tree.join(".git").exists() && theirs.exists() && !left.exists());
    assert_eq!(storage(&app).await.len(), 1);
    // The turn that was stopped left its start and its end.
    let states = last(&app).await.states;
    assert!(states.count == 2 && states.oldest.is_some(), "{states:?}");
    app.send("say back").await;
    app.turn(TurnState::Finished).await;
    daemon.stop().await;
}

/// What one window shows of a terminal.
#[derive(Clone, Default)]
struct Shown(Arc<std::sync::Mutex<(Option<Screen>, usize)>>);

impl Shown {
    fn watch(client: &Client, id: TerminalId) -> (Self, Watching) {
        let shown = Self::default();
        let sink = shown.clone();
        let watching = client.watch(id, move |data| {
            let mut shown = sink.0.lock().unwrap();
            match data {
                TerminalData::Start { columns, rows, output } => {
                    let mut screen = Screen::new(columns, rows);
                    screen.feed(&output);
                    *shown = (Some(screen), shown.1 + 1);
                }
                TerminalData::Bytes(output) => drop(shown.0.as_mut().unwrap().feed(&output)),
                TerminalData::Size { columns, rows } => shown.0.as_mut().unwrap().resize(columns, rows),
                TerminalData::Colors { .. } => panic!("only the daemon gets these"),
            }
        });
        (shown, watching)
    }

    fn text(&self) -> String {
        let shown = self.0.lock().unwrap();
        let Some(screen) = &shown.0 else { return String::new() };
        let rows = (0..screen.rows()).flat_map(|it| screen.row(it).runs).map(|it| it.text);
        rows.collect::<Vec<_>>().join("\n")
    }

    /// Also what has gone off the top.
    fn all(&self) -> String {
        let mut shown = self.0.lock().unwrap();
        let Some(screen) = &mut shown.0 else { return String::new() };
        screen.select_all();
        screen.selected().unwrap_or_default()
    }

    fn size(&self) -> Option<(u16, u16)> {
        self.0.lock().unwrap().0.as_ref().map(|it| (it.columns(), it.rows()))
    }

    #[cfg(unix)]
    fn starts(&self) -> usize {
        self.0.lock().unwrap().1
    }

    /// Waits up to 30 seconds. A shared runner needs that long for the 60 MB that a slow window gets.
    async fn until(&self, what: &str, wanted: impl Fn(&Self) -> bool) {
        for _ in 0..3000 {
            if wanted(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("no {what} in {:?}", self.text());
    }
}

fn types(text: &str) -> TerminalData {
    TerminalData::Bytes(text.into())
}

async fn terminals(app: &mut App, wanted: impl Fn(&[Terminal]) -> bool) -> Vec<Terminal> {
    app.until(|update| match update {
        Update::Terminals { terminals } if wanted(terminals) => Some(terminals.clone()),
        _ => None,
    })
    .await
}

async fn project(app: &App, folder: &Path) -> TerminalPlace {
    let project = ProjectId::new();
    let root = folder.to_str().unwrap().to_owned();
    let command = Command::AddProject { id: project, name: "work".into(), root };
    soon(app.client.run(command)).await.unwrap();
    TerminalPlace::Project { project }
}

/// An `echo` whose output does not look like the line that was typed.
const SAY: &str = if cfg!(windows) { "echo a^bc\r" } else { "echo a\\bc\r" };

#[tokio::test]
async fn a_terminal_goes_on_without_a_window() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let place = project(&app, dir.path()).await;
    let id = TerminalId::new();
    let open = Call::OpenTerminal {
        terminal: id,
        place,
        columns: 80,
        rows: 24,
        colors: None,
        program: None,
        action: None,
        login: None,
        server: None,
        afar: false,
    };
    for _ in 0..2 {
        assert_eq!(soon(app.client.call(open.clone())).await.unwrap(), Reply::Done);
    }
    let list = terminals(&mut app, |it| !it.is_empty()).await;
    assert_eq!((list.len(), list[0].id, list[0].place, list[0].ended), (1, id, place, false));

    let (first, watching) = Shown::watch(&app.client, id);
    watching.send(types(SAY));
    first.until("answer", |it| it.text().contains("\nabc")).await;
    drop(watching);

    // Another window sees what the first one did, and its size counts once something is typed in it.
    let (client, _updates) = Client::start(&profile, "other");
    let (first, kept) = Shown::watch(&app.client, id);
    let (second, watching) = Shown::watch(&client, id);
    // Before the size changes: a shell may then draw a long prompt again, over what is above it.
    second.until("earlier answer", |it| it.text().contains("\nabc")).await;
    kept.send(TerminalData::Size { columns: 100, rows: 30 });
    first.until("size", |it| it.size() == Some((100, 30))).await;
    watching.send(TerminalData::Size { columns: 60, rows: 20 });
    watching.send(types("echo two\r"));
    second.until("size", |it| it.size() == Some((60, 20))).await;
    first.until("the same size", |it| it.size() == Some((60, 20))).await;
    drop(watching);
    first.until("its own size", |it| it.size() == Some((100, 30))).await;

    soon(app.client.call(Call::CloseTerminal { terminal: id })).await.unwrap();
    terminals(&mut app, <[_]>::is_empty).await;
    daemon.stop().await;
}

#[tokio::test]
async fn a_terminal_comes_back_with_its_text_and_a_new_shell() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let place = project(&app, dir.path()).await;
    let id = TerminalId::new();
    let open = Call::OpenTerminal {
        terminal: id,
        place,
        columns: 80,
        rows: 24,
        colors: None,
        program: None,
        action: None,
        login: None,
        server: None,
        afar: false,
    };
    soon(app.client.call(open)).await.unwrap();
    let (shown, watching) = Shown::watch(&app.client, id);
    watching.send(types(SAY));
    shown.until("answer", |it| it.text().contains("\nabc")).await;
    drop(watching);
    daemon.stop().await;

    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let list = terminals(&mut app, |it| !it.is_empty()).await;
    assert_eq!((list.len(), list[0].id, list[0].place, list[0].ended), (1, id, place, false));
    let (shown, watching) = Shown::watch(&app.client, id);
    shown.until("text from before", |it| it.all().contains("\nabc")).await;
    watching.send(types(&SAY.replace("bc", "new")));
    shown.until("both", |it| it.all().contains("\nabc") && it.all().contains("\nanew")).await;

    // One that is closed stays closed.
    soon(app.client.call(Call::CloseTerminal { terminal: id })).await.unwrap();
    daemon.stop().await;
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    terminals(&mut app, <[_]>::is_empty).await;
    daemon.stop().await;
}

#[tokio::test]
async fn a_terminal_ends_with_its_shell_or_its_thread() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let place = project(&app, dir.path()).await;
    // Only what the daemon offers can be started.
    let other = |program: &str| Call::OpenTerminal {
        terminal: TerminalId::new(),
        place,
        columns: 80,
        rows: 24,
        colors: None,
        program: Some(program.into()),
        action: None,
        login: None,
        server: None,
        afar: false,
    };
    let failure = soon(app.client.call(other("/bin/ls"))).await.unwrap_err();
    assert_eq!(crucible_proto::Failure::from(failure).reason, Some(Reason::NoProgram));
    let Reply::Programs { programs } = soon(app.client.call(Call::Programs)).await.unwrap() else {
        panic!("no programs")
    };
    let shell = programs.iter().find(|it| !it.agent).unwrap();
    let call = other(&shell.id);
    let Call::OpenTerminal { terminal: named, .. } = call else { unreachable!() };
    soon(app.client.call(call)).await.unwrap();
    terminals(&mut app, |it| it.len() == 1 && !it[0].title.is_empty()).await;
    soon(app.client.call(Call::CloseTerminal { terminal: named })).await.unwrap();
    terminals(&mut app, <[_]>::is_empty).await;

    let open = |id, place| Call::OpenTerminal {
        terminal: id,
        place,
        columns: 80,
        rows: 24,
        colors: None,
        program: None,
        action: None,
        login: None,
        server: None,
        afar: false,
    };
    let id = TerminalId::new();
    soon(app.client.call(open(id, place))).await.unwrap();
    let (_shown, watching) = Shown::watch(&app.client, id);
    terminals(&mut app, |it| it.len() == 1).await;
    watching.send(types("exit 0\r"));
    terminals(&mut app, <[_]>::is_empty).await;

    // A removed project takes its own along.
    soon(app.client.call(open(id, place))).await.unwrap();
    terminals(&mut app, |it| it.len() == 1).await;
    let TerminalPlace::Project { project } = place else { unreachable!() };
    soon(app.client.run(Command::RemoveProject { project })).await.unwrap();
    terminals(&mut app, <[_]>::is_empty).await;

    // The folder of this thread does not exist.
    let place = TerminalPlace::Thread { thread: app.thread };
    let refused = soon(app.client.call(open(id, place))).await.unwrap_err();
    assert!(matches!(refused, ClientError::Refused(it) if it.reason == Some(Reason::NoFolder)));
    let thread = ThreadId::new();
    let Command::CreateThread { project, account, branch, base, model, effort, mode, .. } = create(thread)
    else {
        panic!()
    };
    let workdir = dir.path().to_str().unwrap().to_owned();
    let command = Command::CreateThread {
        id: thread,
        project,
        account,
        workdir,
        branch,
        base,
        origin: None,
        beside: None,
        remote: None,
        model,
        effort,
        mode,
    };
    soon(app.client.run(command)).await.unwrap();
    soon(app.client.call(open(id, TerminalPlace::Thread { thread }))).await.unwrap();
    terminals(&mut app, |it| it.len() == 1).await;
    soon(app.client.run(Command::SetState { thread, state: ThreadState::Archived })).await.unwrap();
    terminals(&mut app, <[_]>::is_empty).await;
    daemon.stop().await;
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_window_starts_again_from_the_screen() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let place = project(&app, dir.path()).await;
    let id = TerminalId::new();
    soon(app.client.call(Call::OpenTerminal {
        terminal: id,
        place,
        columns: 80,
        rows: 24,
        colors: None,
        program: None,
        action: None,
        login: None,
        server: None,
        afar: false,
    }))
    .await
    .unwrap();
    let (shown, watching) = Shown::watch(&app.client, id);
    shown.until("screen", |it| it.starts() == 1).await;
    {
        let held = shown.0.lock().unwrap();
        watching.send(types("head -c 60000000 /dev/zero | tr '\\0' x; echo; echo a\\bc\r"));
        tokio::task::block_in_place(|| std::thread::sleep(Duration::from_millis(1500)));
        drop(held);
    }
    shown.until("end", |it| it.text().contains("abc")).await;
    assert!(shown.starts() > 1);
    // Nothing is left behind that the control channel would have to wait for.
    soon(app.client.call(Call::Status)).await.unwrap();
    daemon.stop().await;
}

#[tokio::test]
async fn an_agent_uses_crucibles_own_tools_for_its_own_thread() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let thread = app.thread;
    let send =
        Command::Send { thread, text: "crucible".into(), attachments: Vec::new(), delivery: Delivery::Queue };
    soon(app.client.run(send)).await.unwrap();
    app.turn(TurnState::Finished).await;
    let items = app.conversation().await.items;
    let token = items.iter().find_map(|it| match &it.kind {
        ItemKind::Text { text } => text.strip_prefix("token ").map(str::to_owned),
        _ => None,
    });
    let token = token.expect("the session got a token");
    let Reply::OwnTools { tools } =
        soon(app.client.call(Call::OwnTools { token: token.clone() })).await.unwrap()
    else {
        panic!()
    };
    // Pages can only be drawn where there is a Chromium.
    let names = tools.iter().map(|it| it.name.as_str()).filter(|it| !it.starts_with("html_"));
    assert_eq!(
        names.collect::<Vec<_>>(),
        [
            "find_tools",
            "rename_thread",
            "about_thread",
            "request_secret",
            "machine_status",
            "local_models",
            "read_issue",
            "list_pull_requests",
            "read_pull_request",
            "read_pull_request_guide",
            "write_pull_request_guides",
            "link_pull_request",
            "unlink_pull_request",
            "link_issue",
            "unlink_issue",
            "read_check_log",
            "agent_send",
            "list_accounts",
            "task_start",
            "task_status",
            "task_cancel",
            "task_report",
            "list_threads",
            "agent_read",
            "agent_wait",
            "tell_user",
            "list_issues"
        ]
    );
    let Err(ClientError::Refused(failure)) =
        soon(app.client.call(Call::OwnTools { token: "guess".into() })).await
    else {
        panic!()
    };
    assert_eq!(failure.kind, FailureKind::NotAllowed);
    let using = |name: &str, arguments| Call::UseTool { token: token.clone(), name: name.into(), arguments };
    // Only the folder of the thread is open to it, and only pages of a conversation to the window.
    let outside = serde_json::json!({ "path": "../page.html", "title": "Page" });
    let Reply::Used { text, failed: true } =
        soon(app.client.call(using("html_render", outside))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.contains("page.html"), "{text}");
    let page = dir.path().join("page.html");
    std::fs::write(&page, "<p>Hi</p>").unwrap();
    let path = page.to_string_lossy().into_owned();
    let drawing = Call::DrawPage { path, width: 400, colors: Default::default(), dark: true, file: false };
    assert!(matches!(soon(app.client.call(drawing)).await, Err(ClientError::Refused(_))));
    let renamed =
        soon(app.client.call(using("rename_thread", serde_json::json!({ "title": "Named by the agent" }))));
    assert!(matches!(renamed.await.unwrap(), Reply::Used { failed: false, .. }));
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using("about_thread", serde_json::Value::Null))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.contains("Title: Named by the agent") && text.contains("State: active"), "{text}");
    let empty =
        soon(app.client.call(using("rename_thread", serde_json::json!({ "title": " " })))).await.unwrap();
    assert!(matches!(empty, Reply::Used { failed: true, .. }));
    // Seldom tools are listed once the agent found them, and only those of groups that are on.
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using("find_tools", serde_json::json!({ "query": "storage" })))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.contains("- storage_status:") && !text.contains("list_vms"), "{text}");
    let Reply::Used { text, .. } =
        soon(app.client.call(using("find_tools", serde_json::json!({ "query": "shut down" }))))
            .await
            .unwrap()
    else {
        panic!()
    };
    assert!(text.starts_with("No tool fits"), "{text}");
    let Reply::OwnTools { tools } =
        soon(app.client.call(Call::OwnTools { token: token.clone() })).await.unwrap()
    else {
        panic!()
    };
    assert!(
        tools.iter().any(|it| it.name == "storage_status") && !tools.iter().any(|it| it.name == "list_vms")
    );
    // A group that is off is neither offered nor done.
    let off = Call::SwitchToolGroup { group: "threads".into(), on: false };
    assert_eq!(
        soon(app.client.call(off)).await.unwrap(),
        Reply::ToolGroups {
            off: vec![
                "browser".into(),
                "browser-logins".into(),
                "forge-write".into(),
                "mcp-control".into(),
                "model-control".into(),
                "threads".into(),
                "vm-control".into(),
            ],
            leaves: Vec::new(),
        }
    );
    let Reply::OwnTools { tools } =
        soon(app.client.call(Call::OwnTools { token: token.clone() })).await.unwrap()
    else {
        panic!()
    };
    assert!(
        !tools.iter().any(|it| it.name == "about_thread") && tools.iter().any(|it| it.name == "agent_send")
    );
    let refused = soon(app.client.call(using("about_thread", serde_json::Value::Null))).await.unwrap();
    assert!(matches!(refused, Reply::Used { failed: true, .. }));
    let on = Call::SwitchToolGroup { group: "threads".into(), on: true };
    assert_eq!(
        soon(app.client.call(on)).await.unwrap(),
        Reply::ToolGroups {
            off: vec![
                "browser".into(),
                "browser-logins".into(),
                "forge-write".into(),
                "mcp-control".into(),
                "model-control".into(),
                "vm-control".into(),
            ],
            leaves: Vec::new(),
        }
    );
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using("machine_status", serde_json::Value::Null))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.contains("agents work now"), "{text}");
    let unknown = soon(app.client.call(using("delete_everything", serde_json::Value::Null))).await.unwrap();
    assert!(matches!(unknown, Reply::Used { failed: true, .. }));
    // A message to another thread of the project starts a turn there, marked as from an agent.
    let other = app.another_thread().await;
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using("list_threads", serde_json::Value::Null))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.contains(&format!("id {other}")), "{text}");
    let nowhere = using("list_threads", serde_json::json!({ "search": "said by nobody" }));
    let Reply::Used { text, failed: false } = soon(app.client.call(nowhere)).await.unwrap() else { panic!() };
    assert_eq!(text, "No other threads.");
    let message = serde_json::json!({ "thread": other.to_string(), "text": "hello there" });
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using("agent_send", message))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.contains("1 of at most 8"), "{text}");
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using("agent_read", serde_json::json!({ "thread": other.to_string() }))))
            .await
            .unwrap()
    else {
        panic!()
    };
    assert!(text.contains("not from the user") && text.contains("hello there"), "{text}");
    let waiting = using("agent_wait", serde_json::json!({ "threads": [other.to_string()] }));
    let Reply::Used { text, failed: false } = soon(app.client.call(waiting)).await.unwrap() else { panic!() };
    assert!(text.contains("done. Its last answer"), "{text}");
    let said = using("list_threads", serde_json::json!({ "search": "HELLO there" }));
    let Reply::Used { text, failed: false } = soon(app.client.call(said)).await.unwrap() else { panic!() };
    assert!(text.contains(&format!("id {other}")), "{text}");
    let itself = serde_json::json!({ "thread": thread.to_string(), "text": "me" });
    assert!(matches!(
        soon(app.client.call(using("agent_send", itself))).await.unwrap(),
        Reply::Used { failed: true, .. }
    ));
    // Paused, a message waits and goes out once they go on.
    assert_eq!(soon(app.client.call(Call::PauseAgents { paused: true })).await.unwrap(), Reply::Done);
    let later = serde_json::json!({ "thread": other.to_string(), "text": "wait for me" });
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using("agent_send", later))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.starts_with("Held"), "{text}");
    let Reply::Status(status) = soon(app.client.call(Call::Status)).await.unwrap() else { panic!() };
    assert_eq!((status.agents_paused, status.held), (true, 1));
    assert_eq!(soon(app.client.call(Call::PauseAgents { paused: false })).await.unwrap(), Reply::Done);
    let Reply::Used { text, .. } =
        soon(app.client.call(using("agent_read", serde_json::json!({ "thread": other.to_string() }))))
            .await
            .unwrap()
    else {
        panic!()
    };
    assert!(text.contains("wait for me"), "{text}");
    // An urgent one reaches a thread that rests like any other.
    let third = app.another_thread().await;
    let urgent = serde_json::json!({ "thread": third.to_string(), "text": "stop that", "urgent": true });
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using("agent_send", urgent))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.starts_with("Sent"), "{text}");
    let mut read = String::new();
    for _ in 0..100 {
        let asked = using("agent_read", serde_json::json!({ "thread": third.to_string() }));
        let Reply::Used { text, .. } = soon(app.client.call(asked)).await.unwrap() else { panic!() };
        read = text;
        if read.contains("stop that") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(read.contains("stop that"), "{read}");
    let nobody = serde_json::json!({ "thread": "nobody", "text": "me" });
    assert!(matches!(
        soon(app.client.call(using("agent_send", nobody))).await.unwrap(),
        Reply::Used { failed: true, .. }
    ));
    daemon.stop().await;
}

/// Needs a Chromium: `cargo test -p crucibled a_page -- --ignored`.
#[tokio::test]
#[ignore = "starts a Chromium"]
async fn a_page_of_an_agent_is_drawn_for_the_window() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    let show = || {
        let arguments = serde_json::json!({ "html": "<div style='height:1200px'>Hi</div>", "title": "Page" });
        Call::UseTool { token: token.clone(), name: "html_render".into(), arguments }
    };
    // It belongs to what the agent does, so nothing shows it later.
    assert!(matches!(soon(app.client.call(show())).await.unwrap(), Reply::Used { failed: true, .. }));
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let shown = soon(app.client.call(show())).await.unwrap();
    assert!(matches!(shown, Reply::Used { failed: false, .. }), "{shown:?}");
    let pages = app.conversation().await.items.into_iter().filter_map(|it| match it.kind {
        ItemKind::Page(page) => Some(page),
        _ => None,
    });
    let [page] = &pages.collect::<Vec<_>>()[..] else { panic!() };
    assert_eq!((page.title.as_str(), page.height), ("Page", 1216));
    let draw = Call::DrawPage {
        path: page.path.clone(),
        width: 400,
        colors: Default::default(),
        dark: true,
        file: false,
    };
    let Reply::PageDrawn { pictures, height } = soon(app.client.call(draw)).await.unwrap() else { panic!() };
    assert_eq!((pictures.len(), height), (2, 1216));
    daemon.stop().await;
}

#[tokio::test]
async fn a_subagent_works_in_a_worktree_of_its_own() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    on_a_branch(&mut app, &root).await;
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    let task = serde_json::json!({ "title": "Look it up", "task": "say done", "worktree": true });
    let start = Call::UseTool { token, name: "task_start".into(), arguments: task };
    let Reply::Used { text, failed: false } = soon(app.client.call(start)).await.unwrap() else { panic!() };
    assert!(text.contains("on the branch task/look-it-up-"), "{text}");
    let child: ThreadId =
        text.split_whitespace().find_map(|it| it.trim_end_matches('.').parse().ok()).expect("its thread");
    // Its worktree is made with its first turn, on a branch that starts where the parent's is.
    let mut tree = None;
    app.until(|update| match update {
        Update::Event { event: Event::Thread(thread), .. } if thread.id == child => {
            assert_eq!(thread.base.as_deref(), Some("crucible/work"));
            tree = Some(std::path::PathBuf::from(&thread.workdir));
            None
        }
        Update::Event { event: Event::Turn(turn), .. } if turn.thread == child && turn.ended.is_some() => {
            Some(())
        }
        _ => None,
    })
    .await;
    let tree = tree.expect("the subagent's thread");
    assert!(tree.starts_with(profile.worktrees()));
    assert!(git(&tree, &["branch", "--show-current"]).starts_with("task/look-it-up-"));
    daemon.stop().await;
}

#[tokio::test]
async fn an_agent_asks_an_advisor_that_only_reads() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    let ask = |question: &str| Call::UseTool {
        token: token.clone(),
        name: "advisor_ask".into(),
        arguments: serde_json::json!({ "question": question }),
    };
    // Only where the user wants one.
    let Reply::Used { text, failed: true } = soon(app.client.call(ask("which way?"))).await.unwrap() else {
        panic!()
    };
    assert!(text.contains("did not give"), "{text}");
    let advised = Call::Advised { thread: app.thread, on: true };
    let Reply::Tasks { advised, .. } = soon(app.client.call(advised)).await.unwrap() else { panic!() };
    assert_eq!(advised, [app.thread]);
    let Reply::OwnTools { tools } =
        soon(app.client.call(Call::OwnTools { token: token.clone() })).await.unwrap()
    else {
        panic!()
    };
    assert!(tools.iter().any(|it| it.name == "advisor_ask"));
    // The first strong model advises.
    let strong = Call::ModelClass {
        account: "scripted".into(),
        model: "deep".into(),
        class: Some(ModelClass::Strong),
    };
    let Reply::ModelClasses { classes } = soon(app.client.call(strong)).await.unwrap() else { panic!() };
    assert_eq!(classes.len(), 1);
    // The scripted agent says each line back, so the last line of its answer is the question.
    let Reply::Used { text, failed: false } = soon(app.client.call(ask("which way?"))).await.unwrap() else {
        panic!()
    };
    assert!(text.ends_with("Question: which way?"), "{text}");
    let Reply::Tasks { tasks, .. } = soon(app.client.call(Call::Tasks)).await.unwrap() else { panic!() };
    let advisor = tasks.iter().find(|it| it.parent == app.thread).expect("the advisor").child;
    let mode = app
        .until(|update| match update {
            Update::Event { event: Event::Thread(thread), .. } if thread.id == advisor => {
                Some((thread.mode, thread.model.clone()))
            }
            _ => None,
        })
        .await;
    assert_eq!(mode, (Mode::ReadOnly, Some("deep".into())));
    // The same advisor answers twice more, then the agent decides itself.
    for _ in 0..2 {
        let Reply::Used { failed: false, .. } = soon(app.client.call(ask("and now?"))).await.unwrap() else {
            panic!()
        };
    }
    let Reply::Used { text, failed: true } = soon(app.client.call(ask("once more?"))).await.unwrap() else {
        panic!()
    };
    assert!(text.contains("decide yourself"), "{text}");
    let Reply::Tasks { tasks, .. } = soon(app.client.call(Call::Tasks)).await.unwrap() else { panic!() };
    assert_eq!(tasks.len(), 1);
    daemon.stop().await;
}

#[tokio::test]
async fn an_agent_gives_a_task_to_a_subagent_that_reports_back() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let send = Command::Send {
        thread: app.thread,
        text: "crucible".into(),
        attachments: Vec::new(),
        delivery: Delivery::Queue,
    };
    soon(app.client.run(send)).await.unwrap();
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    let using = |token: &str, name: &str, arguments| Call::UseTool {
        token: token.into(),
        name: name.into(),
        arguments,
    };
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using(&token, "list_accounts", serde_json::Value::Null))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.contains("- scripted:"), "{text}");
    // With none allowed at once, there is no room; a choice that is none is refused.
    assert!(soon(app.client.call(Call::TasksAtOnce { most: 5 })).await.is_err());
    assert_eq!(soon(app.client.call(Call::TasksAtOnce { most: 1 })).await.unwrap(), Reply::Done);
    let Reply::Status(status) = soon(app.client.call(Call::Status)).await.unwrap() else { panic!() };
    assert_eq!(status.tasks_at_once, 1);
    assert_eq!(soon(app.client.call(Call::TasksAtOnce { most: 6 })).await.unwrap(), Reply::Done);
    // An account of its own limit has no room either.
    let limit = Call::AccountTasksAtOnce { account: "scripted".into(), most: Some(1) };
    let limits = [("scripted".to_owned(), 1)].into();
    assert_eq!(soon(app.client.call(limit)).await.unwrap(), Reply::AccountTasks { limits });
    let lift = Call::AccountTasksAtOnce { account: "scripted".into(), most: None };
    assert_eq!(
        soon(app.client.call(lift)).await.unwrap(),
        Reply::AccountTasks { limits: Default::default() }
    );
    let nobody = serde_json::json!({ "title": "Elsewhere", "task": "crucible", "account": "nobody" });
    let refused = soon(app.client.call(using(&token, "task_start", nobody))).await.unwrap();
    assert!(matches!(refused, Reply::Used { failed: true, .. }), "{refused:?}");
    let model = serde_json::json!({ "title": "Odd", "task": "crucible", "model": "none" });
    let refused = soon(app.client.call(using(&token, "task_start", model))).await.unwrap();
    assert!(matches!(refused, Reply::Used { failed: true, .. }), "{refused:?}");
    let unknown = serde_json::json!({ "title": "Odd", "task": "crucible", "kind": "huge" });
    let refused = soon(app.client.call(using(&token, "task_start", unknown))).await.unwrap();
    assert!(matches!(refused, Reply::Used { failed: true, .. }), "{refused:?}");
    // A task never may more than the thread that gives it.
    let full = serde_json::json!({ "title": "Odd", "task": "crucible", "mode": "full" });
    let refused = soon(app.client.call(using(&token, "task_start", full))).await.unwrap();
    assert!(matches!(refused, Reply::Used { failed: true, .. }), "{refused:?}");
    // A light task runs with the first cheap model.
    let cheap = Call::ModelClass {
        account: "scripted".into(),
        model: "quick".into(),
        class: Some(ModelClass::Cheap),
    };
    soon(app.client.call(cheap)).await.unwrap();
    let task = serde_json::json!({ "title": "Look it up", "task": "crucible", "kind": "light" });
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using(&token, "task_start", task))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.contains("with quick of scripted"), "{text}");
    let child: ThreadId =
        text.split_whitespace().find_map(|it| it.trim_end_matches('.').parse().ok()).expect("its thread");
    let Reply::Tasks { tasks, .. } = soon(app.client.call(Call::Tasks)).await.unwrap() else { panic!() };
    assert_eq!(tasks, [TaskLink { child, parent: app.thread }]);
    // The scripted subagent says its token as its answer.
    let child_token = loop {
        let Reply::Conversation(conversation) = soon(app.client.call(Call::Conversation {
            thread: child,
            short: false,
            parts: false,
            before: None,
        }))
        .await
        .unwrap() else {
            panic!()
        };
        let said = conversation.items.iter().find_map(|it| match &it.kind {
            ItemKind::Text { text } => text.strip_prefix("token ").map(str::to_owned),
            _ => None,
        });
        if let Some(said) = said {
            break said;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    };
    let Reply::Used { text, failed: false } =
        soon(app.client.call(using(&token, "task_status", serde_json::Value::Null))).await.unwrap()
    else {
        panic!()
    };
    assert!(text.contains("Look it up") && text.contains(&child.to_string()), "{text}");
    let report = serde_json::json!({ "result": "found it" });
    assert!(matches!(
        soon(app.client.call(using(&child_token, "task_report", report))).await.unwrap(),
        Reply::Used { failed: false, .. }
    ));
    // The report wakes the thread that gave the task.
    let found = loop {
        let items = app.conversation().await.items;
        if let Some(found) = items.iter().find_map(|it| match &it.kind {
            ItemKind::User { text, .. } if text.contains("found it") => Some(text.clone()),
            _ => None,
        }) {
            break found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    };
    assert!(found.contains("not from the user"), "{found}");
    // A task cannot report to a thread that gave it none, and only the thread that gave a task may cancel it.
    assert!(matches!(
        soon(app.client.call(using(&token, "task_report", serde_json::json!({ "result": "x" }))))
            .await
            .unwrap(),
        Reply::Used { failed: true, .. }
    ));
    let other = serde_json::json!({ "thread": app.thread.to_string() });
    assert!(matches!(
        soon(app.client.call(using(&child_token, "task_cancel", other))).await.unwrap(),
        Reply::Used { failed: true, .. }
    ));
    let mine = serde_json::json!({ "thread": child.to_string() });
    assert!(matches!(
        soon(app.client.call(using(&token, "task_cancel", mine))).await.unwrap(),
        Reply::Used { failed: false, .. }
    ));
    daemon.stop().await;
}

#[tokio::test]
async fn agents_see_the_images_of_a_message() {
    const DOT: &str =
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let attach =
        |data| app.client.call(Call::Attach { name: "dot.png".into(), data, whole: false, file: false });
    let Err(ClientError::Refused(failure)) = soon(attach(Blob(b"text".to_vec()))).await else { panic!() };
    assert_eq!(failure.reason, Some(Reason::NoImage));
    let data = Blob(b"text".to_vec());
    let notes = Call::Attach { name: "my notes.txt".into(), data, whole: false, file: true };
    let Reply::Attached { attachment } = soon(app.client.call(notes)).await.unwrap() else { panic!() };
    assert!(!attachment.image && attachment.name == "my notes.txt");
    assert!(attachment.path.ends_with("-my-notes.txt"));
    assert_eq!(std::fs::read(&attachment.path).unwrap(), b"text");
    let dot: Blob = serde_json::from_value(DOT.into()).unwrap();
    let size = dot.0.len();
    let Reply::Attached { attachment } = soon(attach(dot)).await.unwrap() else { panic!() };
    assert!(attachment.image && attachment.name == "dot.png");

    let thread = app.thread;
    let send = |attachments| Command::Send {
        thread,
        text: "say done".into(),
        attachments,
        delivery: Delivery::Queue,
    };
    soon(app.client.run(send(vec![attachment.clone()]))).await.unwrap();
    app.turn(TurnState::Finished).await;
    let items = app.conversation().await.items;
    let heard = |wanted: &str| {
        items.iter().any(|it| matches!(&it.kind, ItemKind::Text { text } if text.contains(wanted)))
    };
    assert!(heard(&format!("sees image/png, {size} bytes")) && heard("done"), "{items:?}");
    let had = |it: &Item| matches!(&it.kind, ItemKind::User { attachments, .. } if *attachments == [attachment.clone()]);
    assert!(items.iter().any(had));

    // One that is gone does not just go missing.
    std::fs::remove_file(&attachment.path).unwrap();
    soon(app.client.run(send(vec![attachment]))).await.unwrap();
    app.turn(TurnState::Interrupted).await;
    let error = app.conversation().await.turns.last().unwrap().error.clone().unwrap();
    // What the system says about it follows.
    assert!(error.starts_with("the image dot.png is gone"), "{error}");
    daemon.stop().await;
}

#[tokio::test]
async fn files_of_a_thread_are_listed_read_and_saved() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(root.join("a.txt"), "one").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let project = ProjectId::new();
    let worktree = branch_in(&mut app, &root, project).await;
    let thread = app.thread;
    // Its worktree is only made with the first message.
    assert_eq!(refused(soon(app.client.call(Call::Files { thread })).await), Some(Reason::NoFolder));
    let of_project = soon(app.client.call(Call::ProjectFiles { project })).await.unwrap();
    assert_eq!(of_project, Reply::Files(Files { paths: vec!["a.txt".into()], cut: false }));
    app.send("say done").await;
    app.turn(TurnState::Finished).await;

    let listed = soon(app.client.call(Call::Files { thread })).await.unwrap();
    assert_eq!(listed, Reply::Files(Files { paths: vec!["a.txt".into()], cut: false }));
    let read = Call::File { thread, path: "a.txt".into() };
    let Reply::File(Content::Text { text, version }) = soon(app.client.call(read)).await.unwrap() else {
        panic!()
    };
    assert_eq!(text, "one");
    let save = |text: &str| Call::SaveFile {
        thread,
        path: "a.txt".into(),
        text: text.into(),
        version: version.clone(),
    };
    assert!(matches!(soon(app.client.call(save("two"))).await, Ok(Reply::Saved { .. })));
    assert_eq!(std::fs::read_to_string(worktree.join("a.txt")).unwrap(), "two");
    assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "one");
    assert_eq!(refused(soon(app.client.call(save("three"))).await), Some(Reason::Moved));
    daemon.stop().await;
}

#[tokio::test]
async fn the_servers_for_source_control_are_named() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let Reply::Hosts { git, hosts } = soon(app.client.call(Call::Hosts)).await.unwrap() else {
        panic!("another answer");
    };
    assert_eq!(hosts.iter().map(|it| it.kind).collect::<Vec<_>>(), crucible_proto::HostKind::ALL);
    // The tests themselves need Git.
    assert!(git.is_some_and(|it| it.starts_with("git version")));
    daemon.stop().await;
}

fn refused(result: Result<Reply, ClientError>) -> Option<Reason> {
    match result {
        Err(ClientError::Refused(failure)) => failure.reason,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_service_is_signed_in_to_only_with_a_token() {
    let (_dir, profile) = profile();
    std::fs::create_dir_all(profile.data()).unwrap();
    let kept = r#"[{ "service": "github", "site": "github.com", "token": "t0", "name": "Anna" }]"#;
    std::fs::write(profile.data().join("services.json"), kept).unwrap();
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let names = async |call| match soon(app.client.call(call)).await.unwrap() {
        Reply::Services { services } => services.into_iter().map(|it| it.name).collect::<Vec<_>>(),
        _ => panic!("another answer"),
    };
    assert_eq!(names(Call::Services).await, ["Anna"]);
    let key = crucible_proto::HostKey {
        host: "github.com".into(),
        token: "two lines\nhere".into(),
        token_from: None,
    };
    assert_eq!(refused(soon(app.client.call(Call::SignInTo { key })).await), Some(Reason::BadToken));
    assert_eq!(names(Call::Services).await, ["Anna"]);
    assert!(names(Call::SignOutOf { host: "github.com".into() }).await.is_empty());
    daemon.stop().await;
}

#[tokio::test]
async fn what_the_turns_used_is_told() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("say one two three").await;
    app.turn(TurnState::Finished).await;
    let Reply::Spent(Spent { turns }) = soon(app.client.call(Call::Spent { since: 0 })).await.unwrap() else {
        panic!("another answer");
    };
    assert_eq!(turns.len(), 1);
    assert!(turns[0].thread == app.thread && turns[0].input > 0 && turns[0].output > 0);
    // It says what it was asked with, here what the agent takes by itself.
    assert_eq!(turns[0].using, Some(Using::default()));
    let later = soon(app.client.call(Call::Spent { since: turns[0].at + 1 })).await.unwrap();
    assert_eq!(later, Reply::Spent(Spent::default()));
    daemon.stop().await;
}

#[tokio::test]
async fn what_was_said_is_found_in_all_threads() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("say The Needle is in here\nsay and nothing else").await;
    app.turn(TurnState::Finished).await;
    let search = |words: &str, among| app.client.call(Call::SearchThreads { words: words.into(), among });
    let Reply::Said(Said { lines, cut: false }) = soon(search("in needle", None)).await.unwrap() else {
        panic!("another answer");
    };
    // The message and the answer, the latest first.
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|it| it.thread == app.thread && it.text.ends_with("The Needle is in here")));
    let here = soon(search("needle", Some(vec![app.thread]))).await.unwrap();
    assert!(matches!(here, Reply::Said(it) if it.lines.len() == 2));
    let elsewhere = soon(search("needle", Some(vec![ThreadId::new()]))).await.unwrap();
    assert_eq!(elsewhere, Reply::Said(Said::default()));
    assert_eq!(soon(search("haystack", None)).await.unwrap(), Reply::Said(Said::default()));
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_projects_action_is_typed_into_a_shell() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let place = project(&app, dir.path()).await;
    let TerminalPlace::Project { project } = place else { unreachable!() };
    // Not what the shell only repeats.
    let command = if cfg!(windows) { "echo one_42" } else { "echo one_$((40+2))" };
    let actions = vec![ProjectAction { name: "Say".into(), command: command.into(), ..Default::default() }];
    soon(app.client.run(Command::SetActions { project, actions })).await.unwrap();
    let open = |action: &str| Call::OpenTerminal {
        terminal: TerminalId::new(),
        place,
        columns: 80,
        rows: 24,
        colors: None,
        program: None,
        action: Some(action.into()),
        login: None,
        server: None,
        afar: false,
    };
    let failure = soon(app.client.call(open("Other"))).await.unwrap_err();
    assert_eq!(crucible_proto::Failure::from(failure).reason, Some(Reason::NoAction));
    let call = open("Say");
    let Call::OpenTerminal { terminal, .. } = call else { unreachable!() };
    soon(app.client.call(call)).await.unwrap();
    let (shown, _watching) = Shown::watch(&app.client, terminal);
    shown.until("the answer", |it| it.text().contains("one_42")).await;
    daemon.stop().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_account_signs_in_and_works_in_a_folder_of_its_own() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let accounts = async |call| match soon(app.client.call(call)).await {
        Ok(Reply::Accounts { accounts }) => Ok(accounts),
        Err(error) => Err(crucible_proto::Failure::from(error).reason),
        other => panic!("{other:?}"),
    };
    let add = Call::AddAccount {
        provider: "scripted".into(),
        name: "Work".into(),
        account: String::new(),
        setup: None,
        acp: None,
    };
    let found = accounts(add).await.unwrap();
    let account = found.iter().find(|it| it.own).unwrap().id.clone();
    assert_eq!(accounts(Call::CheckAccounts).await.unwrap(), found);
    assert_eq!(accounts(Call::CheckLimits).await.unwrap(), found);

    let terminal = TerminalId::new();
    let call = Call::OpenTerminal {
        terminal,
        place: TerminalPlace::Machine,
        columns: 80,
        rows: 24,
        colors: None,
        program: None,
        action: None,
        login: Some(account.clone()),
        server: None,
        afar: false,
    };
    soon(app.client.call(call)).await.unwrap();
    let (shown, _watching) = Shown::watch(&app.client, terminal);
    shown.until("the login", |it| it.text().contains(&format!("signed in to {account}"))).await;

    let id = ThreadId::new();
    let create = Command::CreateThread {
        id,
        project: None,
        account: account.clone(),
        workdir: dir.path().to_string_lossy().into_owned(),
        branch: None,
        base: None,
        origin: None,
        beside: None,
        remote: None,
        model: None,
        effort: None,
        mode: Mode::Supervised,
    };
    soon(app.client.run(create)).await.unwrap();
    let remove = || Call::RemoveAccount { account: account.clone() };
    assert_eq!(accounts(remove()).await, Err(Some(Reason::AccountUsed)));
    let archive = Command::SetState { thread: id, state: ThreadState::Archived };
    soon(app.client.run(archive)).await.unwrap();
    assert_eq!(accounts(remove()).await.unwrap().len(), 1);
    assert_eq!(accounts(remove()).await, Err(Some(Reason::NoAccount)));
    daemon.stop().await;
}

#[tokio::test]
async fn a_backup_takes_the_place_of_a_damaged_database() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let status = async |client: &Client| soon(client.call(Call::Status)).await;
    assert!(matches!(
        soon(app.client.call(Call::RestoreDatabase { backup: None })).await,
        Err(ClientError::Refused(_))
    ));
    daemon.stop().await;
    let backup = profile.backups().join("daily-5.db");
    std::fs::create_dir_all(profile.backups()).unwrap();
    std::fs::rename(profile.database(), &backup).unwrap();
    std::fs::write(profile.backups().join("daily-6.db"), "this one is damaged too").unwrap();
    std::fs::write(profile.database(), "this is not a database".repeat(100)).unwrap();

    let daemon = Daemon::start(&profile);
    let (client, mut updates) = Client::start(&profile, "test");
    let mut broken = async || loop {
        if let Update::Broken(broken) = soon(updates.recv()).await.unwrap() {
            return broken;
        }
    };
    let found = broken().await;
    assert_eq!((found.cause, found.backups), (BrokenBy::Damage, vec![5]));
    assert!(
        matches!(status(&client).await, Err(ClientError::Refused(it)) if it.reason == Some(Reason::Broken))
    );
    assert!(soon(client.call(Call::RestoreDatabase { backup: Some(4) })).await.is_err(), "there is none");
    let restored = soon(client.call(Call::RestoreDatabase { backup: Some(5) })).await.unwrap();
    assert_eq!(restored, Reply::RestoredDatabase);
    let threads = loop {
        if let Update::Snapshot { overview, .. } = soon(updates.recv()).await.unwrap() {
            break overview.threads;
        }
    };
    assert_eq!(threads.iter().map(|it| it.id).collect::<Vec<_>>(), [app.thread]);
    assert!(status(&client).await.is_ok() && backup.exists());
    let names = std::fs::read_dir(profile.backups()).unwrap().flatten().map(|it| it.file_name());
    let damaged = names.filter(|it| it.to_string_lossy().starts_with("damaged-")).count();
    assert_eq!(damaged, 1);
    daemon.stop().await;
}

#[tokio::test]
async fn a_database_of_a_newer_version_is_left_alone() {
    let (_dir, profile) = profile();
    Daemon::start(&profile).stop().await;
    let mut bytes = std::fs::read(profile.database()).unwrap();
    // Where SQLite keeps the version of the schema.
    bytes[60..64].copy_from_slice(&99_u32.to_be_bytes());
    std::fs::write(profile.database(), &bytes).unwrap();
    let daemon = Daemon::start(&profile);
    let (client, mut updates) = Client::start(&profile, "test");
    let broken = loop {
        if let Update::Broken(broken) = soon(updates.recv()).await.unwrap() {
            break broken;
        }
    };
    assert_eq!((broken.cause, broken.backups), (BrokenBy::NewerVersion, vec![]));
    assert!(soon(client.call(Call::RestoreDatabase { backup: None })).await.is_err());
    daemon.stop().await;
    assert_eq!(std::fs::read(profile.database()).unwrap()[60..64], 99_u32.to_be_bytes());
}

#[tokio::test]
async fn what_an_agent_can_do_is_kept_for_its_project() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let skills = async |app: &App, account: &str, project| match soon(
        app.client.call(Call::Skills { account: account.into(), project }),
    )
    .await
    {
        Ok(Reply::Skills { skills, .. }) => skills.into_iter().map(|it| it.text).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert!(skills(&app, "scripted", None).await.is_empty());
    app.send("skill notes").await;
    app.turn(TurnState::Finished).await;
    assert_eq!(skills(&app, "scripted", None).await, ["/notes"]);
    // The user names it with a dollar sign, the agent gets it the way it wants it.
    app.send("say Take $notes for $20").await;
    app.turn(TurnState::Finished).await;
    let items = app.conversation().await.items;
    assert!(items.iter().any(|it| it.kind == ItemKind::Text { text: "Take /notes for $20".into() }));
    assert!(skills(&app, "scripted", Some(ProjectId::new())).await.is_empty());
    assert!(skills(&app, "another", None).await.is_empty());
    drop(daemon);
}

#[tokio::test]
async fn a_conversation_goes_back_and_goes_on_in_another_thread() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    for text in ["say one", "say two"] {
        app.send(text).await;
        app.turn(TurnState::Finished).await;
    }
    let heard = |conversation: &Conversation| {
        let texts = conversation.items.iter().filter_map(|it| match &it.kind {
            ItemKind::Text { text } => Some(text.clone()),
            _ => None,
        });
        texts.collect::<Vec<_>>()
    };
    let thread = app.thread;
    let turns = app.conversation().await.turns;
    let fork = ThreadId::new();
    soon(app.client.run(Command::Fork { id: fork, thread, before: None, branch: None, side: false }))
        .await
        .unwrap();
    soon(app.client.run(Command::GoBack { thread, turn: Some(turns[1].id) })).await.unwrap();
    assert_eq!(app.conversation().await.turns.len(), 2, "until something is sent");
    app.send("from").await;
    app.turn(TurnState::Finished).await;
    let here = heard(&app.conversation().await);
    // The session branched off there, and the agent was told about the files.
    assert_eq!(here[..2], ["one", "after say one"]);
    assert!(here.iter().any(|it| it.contains("gone back to this point")), "{here:?}");

    app.thread = fork;
    app.send("from").await;
    app.turn(TurnState::Finished).await;
    let there = heard(&app.conversation().await);
    assert_eq!(there, ["one", "two", "after say two"], "nothing to tell there");
    let Reply::Spent(Spent { turns }) = soon(app.client.call(Call::Spent { since: 0 })).await.unwrap() else {
        panic!("another answer");
    };
    assert_eq!(turns.len(), 4, "copies are not counted");

    // Brought back, the first one hears what was said there since then, and nothing of what it knows.
    soon(app.client.run(Command::MergeBack { thread: fork })).await.unwrap();
    app.thread = thread;
    app.send("from").await;
    app.turn(TurnState::Finished).await;
    let here = heard(&app.conversation().await);
    let told = here.join("\n");
    assert!(
        told.contains("brought it back") && told.contains("User: from") && !told.contains("User: say two"),
        "{told}"
    );
    daemon.stop().await;
}

/// What `call` was refused for.
async fn refused_for(client: &Client, call: Call) -> Option<Reason> {
    match soon(client.call(call)).await {
        Err(ClientError::Refused(failure)) => failure.reason,
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn a_thread_moves_to_another_computer_with_its_work_and_is_only_read_where_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first");
    std::fs::create_dir(&first).unwrap();
    git(&first, &["init", "--quiet", "--initial-branch", "main"]);
    std::fs::write(first.join("notes.md"), "one\n").unwrap();
    git(&first, &["add", "--all"]);
    git(&first, &["commit", "--quiet", "--message", "first"]);
    let server = dir.path().join("server.git");
    git(dir.path(), &["clone", "--quiet", "--bare", &first.to_string_lossy(), &server.to_string_lossy()]);
    let (here, there) = (dir.path().join("here"), dir.path().join("there"));
    for folder in [&here, &there] {
        git(dir.path(), &["clone", "--quiet", &server.to_string_lossy(), &folder.to_string_lossy()]);
    }
    let (profile_here, profile_there) =
        (Profile::new(dir.path().join("a")), Profile::new(dir.path().join("b")));
    let (daemon_here, daemon_there) = (Daemon::start(&profile_here), Daemon::start(&profile_there));
    let mut app = App::open(&profile_here).await;
    let tree = on_a_branch(&mut app, &here).await;
    app.send("say ready").await;
    app.turn(TurnState::Finished).await;
    std::fs::write(tree.join("notes.md"), "two\n").unwrap();
    git(&tree, &["commit", "--quiet", "--all", "--message", "second"]);
    std::fs::write(tree.join("notes.md"), "three\n").unwrap();
    std::fs::write(tree.join(".env"), "SECRET=1\n").unwrap();
    std::fs::write(tree.join(".gitignore"), ".env\n").unwrap();

    let (thread, id) = (app.thread, HandoverId::new());
    let parcel = match soon(app.client.call(Call::HandOut { thread, handover: id })).await.unwrap() {
        Reply::Parcel(parcel) => parcel,
        other => panic!("{other:?}"),
    };
    assert_eq!((parcel.commits, parcel.branch.as_deref()), (1, Some("crucible/work")));
    assert_eq!(parcel.files, [".gitignore", "notes.md"]);
    assert!(
        parcel.story.contains("User: say ready") && parcel.story.contains("Agent: ready"),
        "{}",
        parcel.story
    );
    // Locked here from now on.
    let send =
        Command::Send { thread, text: "more".into(), attachments: Vec::new(), delivery: Delivery::Queue };
    let call = Call::Run { command: CommandId::new(), body: send };
    assert_eq!(refused_for(&app.client, call).await, Some(Reason::HandedOver));

    let (other, mut updates) = Client::start(&profile_there, "test");
    let project = ProjectId::new();
    let root = there.to_string_lossy().into_owned();
    for command in [
        Command::AddProject { id: project, name: "p".into(), root },
        Command::TrustProject { project, trusted: true },
    ] {
        soon(other.run(command)).await.unwrap();
    }
    let take = |parcel: Parcel| Call::TakeOver {
        parcel: Box::new(parcel),
        project,
        account: "scripted".into(),
        from: "here".into(),
        story: "say we wrote the notes".into(),
    };
    let damaged = Parcel { patch: Blob(b"other".to_vec()), ..(*parcel).clone() };
    assert_eq!(refused_for(&other, take(damaged)).await, Some(Reason::Damaged));
    let took = |reply| match reply {
        Reply::TakenOver { thread } => thread,
        other => panic!("{other:?}"),
    };
    let moved = took(soon(other.call(take((*parcel).clone()))).await.unwrap());
    // Asked again after an answer that got lost, it is the same thread.
    assert_eq!(took(soon(other.call(take((*parcel).clone()))).await.unwrap()), moved);
    let go_on = |thread| Call::Run {
        command: CommandId::new(),
        body: Command::Send {
            thread,
            text: "go on".into(),
            attachments: Vec::new(),
            delivery: Delivery::Queue,
        },
    };
    // Nothing happens there until it was given up here.
    assert_eq!(refused_for(&other, go_on(moved)).await, Some(Reason::OtherHandover));
    soon(app.client.call(Call::HandedOver { thread, handover: id, to: "there".into() })).await.unwrap();
    assert_eq!(
        refused_for(&app.client, Call::HandBack { thread, handover: id }).await,
        Some(Reason::HandedOver)
    );
    soon(other.call(Call::Arrived { thread: moved, handover: id })).await.unwrap();

    let arrived = soon(async {
        loop {
            match updates.recv().await.unwrap() {
                Update::Event { event: Event::Thread(it), .. }
                    if it.id == moved && it.came.as_ref().is_some_and(|it| it.open) =>
                {
                    return it;
                }
                _ => {}
            }
        }
    })
    .await;
    let folder = std::path::PathBuf::from(&arrived.workdir);
    // Git may write the lines of this system.
    assert_eq!(std::fs::read_to_string(folder.join("notes.md")).unwrap().replace("\r\n", "\n"), "three\n");
    assert!(!folder.join(".env").exists(), "what Git ignores stays behind");
    assert_eq!(git(&folder, &["log", "-1", "--format=%s"]), "second");
    assert_eq!(arrived.branch.as_deref(), Some("crucible/work"));
    // The agent there is told what happened here, once.
    soon(other.run(Command::Send {
        thread: moved,
        text: "go on".into(),
        attachments: Vec::new(),
        delivery: Delivery::Queue,
    }))
    .await
    .unwrap();
    let said = async || match soon(other.call(Call::Conversation {
        thread: moved,
        short: false,
        parts: false,
        before: None,
    }))
    .await
    .unwrap()
    {
        Reply::Conversation(conversation) => conversation.items,
        reply => panic!("{reply:?}"),
    };
    let story = async || {
        said()
            .await
            .iter()
            .any(|it| matches!(&it.kind, ItemKind::Text { text } if text == "we wrote the notes"))
    };
    soon(async {
        while !story().await {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    daemon_here.stop().await;
    daemon_there.stop().await;
}

#[tokio::test]
async fn an_mcp_server_set_up_in_crucible_stays() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    let docs = McpSetup { name: "docs".into(), command: "docs-mcp".into(), ..McpSetup::default() };
    let Reply::McpSetups { servers } =
        soon(app.client.call(Call::SetUpMcp { server: docs.clone() })).await.unwrap()
    else {
        panic!()
    };
    assert_eq!(servers, std::slice::from_ref(&docs));
    // What an agent could not start is refused, and nothing changes.
    let broken = McpSetup { name: "my docs".into(), ..docs.clone() };
    assert!(soon(app.client.call(Call::SetUpMcp { server: broken })).await.is_err());
    drop(app);
    daemon.stop().await;
    let _daemon = Daemon::start(&profile);
    let app = App::open(&profile).await;
    assert_eq!(
        soon(app.client.call(Call::McpSetups)).await.unwrap(),
        Reply::McpSetups { servers: vec![docs] }
    );
    let removed = Call::RemoveMcp { name: "docs".into(), project: None };
    assert_eq!(soon(app.client.call(removed)).await.unwrap(), Reply::McpSetups { servers: Vec::new() });
}

#[tokio::test]
async fn a_thread_leads_a_team() {
    let (_dir, profile) = profile();
    let _daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    let tools = |token: String| Call::OwnTools { token };
    let Reply::OwnTools { tools: alone } = soon(app.client.call(tools(token.clone()))).await.unwrap() else {
        panic!()
    };
    assert!(!alone.iter().any(|it| it.name == "advisor_ask"));
    let lead = Call::Team { thread: app.thread, team: Some(Team::Thorough), template: None };
    let Reply::Tasks { teams, .. } = soon(app.client.call(lead)).await.unwrap() else { panic!() };
    assert_eq!(teams, [(app.thread, Team::Thorough)]);
    // A team has an advisor, and its agent is told how to lead.
    let Reply::OwnTools { tools: leading } = soon(app.client.call(tools(token.clone()))).await.unwrap()
    else {
        panic!()
    };
    assert!(leading.iter().any(|it| it.name == "advisor_ask"));
    let start = leading.iter().find(|it| it.name == "task_start").unwrap();
    assert!(start.description.contains("lead a team: workers with medium models"), "{}", start.description);
    let alone = Call::Team { thread: app.thread, team: None, template: None };
    let Reply::Tasks { teams, .. } = soon(app.client.call(alone)).await.unwrap() else { panic!() };
    assert!(teams.is_empty());
    // A template of the user's own leads as its base does.
    let unknown = Call::Team { thread: app.thread, team: None, template: Some("careful".into()) };
    assert!(soon(app.client.call(unknown.clone())).await.is_err());
    let careful = crucible_proto::TeamTemplate {
        name: "careful".into(),
        project: None,
        base: Team::Frugal,
        workers: [crucible_proto::ModelClass::Local; 4],
        advisor_elsewhere: true,
    };
    let save = Call::SaveTeamTemplate { template: careful.clone() };
    let saved = soon(app.client.call(save)).await.unwrap();
    assert_eq!(saved, Reply::TeamTemplates { templates: vec![careful] });
    let Reply::Tasks { teams, templated, .. } = soon(app.client.call(unknown)).await.unwrap() else {
        panic!()
    };
    assert_eq!(
        (teams, templated),
        (vec![(app.thread, Team::Frugal)], vec![(app.thread, "careful".to_owned())])
    );
    let Reply::OwnTools { tools: leading } = soon(app.client.call(tools(token))).await.unwrap() else {
        panic!()
    };
    let start = leading.iter().find(|it| it.name == "task_start").unwrap();
    assert!(start.description.contains("workers with cheap or local models"), "{}", start.description);
    let remove = Call::RemoveTeamTemplate { name: "careful".into(), project: None };
    soon(app.client.call(remove)).await.unwrap();
    let Reply::Tasks { teams, templated, .. } = soon(app.client.call(Call::Tasks)).await.unwrap() else {
        panic!()
    };
    assert_eq!((teams, templated), (vec![(app.thread, Team::Frugal)], Vec::new()));
}

#[tokio::test]
async fn an_agent_gets_a_secret_as_a_file_and_never_sees_it() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let thread = app.thread;
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let (token, client) = (app.token().await, app.client.clone());
    let ask = move |arguments: serde_json::Value| {
        let call = Call::UseTool { token: token.clone(), name: "request_secret".into(), arguments };
        let client = client.clone();
        tokio::spawn(async move { client.call(call).await })
    };
    let one = serde_json::json!({ "label": "Webhook secret", "reason": "For the push" });
    let no_page = serde_json::json!({ "label": "a", "reason": "b", "url": "file:///etc" });
    // Between turns nobody would see the card, and what is no page is refused at once.
    for (arguments, why) in [(one.clone(), "running turn"), (no_page, "https://")] {
        let Reply::Used { text, failed: true } = soon(ask(arguments)).await.unwrap().unwrap() else {
            panic!()
        };
        assert!(text.contains(why), "{text}");
    }
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let used = ask(serde_json::json!({ "label": "Account", "reason": "To sign in", "fields": [
        { "name": "email", "label": "Email", "secret": false },
        { "name": "password", "label": "Password" },
    ] }));
    let request = app.asked().await;
    let RequestKind::Secret(wish) = &request.kind else { panic!("{request:?}") };
    assert_eq!((wish.fields.len(), wish.fields[0].plain, wish.fields[1].plain), (2, true, false));
    let given = |values: &[(&str, &str)]| Call::AnswerSecret {
        thread,
        request: request.id,
        values: values.iter().map(|it| (it.0.to_owned(), it.1.to_owned())).collect(),
        from: None,
    };
    // Everything that was asked for is needed, and a plain yes is no answer.
    let half = soon(app.client.call(given(&[("email", "ada@example.com")]))).await;
    assert!(matches!(half, Err(ClientError::Refused(_))));
    let yes = Command::Answer { thread, request: request.id, answer: Answer::Allow };
    assert!(soon(app.client.run(yes)).await.is_err());
    let whole = given(&[("email", "ada@example.com"), ("password", "open sesame")]);
    soon(app.client.call(whole)).await.unwrap();
    let Reply::Used { text, failed: false } = soon(used).await.unwrap().unwrap() else { panic!() };
    assert!(!text.contains("sesame"), "{text}");
    let told: serde_json::Value = serde_json::from_str(&text).unwrap();
    let file = told["files"]["password"].as_str().unwrap();
    assert_eq!(
        (told["status"].as_str(), std::fs::read_to_string(file).unwrap()),
        (Some("saved"), "open sesame".into())
    );

    app.turn(TurnState::Running).await;
    let used = ask(one);
    let request = app.asked().await.id;
    let deny = Answer::Deny { reason: String::new() };
    soon(app.client.run(Command::Answer { thread, request, answer: deny })).await.unwrap();
    let Reply::Used { text, failed: false } = soon(used).await.unwrap().unwrap() else { panic!() };
    assert!(text.contains("\"declined\""), "{text}");
    let said = format!("{:?}", app.conversation().await.items);
    assert!(said.contains("Account was saved") && said.contains("Webhook secret was declined"), "{said}");
    assert!(!said.contains("sesame"));
    daemon.stop().await;
}

/// A machine that nothing answers for, which agents may turn off.
fn unreachable_machine() -> crucible_proto::machine::Machine {
    use crucible_proto::machine::{AgentAccess, Machine, SshWay};
    Machine {
        id: "atlas".into(),
        name: "Atlas".into(),
        ssh: SshWay { target: "nobody@crucible.invalid".into(), ..SshWay::default() },
        agents: AgentAccess { power: true, ..AgentAccess::default() },
        ..Machine::default()
    }
}

#[tokio::test]
async fn an_agent_turns_a_machine_off_only_if_the_user_agrees() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let thread = app.thread;
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    let listed = async || match soon(app.client.call(Call::OwnTools { token: token.clone() })).await.unwrap()
    {
        Reply::OwnTools { tools } => tools.into_iter().map(|it| it.name).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert!(!listed().await.contains(&"machine_power".to_owned()));
    let save = Call::SaveMachine { machine: Box::new(unreachable_machine()) };
    soon(app.client.call(save)).await.unwrap();
    let names = listed().await;
    assert!(names.contains(&"machine_power".to_owned()) && !names.contains(&"machine_run".to_owned()));
    let client = app.client.clone();
    let off = move || {
        let arguments = serde_json::json!({ "machine": "atlas", "act": "shut_down" });
        let call = Call::UseTool { token: token.clone(), name: "machine_power".into(), arguments };
        let client = client.clone();
        tokio::spawn(async move { client.call(call).await })
    };
    // Between turns nobody would see the question.
    let Reply::Used { text, failed: true } = soon(off()).await.unwrap().unwrap() else { panic!() };
    assert!(text.contains("running turn"), "{text}");
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let used = off();
    let request = app
        .until(|update| match update {
            Update::Event { event: Event::RequestOpened(request), .. } => Some(request.clone()),
            _ => None,
        })
        .await;
    let RequestKind::Permission { title, lasting, .. } = &request.kind else { panic!("{request:?}") };
    assert_eq!((title.as_str(), *lasting), ("Shut down Atlas and the virtual machines running on it", false));
    let deny = Answer::Deny { reason: "not now".into() };
    soon(app.client.run(Command::Answer { thread, request: request.id, answer: deny })).await.unwrap();
    let Reply::Used { text, failed: true } = soon(used).await.unwrap().unwrap() else { panic!() };
    assert_eq!(text, "The user declined: not now");
    // The turn goes on as before.
    app.turn(TurnState::Running).await;
    daemon.stop().await;
}

#[tokio::test]
async fn an_agent_asks_before_it_touches_a_thread_that_is_not_its_own() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let (thread, other) = (app.thread, app.another_thread().await);
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let client = app.client.clone();
    let using = move |name: &str, arguments: serde_json::Value| {
        let call = Call::UseTool { token: token.clone(), name: name.into(), arguments };
        let client = client.clone();
        tokio::spawn(async move { client.call(call).await })
    };
    let own = using("thread_change", serde_json::json!({ "act": "pin" }));
    let Reply::Used { text, failed: false } = soon(own).await.unwrap().unwrap() else { panic!() };
    assert_eq!(text, "Done.");
    let archive =
        || using("thread_change", serde_json::json!({ "act": "archive", "thread": other.to_string() }));
    for (answer, archived) in [(Answer::Deny { reason: String::new() }, false), (Answer::Allow, true)] {
        let used = archive();
        let request = app.asked().await;
        let RequestKind::Permission { title, .. } = &request.kind else { panic!("{request:?}") };
        assert!(title.starts_with("Archive the thread"), "{title}");
        soon(app.client.run(Command::Answer { thread, request: request.id, answer })).await.unwrap();
        let used = soon(used).await.unwrap().unwrap();
        assert!(matches!(used, Reply::Used { failed, .. } if failed != archived), "{used:?}");
    }
    // What it wants to be read is there word for word, before its turn ends.
    let told = using("tell_user", serde_json::json!({ "text": "# A draft" }));
    let Reply::Used { failed: false, .. } = soon(told).await.unwrap().unwrap() else { panic!() };
    let items = app.conversation().await.items;
    assert!(items.iter().any(|it| matches!(&it.kind, ItemKind::Text { text } if text == "# A draft")));
    // The user goes on with this one, so it is no task of the thread that started it.
    let start = using("thread_start", serde_json::json!({ "title": "Apart", "task": "hello" }));
    let request = app.asked().await;
    soon(app.client.run(Command::Answer { thread, request: request.id, answer: Answer::Allow }))
        .await
        .unwrap();
    let Reply::Used { text, failed: false } = soon(start).await.unwrap().unwrap() else { panic!() };
    assert!(text.starts_with("The thread "), "{text}");
    let Reply::Tasks { tasks, .. } = soon(app.client.call(Call::Tasks)).await.unwrap() else { panic!() };
    assert!(tasks.is_empty(), "{tasks:?}");
    let full = using("thread_start", serde_json::json!({ "title": "More", "task": "hello", "mode": "full" }));
    let Reply::Used { failed: true, .. } = soon(full).await.unwrap().unwrap() else { panic!() };
    // Its own thread works, so that waits for the end of the turn.
    let settle = using("thread_change", serde_json::json!({ "act": "settle" }));
    let Reply::Used { failed: false, .. } = soon(settle).await.unwrap().unwrap() else { panic!() };
    soon(app.client.run(Command::Stop { thread })).await.unwrap();
    app.until(|update| match update {
        Update::Event { event: Event::Thread(it), .. } if it.id == thread => {
            (it.state == crucible_proto::ThreadState::Settled).then_some(())
        }
        _ => None,
    })
    .await;
    daemon.stop().await;
}

#[tokio::test]
async fn an_agent_shows_others_nothing_that_the_user_declines() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let (project, thread) = (ProjectId::new(), ThreadId::new());
    let root = dir.path().to_string_lossy().into_owned();
    let add = Command::AddProject { id: project, name: "p".into(), root: root.clone() };
    soon(app.client.run(add)).await.unwrap();
    soon(app.client.run(Command::TrustProject { project, trusted: true })).await.unwrap();
    let mut create = create(thread);
    if let Command::CreateThread { project: of, workdir, .. } = &mut create {
        (*of, *workdir) = (Some(project), root);
    }
    soon(app.client.run(create)).await.unwrap();
    app.thread = thread;
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    let on = Call::SwitchToolGroup { group: "forge-write".into(), on: true };
    soon(app.client.call(on)).await.unwrap();
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    for (name, arguments, asked) in [
        (
            "create_issue",
            serde_json::json!({ "title": "Crash", "body": "It does" }),
            "Open the issue \"Crash\"",
        ),
        ("merge_pull_request", serde_json::json!({ "number": 7, "head": "abc" }), "Merge pull request #7"),
        ("open_pull_request", serde_json::json!({ "title": "New", "body": "" }), "Push this branch and open"),
        (
            "change_pull_request",
            serde_json::json!({ "number": 7, "state": "closed" }),
            "Close: pull request #7",
        ),
    ] {
        let call = Call::UseTool { token: token.clone(), name: name.into(), arguments };
        let client = app.client.clone();
        let used = tokio::spawn(async move { client.call(call).await });
        let request = app.asked().await;
        let RequestKind::Permission { title, .. } = &request.kind else { panic!("{request:?}") };
        assert!(title.starts_with(asked), "{title}");
        let answer = Answer::Deny { reason: String::new() };
        soon(app.client.run(Command::Answer { thread, request: request.id, answer })).await.unwrap();
        let Reply::Used { text, failed: true } = soon(used).await.unwrap().unwrap() else { panic!() };
        assert_eq!(text, "The user declined.");
    }
    daemon.stop().await;
}

#[tokio::test]
async fn an_agent_adds_a_project_and_servers_only_as_far_as_it_may() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let (project, thread) = (ProjectId::new(), ThreadId::new());
    let root = dir.path().to_string_lossy().into_owned();
    let add = Command::AddProject { id: project, name: "p".into(), root: root.clone() };
    soon(app.client.run(add)).await.unwrap();
    soon(app.client.run(Command::TrustProject { project, trusted: true })).await.unwrap();
    let mut create = create(thread);
    if let Command::CreateThread { project: of, workdir, .. } = &mut create {
        (*of, *workdir) = (Some(project), root);
    }
    soon(app.client.run(create)).await.unwrap();
    app.thread = thread;
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    let on = Call::SwitchToolGroup { group: "mcp-control".into(), on: true };
    soon(app.client.call(on)).await.unwrap();
    app.send("wait").await;
    app.turn(TurnState::Running).await;
    let client = app.client.clone();
    let using = move |name: &str, arguments: serde_json::Value| {
        let call = Call::UseTool { token: token.clone(), name: name.into(), arguments };
        let client = client.clone();
        tokio::spawn(async move { client.call(call).await })
    };
    let other = dir.path().join("other");
    std::fs::create_dir(&other).unwrap();
    let add = using("change_project", serde_json::json!({ "act": "add", "folder": other }));
    let request = app.asked().await;
    soon(app.client.run(Command::Answer { thread, request: request.id, answer: Answer::Allow }))
        .await
        .unwrap();
    let Reply::Used { text, failed: false } = soon(add).await.unwrap().unwrap() else { panic!() };
    assert!(text.contains("has to trust it"), "{text}");
    let listed = soon(using("list_projects", serde_json::Value::Null)).await.unwrap().unwrap();
    let Reply::Used { text, failed: false } = listed else { panic!() };
    assert!(text.contains("- other in") && text.contains("not trusted yet"), "{text}");
    assert!(text.contains("this thread's own"), "{text}");
    // It asks before commands, so it cannot set up a program that runs without asking.
    let set = serde_json::json!({ "act": "set", "name": "docs", "command": "docs-mcp" });
    let refused = soon(using("mcp_servers", set)).await.unwrap().unwrap();
    let Reply::Used { text, failed: true } = refused else { panic!() };
    assert!(text.contains("without asking"), "{text}");
    let list = soon(using("mcp_servers", serde_json::json!({ "act": "list" }))).await.unwrap().unwrap();
    let Reply::Used { text, failed: false } = list else { panic!() };
    assert_eq!(text, "None is set up in Crucible.");
    daemon.stop().await;
}

#[tokio::test]
async fn an_agent_hears_with_each_message_where_to_work() {
    let (_dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let mut machine = unreachable_machine();
    machine.agents.run = true;
    soon(app.client.call(Call::SaveMachine { machine: Box::new(machine) })).await.unwrap();
    let thread = app.thread;
    let on = Some(crucible_proto::WorkOn { machine: "atlas".into(), vm: None });
    for (on, told) in [
        (None, None),
        (on.clone(), Some("done on the machine Atlas")),
        (None, Some("on this computer again")),
    ] {
        soon(app.client.run(Command::WorkOn { thread, on })).await.unwrap();
        app.send("say where").await;
        app.turn(TurnState::Finished).await;
        let items = app.conversation().await.items;
        let last = items.iter().rev().find(|it| matches!(it.kind, ItemKind::Text { .. })).unwrap();
        let heard = format!("{:?}", last.kind);
        assert_eq!(heard.contains("Note from the app"), told.is_some(), "{heard}");
        assert!(told.is_none_or(|it| heard.contains(it)), "{heard}");
    }
    daemon.stop().await;
}

#[tokio::test]
async fn a_tool_allowed_for_good_in_a_project_is_not_asked_about_again() {
    let (dir, profile) = profile();
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let (project, thread) = (ProjectId::new(), ThreadId::new());
    let root = dir.path().to_string_lossy().into_owned();
    let add = Command::AddProject { id: project, name: "p".into(), root: root.clone() };
    soon(app.client.run(add)).await.unwrap();
    soon(app.client.run(Command::TrustProject { project, trusted: true })).await.unwrap();
    let mut create = create(thread);
    if let Command::CreateThread { project: of, workdir, .. } = &mut create {
        (*of, *workdir) = (Some(project), root);
    }
    soon(app.client.run(create)).await.unwrap();
    app.thread = thread;

    app.send("leave start_thread\nsay started").await;
    let request = app
        .until(|update| match update {
            Update::Event { event: Event::RequestOpened(request), .. } => Some(request.id),
            _ => None,
        })
        .await;
    let answer = Command::Answer { thread, request, answer: Answer::AllowAlways };
    soon(app.client.run(answer)).await.unwrap();
    app.turn(TurnState::Finished).await;
    let leaves = |reply| match reply {
        Reply::ToolGroups { leaves, .. } => leaves,
        other => panic!("{other:?}"),
    };
    let given = leaves(soon(app.client.call(Call::ToolGroups)).await.unwrap());
    assert_eq!(given, [ToolLeave { project, account: "scripted".into(), tool: "start_thread".into() }]);

    // It would wait here for good if it asked.
    app.send("leave start_thread\nsay again").await;
    app.turn(TurnState::Finished).await;
    let left = leaves(soon(app.client.call(Call::RevokeTools { leaves: given })).await.unwrap());
    assert!(left.is_empty());
    app.send("leave start_thread\nsay once more").await;
    app.turn(TurnState::Waiting).await;
    daemon.stop().await;
}

#[tokio::test]
async fn files_are_put_back_while_something_else_waits_for_a_server() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    let daemon = Daemon::start(&profile);
    let mut app = App::open(&profile).await;
    let tree = on_a_branch(&mut app, &root).await;
    let thread = app.thread;
    app.send("say done").await;
    app.turn(TurnState::Finished).await;
    std::fs::write(tree.join("mine"), "").unwrap();
    // It takes the connection and says nothing.
    let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let service = Generator {
        id: "silent".into(),
        kind: GeneratorKind::OpenAi,
        name: "Silent".into(),
        url: format!("http://{}/v1", silent.local_addr().unwrap()),
        key: "k".into(),
        key_from: None,
        has_key: true,
        off: false,
        models: Vec::new(),
    };
    let asking = app.client.call(Call::KeepGenerator { generator: service });
    tokio::pin!(asking);
    let asked = tokio::select! {
        kept = &mut asking => panic!("{kept:?}"),
        asked = soon(silent.accept()) => asked.unwrap(),
    };
    let discard =
        Call::Discard { thread, since: None, paths: vec!["mine".into()], section: None, against: None };
    let discarded = tokio::select! {
        kept = &mut asking => panic!("{kept:?}"),
        discarded = tokio::time::timeout(Duration::from_secs(10), app.client.call(discard)) => discarded,
    };
    assert!(matches!(discarded, Ok(Ok(Reply::Restored { .. }))), "{discarded:?}");
    assert!(!tree.join("mine").exists());
    drop(asked);
    daemon.stop().await;
}

#[tokio::test]
async fn a_switch_of_the_branch_goes_on_when_the_window_is_closed() {
    let (dir, profile) = profile();
    let root = dir.path().join("project");
    std::fs::create_dir(&root).unwrap();
    git(&root, &["init", "--quiet", "--initial-branch", "main"]);
    git(&root, &["commit", "--quiet", "--allow-empty", "--message", "first"]);
    git(&root, &["switch", "--quiet", "--create", "other"]);
    std::fs::write(root.join(".gitattributes"), "slow filter=slow\n").unwrap();
    std::fs::write(root.join("slow"), "all of it").unwrap();
    git(&root, &["add", "."]);
    git(&root, &["commit", "--quiet", "--message", "second"]);
    git(&root, &["switch", "--quiet", "main"]);
    let begun = dir.path().join("begun");
    let said = begun.to_string_lossy().replace('\\', "/");
    git(&root, &["config", "filter.slow.smudge", &format!(": > '{said}'; sleep 1; cat")]);
    let daemon = Daemon::start(&profile);
    let project = ProjectId::new();
    {
        let (client, _updates) = Client::start(&profile, "test");
        let root = root.to_string_lossy().into_owned();
        soon(client.run(Command::AddProject { id: project, name: "p".into(), root })).await.unwrap();
        let switching = client.call(Call::Switch { project, branch: "other".into(), create: false });
        let waits = async {
            while !begun.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::select! {
            switched = switching => panic!("{switched:?}"),
            () = soon(waits) => {}
        }
    }
    soon(async {
        // Git moves the branch only after it has let go of the index.
        while std::fs::read_to_string(root.join("slow")).unwrap_or_default() != "all of it"
            || root.join(".git/index.lock").exists()
            || !std::fs::read_to_string(root.join(".git/HEAD")).unwrap_or_default().contains("other")
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert_eq!(git(&root, &["branch", "--show-current"]).trim(), "other");
    daemon.stop().await;
}

/// One whose program does not start.
struct Unstartable;

impl Provider for Unstartable {
    fn account(&self) -> crucible_proto::Account {
        let name = "broken".to_owned();
        crucible_proto::Account { id: name.clone(), provider: name, ..Scripted.account() }
    }

    fn open(
        &self,
        _spec: &crucible_agent::SessionSpec,
        _events: crucible_agent::Events,
    ) -> anyhow::Result<Box<dyn crucible_agent::Session>> {
        anyhow::bail!("it does not start")
    }
}

#[tokio::test]
async fn an_advisor_that_does_not_start_says_so_and_can_be_asked_again() {
    let (_dir, profile) = profile();
    let providers: [(String, Arc<dyn Provider>); 2] =
        [("scripted".into(), Arc::new(Scripted)), ("broken".into(), Arc::new(Unstartable))];
    let home = Home::claim(profile.clone()).unwrap().with_own_tools(std::env::current_exe().unwrap());
    let task = tokio::spawn(async move { serve(home, Providers::from(providers)).await.unwrap() });
    let daemon = Daemon { profile: profile.clone(), task };
    let mut app = App::open(&profile).await;
    app.send("crucible").await;
    app.turn(TurnState::Finished).await;
    let token = app.token().await;
    let advised = Call::Advised { thread: app.thread, on: true };
    soon(app.client.call(advised)).await.unwrap();
    for _ in 0..2 {
        let ask = Call::UseTool {
            token: token.clone(),
            name: "advisor_ask".into(),
            arguments: serde_json::json!({ "question": "which way?", "account": "broken" }),
        };
        let Reply::Used { text, .. } = soon(app.client.call(ask)).await.unwrap() else { panic!() };
        assert!(!text.contains("still answers"), "{text}");
    }
    daemon.stop().await;
}
