//! What a provider's session reports, in the same terms for every provider.

use crucible_proto::{
    Background, Blob, Context, Goal, ItemId, ItemKind, RequestId, RequestKind, Server, Share, Skill, TurnId,
    Usage,
};

#[derive(Clone, Debug, PartialEq)]
pub enum ProviderEvent {
    /// The session has an id it can be resumed with.
    Session {
        native: String,
    },
    /// The provider took the message and works on it.
    Working,
    /// It has read the first message into the turn that it had not read yet.
    Read,
    /// An item is new or changed. The adapter keeps the id for as long as it updates the item.
    Item {
        id: ItemId,
        kind: ItemKind,
    },
    /// The images that this tool call gives back. They come before the item that says so, and the daemon keeps them as
    /// files and names those there.
    Pictures {
        call: String,
        all: Vec<Blob>,
    },
    Append {
        id: ItemId,
        text: String,
    },
    RequestOpened {
        id: RequestId,
        native: String,
        kind: RequestKind,
    },
    /// The provider withdrew a request.
    RequestClosed {
        id: RequestId,
    },
    /// How full the model's memory of the conversation is by now.
    Context(Context),
    /// What of that does not come from the conversation.
    Setup(Vec<Share>),
    /// The session can go on from here later, by this name of the provider.
    Reached {
        at: String,
    },
    TurnEnded {
        how: Ended,
        usage: Option<Usage>,
    },
    /// The agent goes on without a message, for instance after a command in the background. The adapter names the
    /// turn, so that its end never ends one that the user began meanwhile.
    OwnTurn {
        turn: TurnId,
    },
    OwnTurnEnded {
        turn: TurnId,
        how: Ended,
        usage: Option<Usage>,
    },
    /// Everything that goes on in the background now.
    Background(Vec<Background>),
    /// What it works toward now, if anything.
    Goal(Option<Goal>),
    /// All skills that can be used in the session. The daemon keeps them, they change no thread.
    Skills(Vec<Skill>),
    /// The whole list of its MCP servers.
    Servers(Vec<Server>),
    /// The whole list of its plugins.
    Plugins(Vec<crucible_proto::Plugin>),
    /// The provider cannot go on with the session it was asked for, and nothing happened yet. It ends with this.
    Lost {
        error: Option<String>,
    },
    /// The session's process is gone.
    Exited {
        error: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    Finished,
    Stopped,
    Failed(String),
}
