//! What the daemon tells about MCP servers that do not work, and what a session goes without.

use crucible_proto::{Server, ServerState};

use super::*;

/// Speaks as Claude Code, with one server that does not start and one of the account at Claude.
#[derive(Default)]
struct Serving(std::sync::Mutex<Vec<Vec<String>>>);

impl Provider for Serving {
    fn account(&self) -> Account {
        Account { id: "claude".into(), provider: "claude".into(), ..Scripted.account() }
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        self.0.lock().unwrap().push(spec.off.clone());
        let server = |name: &str, state| Server {
            name: name.into(),
            state,
            tools: Vec::new(),
            problem: None,
            switched_off: false,
        };
        let servers = vec![
            server("docs", ServerState::Failed),
            server("notes", ServerState::Ready),
            server("claude.ai Mail", ServerState::SignIn),
        ];
        events.try_send(ProviderEvent::Servers(servers))?;
        Scripted.open(spec, events)
    }
}

#[tokio::test(start_paused = true)]
async fn a_server_that_does_not_start_is_told_until_no_agent_gets_it() {
    let dir = tempfile::tempdir().unwrap();
    let provider = Arc::new(Serving::default());
    let providers: Providers = BTreeMap::from([("claude".into(), provider.clone() as Arc<dyn Provider>)]);
    let attachments = Attachments::new(dir.path().join("attachments"));
    let profile = Profile::new(dir.path().to_owned());
    let store = opened(Store::in_memory().unwrap());
    let (engine, stopped) = start(store, providers, &profile, attachments, Terminals::new(), None).unwrap();
    let thread = ThreadId::new();
    let create = Command::CreateThread {
        id: thread,
        project: None,
        account: "claude".into(),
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
    let troubles = async |bar: Option<(&str, bool)>| {
        let bar = bar.map(|it| (it.0.to_owned(), it.1));
        let Ok(Reply::McpTroubles { barred, troubles }) = engine.mcp_troubles(bar).await else { panic!() };
        (barred, troubles)
    };
    let (barred, told) = troubles(None).await;
    let names: Vec<_> = told.iter().map(|it| (it.name.as_str(), it.can_go, it.signs_in)).collect();
    assert_eq!((names, told[0].thread), (vec![("docs", true, false)], thread));
    assert!(barred.is_empty());

    let (barred, told) = troubles(Some(("docs", true))).await;
    assert!(barred == ["docs"] && told.is_empty());
    send(&engine, thread, "say two").await;
    assert_eq!(*provider.0.lock().unwrap(), [vec![], vec!["docs".to_owned()]]);
    // One set up in Crucible under that name is another server, and gets to the agent.
    let own =
        crucible_proto::McpSetup { name: "docs".into(), command: "docs-mcp".into(), ..Default::default() };
    engine.mcp_setups(Some(McpChange::Set(Box::new(own)))).await.unwrap();
    send(&engine, thread, "say three").await;
    assert_eq!(provider.0.lock().unwrap()[2], Vec::<String>::new());
    let (barred, told) = troubles(None).await;
    assert!(barred == ["docs"] && told.iter().map(|it| &it.name).eq(["docs"]));

    engine.shut_down().await;
    stopped.await.unwrap();
}
