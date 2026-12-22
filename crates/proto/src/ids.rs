//! Identifiers. They stay unique across machines, and sort by the time they were made.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident)*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(Uuid);

        impl $name {
            #[allow(clippy::new_without_default, reason = "every call makes a different value")]
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }

            /// When it was made, in milliseconds since 1970. Other ids than its own know nothing of that.
            pub fn made(&self) -> Option<u64> {
                let (seconds, nanos) = self.0.get_timestamp()?.to_unix();
                Some(seconds * 1000 + u64::from(nanos) / 1_000_000)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl std::str::FromStr for $name {
            type Err = uuid::Error;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                text.parse().map(Self)
            }
        }
    )*};
}

ids! {
    /// Chosen by the client before sending. The same command sent twice gets the same receipt.
    CommandId
    ProjectId
    ThreadId
    TurnId
    ItemId
    TerminalId
    /// A permission or question waiting for the user.
    RequestId
    /// One move of a thread to another computer. Both sides keep it, so they can be matched up afterwards.
    HandoverId
    /// A profile of the browser the user made.
    ProfileId
}
