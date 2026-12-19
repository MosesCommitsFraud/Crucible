//! What a provider's session reports, in the same terms for every provider.

use crucible_proto::{ItemId, ItemKind, RequestId, RequestKind, Usage};

#[derive(Clone, Debug, PartialEq)]
pub enum ProviderEvent {
    /// The session has an id it can be resumed with.
    Session {
        native: String,
    },
    /// The provider took the message and works on it.
    Working,
    /// An item is new or changed. The adapter keeps the id for as long as it updates the item.
    Item {
        id: ItemId,
        kind: ItemKind,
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
    TurnEnded {
        how: Ended,
        usage: Option<Usage>,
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
