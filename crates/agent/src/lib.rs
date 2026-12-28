//! What every provider of coding agents has to offer. Adapters translate a provider's own protocol into
//! [`ProviderEvent`]s; nothing outside an adapter asks which provider it talks to.

pub mod catalog;
pub mod elicit;
mod form;
pub mod history;
pub mod past;
pub mod port;
pub mod process;
pub mod prompt;
pub mod question;
pub mod scripted;
pub mod skills;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
pub use crucible_core::{Ended, ProviderEvent};
use crucible_proto::{Account, AgentSessions, Answer, Extras, LimitReset, Mode, Model, Point, Skill, Time};
pub use prompt::Prompt;
use tokio::sync::mpsc;

/// Where a session reports. Bounded, so a fast provider waits for the daemon.
pub type Events = mpsc::Sender<ProviderEvent>;

/// Everything a session is opened with. A thread whose settings change gets a new session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSpec {
    /// Everything the session starts finds it as [`process::MARK`].
    pub thread: String,
    pub workdir: PathBuf,
    /// The provider's session to continue.
    pub native: Option<String>,
    /// Or the place in one to branch off from. That one stays as it is.
    pub from: Option<Point>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub extras: Extras,
    pub mode: Mode,
    /// MCP servers that the user switched off for this account. The agent does not get their tools. Skills
    /// that are off come as [`SKILL`] and their name.
    pub off: Vec<String>,
    /// Crucible's own tools, for this thread alone.
    pub crucible: Option<Crucible>,
    /// The MCP servers set up in Crucible for this thread's project.
    pub servers: Vec<crucible_proto::McpSetup>,
    /// Whether the agent may ask after a long rest if the conversation is to be summed up before it goes on.
    pub asks_to_compact: bool,
    /// What the thread works toward, as it was known last.
    pub goal: Option<crucible_proto::Goal>,
    /// The agent signs no commit and no pull request. The user is their only author.
    pub unsigned: bool,
    /// What the agent is told about where it runs, in one line, beside its own instructions and the user's.
    pub note: String,
}

/// A server set up in Crucible as an agent that reads MCP servers as JSON starts it, with its name.
pub fn set_up(server: &crucible_proto::McpSetup) -> (String, serde_json::Value) {
    let value = match &server.url {
        Some(url) => {
            let mut value = serde_json::json!({ "type": "http", "url": url });
            let headers = server.sent();
            if !headers.is_empty() {
                value["headers"] =
                    headers.into_iter().map(|(name, it)| (name, serde_json::Value::from(it))).collect();
            }
            value
        }
        None => {
            let env: serde_json::Map<String, serde_json::Value> =
                server.env.iter().map(|(name, value)| (name.clone(), value.as_str().into())).collect();
            serde_json::json!({ "type": "stdio", "command": server.command, "args": server.args, "env": env })
        }
    };
    (server.name.clone(), value)
}

/// What a skill that is switched off begins with in [`SessionSpec::off`].
pub const SKILL: &str = "skill:";
/// The same for a plugin, followed by its id.
pub const PLUGIN: &str = "plugin:";

/// The name of an MCP server that is switched off, and not a skill or plugin.
pub fn server_off(name: &str) -> bool {
    !name.starts_with(SKILL) && plugin_off(name).is_none()
}

/// The id of a plugin that is switched off. Claude Code calls a server that a plugin brings `plugin:<plugin>:<server>`.
pub fn plugin_off(name: &str) -> Option<&str> {
    name.strip_prefix(PLUGIN).filter(|it| !it.contains(':'))
}

/// Crucible's own MCP server: the program that serves it, and the token that ties it to one thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crucible {
    pub program: PathBuf,
    /// The daemon's data folder, so that the server reaches this daemon and no other.
    pub data: PathBuf,
    pub token: String,
}

impl Crucible {
    /// The name the agent knows the server by.
    pub const NAME: &'static str = "crucible";
    /// Where its server finds [`SessionSpec::note`], for agents that take it from nowhere else.
    pub const NOTE: &'static str = "CRUCIBLE_NOTE";

    pub fn arguments(&self) -> Vec<String> {
        vec!["mcp".into()]
    }

    pub fn environment(&self) -> Vec<(String, String)> {
        let data = self.data.to_string_lossy().into_owned();
        vec![("CRUCIBLE_DATA".into(), data), ("CRUCIBLE_TOKEN".into(), self.token.clone())]
    }

    /// How an agent that reads MCP servers as JSON starts it.
    pub fn server(&self) -> serde_json::Value {
        let environment: serde_json::Map<String, serde_json::Value> =
            self.environment().into_iter().map(|(name, value)| (name, value.into())).collect();
        serde_json::json!({ "command": self.program, "args": self.arguments(), "env": environment })
    }
}

impl SessionSpec {
    /// What everything that the session starts finds in its environment: whose it is, and the ports of its folder.
    pub fn marks(&self) -> [(&'static str, String); 2] {
        [(process::MARK, self.thread.clone()), (port::PORT, port::of(&self.workdir).to_string())]
    }

    /// Whether a session opened with `self` can go on under `wanted`. Where it started is not a setting:
    /// the native id only appears once the session runs. What it was told is not worth a new one.
    pub fn serves(&self, wanted: &Self) -> bool {
        let settings = |spec: &Self| Self {
            native: None,
            from: None,
            goal: None,
            asks_to_compact: false,
            note: String::new(),
            ..spec.clone()
        };
        settings(self) == settings(wanted)
    }
}

/// One of several logins of the same provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub id: String,
    pub name: String,
    /// Where the provider's own program keeps it.
    pub folder: PathBuf,
}

/// What a provider's program finds in its environment besides everything it has there anyway: where its login is, if
/// that is not its own default, and what the user set for the account.
pub type Environment = Vec<(OsString, OsString)>;

/// What the user wants differently for one account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    /// A path, or a name that is looked for as usual.
    pub program: Option<String>,
    /// Where the program keeps its settings and conversations. Accounts with a folder of their own ignore it.
    pub home: Option<PathBuf>,
    /// Keeps the login apart, while all else is shared with `home`. For programs that can do that.
    pub shadow: Option<PathBuf>,
    /// Added when a session starts.
    pub arguments: Vec<String>,
    pub variables: Vec<(String, String)>,
}

/// How the provider's own program signs the user in. It runs in a terminal, and Crucible never reads what is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignIn {
    pub program: PathBuf,
    pub arguments: Vec<String>,
    pub environment: Environment,
}

pub trait Provider: Send + Sync {
    /// The account as it was last detected. Never starts a project, a hook or a login.
    fn account(&self) -> Account;

    /// Offers these models, which it had when Crucible last ran, until its program has said which there are.
    fn recall(&self, _models: Vec<Model>) {}

    /// From now on it is started like this. Sessions that run stay as they are.
    fn set_up(&self, _setup: Setup) {}

    /// Looks for the version and the login again, which can take a while.
    fn check(&self) {}

    /// Asks how much of the limits of the subscription is left, where the program can say so without a turn.
    fn check_limits(&self) {}

    /// Uses up a credit of the subscription that starts its limits over, and looks at them again. `None` where there
    /// are no such credits. Called again after a failure it must not use up a second one.
    fn reset_limits(&self) -> Option<Result<LimitReset>> {
        None
    }

    fn sign_in(&self) -> Option<SignIn> {
        None
    }

    /// The same for a user who sits at another computer and cannot use a browser that opens on this one.
    fn sign_in_from_afar(&self) -> Option<SignIn> {
        self.sign_in()
    }

    /// Has the program forget its login. It must not ask anything then.
    fn sign_out(&self) -> Option<SignIn> {
        None
    }

    /// How the user signs in at one of its MCP servers, in a terminal.
    fn server_sign_in(&self, _server: &str) -> Option<SignIn> {
        None
    }

    /// The folders it has worked in, as it notes them itself.
    fn projects(&self) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Its own records of the conversations it had, if they can be read. Asking for them reads nothing.
    fn history(&self) -> Option<history::History> {
        None
    }

    /// How it is asked about the sessions it keeps, if it can be.
    fn keeper(&self) -> Option<Box<dyn Keeper>> {
        None
    }

    /// The skills it would have in `root`, as far as they lie in folders. This starts nothing.
    fn skills(&self, _root: Option<&Path>) -> Vec<Skill> {
        Vec::new()
    }

    /// The same program with another login, if it can have more than one.
    fn another(&self, _login: Login) -> Option<Arc<dyn Provider>> {
        None
    }

    /// Asks a model one thing, if the program can do that apart from a session and without tools. Accounts that can
    /// say so with [`Capabilities::writes`](crucible_proto::Capabilities::writes).
    fn question(&self, _question: question::Question) -> Option<question::Answering> {
        None
    }

    /// Opens or continues a session. Everything it reports goes to `events`, ending with
    /// [`ProviderEvent::Exited`].
    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>>;
}

/// A program that keeps its sessions where only it can read them, and answers for them. Every question starts it, and
/// may take a minute. An account says with its [`Capabilities`](crucible_proto::Capabilities) which it can be asked.
pub trait Keeper: Send {
    /// Its sessions in this folder, from where the last answer ended.
    fn list(&self, root: &Path, after: Option<&str>) -> Result<AgentSessions>;
    /// What was said in one of them. Without a word if the agent only goes on with it.
    fn tell(&self, root: &Path, session: &str) -> Result<past::Past>;
    fn forget(&self, root: &Path, session: &str) -> Result<()>;
    /// Whether it can be asked to forget its login.
    fn leaves(&self) -> bool;
    fn sign_out(&self) -> Result<()>;
}

/// A running session. Calls only hand something over; what comes of it arrives as events.
pub trait Session: Send {
    fn send(&mut self, prompt: Prompt) -> Result<()>;
    /// Adds to the running turn. Only called if the account can steer.
    fn steer(&mut self, prompt: Prompt) -> Result<()>;
    /// Answers the request with the provider's id `native`.
    fn answer(&mut self, native: &str, answer: &Answer) -> Result<()>;
    fn interrupt(&mut self) -> Result<()>;
    /// Ends something in the background, by the id it was reported with.
    fn stop_background(&mut self, _id: &str) -> Result<()> {
        Ok(())
    }
    /// Whether something the agent started goes on without a turn, such as a command in the background. It would
    /// end together with the session.
    fn busy(&self) -> bool {
        false
    }
    /// The number of its own process, if it has one.
    fn pid(&self) -> Option<u32> {
        None
    }
    /// Ends the session's own process and everything it started.
    fn kill(&mut self);
}

/// The most output kept per call. Agents read files that are far longer than anyone reads in a chat.
const OUTPUT: usize = 64 * 1024;

/// A tool's output, cut off where nobody reads on.
pub fn clip(text: &str) -> String {
    if text.len() <= OUTPUT {
        return text.to_owned();
    }
    let end = text.floor_char_boundary(OUTPUT);
    format!("{}\n… {} more bytes", &text[..end], text.len() - end)
}

/// The images among the parts of what a tool gave back, as MCP and Anthropic write them.
pub fn pictures(content: &serde_json::Value) -> Vec<crucible_proto::Blob> {
    /// More than these are seldom looked at.
    const MOST: usize = 8;
    let parts = content.as_array().into_iter().flatten();
    // The protocol of Zed puts each of them into another one.
    let parts = parts.map(|it| if it["type"] == "content" { &it["content"] } else { it });
    let images = parts.filter(|it| it["type"] == "image");
    let data = images.map(|it| if it["data"].is_string() { &it["data"] } else { &it["source"]["data"] });
    data.filter_map(|it| serde_json::from_value(it.clone()).ok()).take(MOST).collect()
}

/// Milliseconds since 1970, as the protocol counts time.
pub fn now() -> Time {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |it| it.as_millis() as Time)
}

/// How a path is shown: from the folder the agent works in, if it is below it.
pub fn inside(path: &str, workdir: &Path) -> String {
    let below = Path::new(path).strip_prefix(workdir).ok().filter(|it| !it.as_os_str().is_empty());
    below.map_or_else(|| path.to_owned(), |it| it.display().to_string())
}

/// Whether an agent that cannot continue a session says that there is none, and not that something else went wrong,
/// which may work the next time.
pub fn is_gone(said: &str) -> bool {
    let said = said.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|it| said.contains(it));
    any(&["session", "thread", "rollout", "conversation", "message", "resource", "entry"])
        && any(&[
            "not found",
            "no such",
            "not exist",
            "n't exist",
            "no longer",
            "unknown",
            "missing",
            "no rollout",
            "no session",
        ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_session_is_gone() {
        for said in [
            "no rollout found for thread id 1",
            "Session not found: ses_1",
            "No session found matching 'a'",
            "Unknown session",
            "The thread does not exist",
        ] {
            assert!(is_gone(said), "{said}");
        }
        for said in [
            "thread 1 already has an active writer",
            "Could not reach the server",
            "Not signed in",
            "file not found",
        ] {
            assert!(!is_gone(said), "{said}");
        }
    }
}
