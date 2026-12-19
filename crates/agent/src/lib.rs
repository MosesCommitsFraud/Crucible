//! What every provider of coding agents has to offer. Adapters translate a provider's own protocol into
//! [`ProviderEvent`]s; nothing outside an adapter asks which provider it talks to.

pub mod process;
pub mod scripted;

use std::path::PathBuf;

use anyhow::Result;
pub use crucible_core::{Ended, ProviderEvent};
use crucible_proto::{Account, Answer, Mode};
use tokio::sync::mpsc;

/// Where a session reports. Bounded, so a fast provider waits for the daemon.
pub type Events = mpsc::Sender<ProviderEvent>;

/// Everything a session is opened with. A thread whose settings change gets a new session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSpec {
    pub workdir: PathBuf,
    /// The provider's session to continue.
    pub native: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: Mode,
}

impl SessionSpec {
    /// Whether a session opened with `self` can go on under `wanted`. The native id is not a setting: it
    /// only appears once the session runs.
    pub fn serves(&self, wanted: &Self) -> bool {
        let settings = |spec: &Self| Self { native: None, ..spec.clone() };
        settings(self) == settings(wanted)
    }
}

pub trait Provider: Send + Sync {
    /// The account as it was last detected. Never starts a project, a hook or a login.
    fn account(&self) -> Account;

    /// Opens or continues a session. Everything it reports goes to `events`, ending with
    /// [`ProviderEvent::Exited`].
    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>>;
}

/// A running session. Calls only hand something over; what comes of it arrives as events.
pub trait Session: Send {
    fn send(&mut self, text: &str) -> Result<()>;
    /// Adds to the running turn. Only called if the account can steer.
    fn steer(&mut self, text: &str) -> Result<()>;
    /// Answers the request with the provider's id `native`.
    fn answer(&mut self, native: &str, answer: &Answer) -> Result<()>;
    fn interrupt(&mut self) -> Result<()>;
    /// Ends the session's own process and everything it started.
    fn kill(&mut self);
}
