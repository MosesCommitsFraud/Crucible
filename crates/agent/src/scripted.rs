//! A provider that follows the message instead of a model, for tests and for working on the interface
//! without using up a plan. Each line of a message is a step:
//!
//! `think <text>`, `say <text>`, `tool <command>` (`long` gives back a thousand lines), `ask <command>`, `wait` (until stopped), `ignore stops`,
//! `slowly <text>` (100 words a second), `limit <milliseconds>` (until it starts over), `fail <error>`, `crash`, `server <name>` (one that
//! wants a sign-in), `background <title>`, `writes <file>` (what that writes to), `crucible` (says the token of Crucible's own
//! tools), `forget` (this session cannot be continued later). Any other line is repeated as the answer.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use crucible_proto::{
    Account, Answer, Background, Capabilities, ItemId, ItemKind, Limit, Mode, RequestId, RequestKind, Server,
    ServerState, Skill, SkillSource, Time, Tool, ToolClass, ToolState, TurnId, Usage,
};
use tokio::sync::mpsc;

use crate::process::Lost;
use crate::{Ended, Events, Login, Prompt, Provider, ProviderEvent, Session, SessionSpec, SignIn, now};

/// What its accounts say they belong to.
pub const NAME: &str = "scripted";

/// The name of a session that is not kept.
const FORGOTTEN: &str = "forgotten";

pub struct Scripted;

/// With a login that does nothing.
struct Another(Login);

impl Provider for Another {
    fn account(&self) -> Account {
        Account { id: self.0.id.clone(), name: self.0.name.clone(), own: true, ..Scripted.account() }
    }

    fn sign_in(&self) -> Option<SignIn> {
        // Waits for a key, because its terminal closes when it ends, maybe before anyone has looked.
        let (program, arguments) = if cfg!(windows) {
            ("cmd.exe", ["/C", "echo signed in to %CRUCIBLE_SCRIPTED%& pause"])
        } else {
            ("/bin/sh", ["-c", "echo signed in to $CRUCIBLE_SCRIPTED; read -r _"])
        };
        Some(SignIn {
            program: program.into(),
            arguments: arguments.map(str::to_owned).to_vec(),
            environment: vec![("CRUCIBLE_SCRIPTED".into(), self.0.id.clone().into())],
        })
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        Scripted.open(spec, events)
    }
}

impl Provider for Scripted {
    fn account(&self) -> Account {
        Account {
            id: NAME.into(),
            name: "Scripted".into(),
            version: Some("1".into()),
            provider: NAME.into(),
            own: false,
            signs_in: true,
            only: false,
            missing: false,
            unchecked: None,
            who: None,
            signed_out: false,
            plan: None,
            email: None,
            endpoint: None,
            signs_out: false,
            setup: None,
            same_as: None,
            problem: None,
            capabilities: Capabilities {
                steer: false,
                reads: false,
                resume: true,
                fork: true,
                modes: vec![Mode::ReadOnly, Mode::Supervised, Mode::Full],
                efforts: Vec::new(),
                writes: false,
                studies: false,
                lists: false,
                forgets: false,
            },
            models: Vec::new(),
            limits: Vec::new(),
            limits_at: None,
            resets: None,
        }
    }

    fn another(&self, login: Login) -> Option<Arc<dyn Provider>> {
        Some(Arc::new(Another(login)))
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let (calls, inbox) = mpsc::unbounded_channel();
        if spec.native.as_deref() == Some(FORGOTTEN) {
            return Err(Lost.into());
        }
        let native = spec.native.clone().unwrap_or_else(|| ItemId::new().to_string());
        let from = spec.native.is_none().then(|| spec.from.clone()).flatten().map(|it| it.at);
        let token = spec.crucible.as_ref().map(|it| it.token.clone());
        let actor = Actor {
            events,
            inbox,
            ignores_stops: false,
            background: Vec::new(),
            later: None,
            from,
            token,
            limits: Vec::new(),
        };
        tokio::spawn(actor.run(native));
        Ok(Box::new(Handle { calls }))
    }
}

enum Call {
    Send(Prompt),
    Answer(String, Answer),
    Interrupt,
    StopBackground(String),
    Kill,
}

struct Handle {
    calls: mpsc::UnboundedSender<Call>,
}

impl Handle {
    fn call(&self, call: Call) -> Result<()> {
        if self.calls.send(call).is_err() {
            bail!("the session has ended");
        }
        Ok(())
    }
}

impl Session for Handle {
    fn send(&mut self, prompt: Prompt) -> Result<()> {
        self.call(Call::Send(prompt))
    }

    fn steer(&mut self, _: Prompt) -> Result<()> {
        bail!("this provider cannot steer")
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Result<()> {
        self.call(Call::Answer(native.into(), answer.clone()))
    }

    fn interrupt(&mut self) -> Result<()> {
        self.call(Call::Interrupt)
    }

    fn stop_background(&mut self, id: &str) -> Result<()> {
        self.call(Call::StopBackground(id.into()))
    }

    fn kill(&mut self) {
        let _ = self.calls.send(Call::Kill);
    }
}

struct Actor {
    events: Events,
    inbox: mpsc::UnboundedReceiver<Call>,
    ignores_stops: bool,
    background: Vec<Background>,
    /// What it does on its own once the turn has ended.
    later: Option<String>,
    /// The place in another session it branched off from.
    from: Option<String>,
    /// For Crucible's own tools.
    token: Option<String>,
    /// What stopped the turn at hand.
    limits: Vec<Limit>,
}

/// Why a turn's steps stopped early.
enum Cut {
    Ended(Ended),
    Gone(Option<String>),
}

impl Actor {
    async fn emit(&self, event: ProviderEvent) {
        // Nobody listens once the daemon has let go of the session.
        let _ = self.events.send(event).await;
    }

    async fn run(mut self, native: String) {
        self.emit(ProviderEvent::Session { native }).await;
        let error = loop {
            match self.inbox.recv().await {
                Some(Call::Send(Prompt { text, images, .. })) => {
                    self.emit(ProviderEvent::Working).await;
                    self.emit(ProviderEvent::Reached { at: format!("after {text}") }).await;
                    for image in images {
                        self.say(
                            &format!("sees {}, {} bytes", image.media, image.data.0.len()),
                            Duration::ZERO,
                        )
                        .await;
                    }
                    let how = match self.turn(&text).await {
                        Ok(()) => Ended::Finished,
                        Err(Cut::Ended(how)) => how,
                        Err(Cut::Gone(error)) => break error,
                    };
                    let words = text.split_whitespace().count() as u64;
                    let limits = std::mem::take(&mut self.limits);
                    let usage = Usage { input: words, output: words, limits, ..Usage::default() };
                    self.emit(ProviderEvent::TurnEnded { how, usage: Some(usage) }).await;
                    if let Some(text) = self.later.take() {
                        let turn = TurnId::new();
                        self.emit(ProviderEvent::OwnTurn { turn }).await;
                        let how = match self.turn(&text).await {
                            Ok(()) => Ended::Finished,
                            Err(Cut::Ended(how)) => how,
                            Err(Cut::Gone(error)) => break error,
                        };
                        self.emit(ProviderEvent::OwnTurnEnded { turn, how, usage: None }).await;
                    }
                }
                Some(Call::Answer(..) | Call::Interrupt) => {}
                Some(Call::StopBackground(id)) => self.stop_background(&id).await,
                Some(Call::Kill) | None => break None,
            }
        };
        self.emit(ProviderEvent::Exited { error }).await;
    }

    async fn turn(&mut self, text: &str) -> Result<(), Cut> {
        for line in text.lines() {
            let (step, rest) = line.split_once(' ').unwrap_or((line, ""));
            match step {
                "forget" => self.emit(ProviderEvent::Session { native: FORGOTTEN.into() }).await,
                "from" => {
                    let from = self.from.clone().unwrap_or_else(|| "the start".into());
                    self.say(&from, Duration::ZERO).await;
                }
                "think" => {
                    let id = ItemId::new();
                    let thought = |done| ItemKind::Thinking { text: rest.into(), done };
                    self.emit(ProviderEvent::Item { id, kind: thought(false) }).await;
                    self.emit(ProviderEvent::Item { id, kind: thought(true) }).await;
                }
                "tool" => self.tool(rest, ToolState::Done).await,
                "ask" | "leave" => {
                    let native = ItemId::new().to_string();
                    let kind = RequestKind::Permission {
                        tool: "Shell".into(),
                        class: ToolClass::Command,
                        title: rest.into(),
                        input: Default::default(),
                        lasting: true,
                        always: (step == "leave").then(|| rest.into()),
                    };
                    let id = RequestId::new();
                    self.emit(ProviderEvent::RequestOpened { id, native: native.clone(), kind }).await;
                    let allowed = self.wait_for(Some(&native)).await?;
                    self.tool(rest, if allowed { ToolState::Done } else { ToolState::Cancelled }).await;
                }
                "wait" => {
                    self.wait_for(None).await?;
                }
                "later" => self.later = Some(rest.into()),
                "background" => {
                    self.background.push(Background {
                        id: ItemId::new().to_string(),
                        call: None,
                        file: None,
                        title: rest.into(),
                        class: ToolClass::Command,
                        since: 0,
                    });
                    self.emit(ProviderEvent::Background(self.background.clone())).await;
                }
                // The last one in the background writes there.
                "writes" => {
                    self.background.last_mut().into_iter().for_each(|it| it.file = Some(rest.into()));
                    self.emit(ProviderEvent::Background(self.background.clone())).await;
                }
                "skill" => {
                    let skill = Skill {
                        name: rest.into(),
                        detail: String::new(),
                        text: format!("/{rest}"),
                        switched_off: false,
                        source: Some(SkillSource::Personal),
                    };
                    self.emit(ProviderEvent::Skills(vec![skill])).await;
                }
                "server" => {
                    let server = Server {
                        name: rest.into(),
                        state: ServerState::SignIn,
                        tools: Vec::new(),
                        problem: None,
                        switched_off: false,
                    };
                    self.emit(ProviderEvent::Servers(vec![server])).await;
                }
                "ignore" => self.ignores_stops = true,
                "limit" => {
                    let resets = now() + rest.parse::<Time>().unwrap_or(0);
                    self.limits = vec![Limit {
                        window: "five_hour".into(),
                        lasts: Some(300),
                        used: Some(1.0),
                        resets: Some(resets),
                        warned: false,
                        reached: true,
                    }];
                    return Err(Cut::Ended(Ended::Failed("the limit is reached".into())));
                }
                "fail" => return Err(Cut::Ended(Ended::Failed(rest.into()))),
                "crash" => return Err(Cut::Gone(Some("the process ended unexpectedly".into()))),
                "slowly" => self.say(rest, Duration::from_millis(10)).await,
                "crucible" => {
                    let said =
                        self.token.as_ref().map_or_else(|| "no token".to_owned(), |it| format!("token {it}"));
                    self.say(&said, Duration::ZERO).await;
                }
                _ => self.say(line.strip_prefix("say ").unwrap_or(line), Duration::ZERO).await,
            }
        }
        Ok(())
    }

    async fn stop_background(&mut self, id: &str) {
        self.background.retain(|it| it.id != id);
        self.emit(ProviderEvent::Background(self.background.clone())).await;
    }

    async fn say(&self, text: &str, pause: Duration) {
        let id = ItemId::new();
        self.emit(ProviderEvent::Item { id, kind: ItemKind::Text { text: String::new() } }).await;
        for word in text.split_inclusive(' ') {
            self.emit(ProviderEvent::Append { id, text: word.into() }).await;
            if !pause.is_zero() {
                tokio::time::sleep(pause).await;
            }
        }
    }

    async fn tool(&self, command: &str, end: ToolState) {
        let id = ItemId::new();
        let tool = |state, output: &str| {
            ItemKind::Tool(Tool {
                call: id.to_string(),
                name: "Shell".into(),
                class: ToolClass::Command,
                title: command.into(),
                input: Default::default(),
                output: output.into(),
                diff: None,
                state,
                parent: None,
                images: Vec::new(),
            })
        };
        self.emit(ProviderEvent::Item { id, kind: tool(ToolState::Running, "") }).await;
        let said = match command {
            "long" => (1..=1000).map(|it| format!("line {it}\n")).collect(),
            _ => "done\n".to_owned(),
        };
        self.emit(ProviderEvent::Item { id, kind: tool(end, &said) }).await;
    }

    /// Waits for the answer to `native`, or with `None` for a stop.
    async fn wait_for(&mut self, native: Option<&str>) -> Result<bool, Cut> {
        loop {
            match self.inbox.recv().await {
                Some(Call::Answer(id, answer)) if Some(id.as_str()) == native => {
                    return Ok(matches!(answer, Answer::Allow | Answer::AllowSession));
                }
                Some(Call::Interrupt) if !self.ignores_stops => return Err(Cut::Ended(Ended::Stopped)),
                Some(Call::StopBackground(id)) => self.stop_background(&id).await,
                Some(Call::Kill) | None => return Err(Cut::Gone(None)),
                Some(_) => {}
            }
        }
    }
}
