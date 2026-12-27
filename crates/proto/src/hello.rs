//! The handshake. Each side names the range of protocol versions it speaks; both use the newest in common.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::Time;
use crate::frame::MAX_PAYLOAD;

/// The protocol version of this build.
pub const PROTOCOL: u32 = 1;
/// The oldest version this build still speaks: the one before, so either side can be updated first.
pub const OLDEST: u32 = 1;

/// Takes part in terminals.
pub const TERMINALS: &str = "terminals";
/// Wants to know when the accounts have changed.
pub const ACCOUNTS: &str = "accounts";
/// Puts together messages that are longer than a frame may be, see [`Channel::MORE`](crate::Channel::MORE).
pub const LONG: &str = "long";

/// The first message in each direction.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub protocol: u32,
    pub oldest: u32,
    /// Program and version, for logs and the update page.
    pub program: String,
    pub version: String,
    #[serde(default)]
    pub capabilities: BTreeSet<String>,
    /// The largest frame payload this side accepts.
    pub max_payload: u32,
    /// From when the file of the program is. Tells builds of the same version apart.
    #[serde(default)]
    pub built: Option<Time>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "no common protocol version: this side speaks {ours_oldest} to {ours}, the other {theirs_oldest} to {theirs}"
)]
pub struct Incompatible {
    pub ours_oldest: u32,
    pub ours: u32,
    pub theirs_oldest: u32,
    pub theirs: u32,
}

/// What both sides agreed on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreed {
    pub protocol: u32,
    pub capabilities: BTreeSet<String>,
    pub max_payload: u32,
}

impl Hello {
    pub fn new(program: &str, version: &str) -> Self {
        Self {
            protocol: PROTOCOL,
            oldest: OLDEST,
            program: program.into(),
            version: version.into(),
            capabilities: BTreeSet::from([TERMINALS.into(), ACCOUNTS.into(), LONG.into()]),
            max_payload: MAX_PAYLOAD,
            built: None,
        }
    }

    pub fn agree(&self, other: &Self) -> Result<Agreed, Incompatible> {
        let protocol = self.protocol.min(other.protocol);
        if protocol < self.oldest.max(other.oldest) {
            return Err(Incompatible {
                ours_oldest: self.oldest,
                ours: self.protocol,
                theirs_oldest: other.oldest,
                theirs: other.protocol,
            });
        }
        Ok(Agreed {
            protocol,
            capabilities: self.capabilities.intersection(&other.capabilities).cloned().collect(),
            max_payload: self.max_payload.min(other.max_payload),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speaks(oldest: u32, protocol: u32) -> Hello {
        Hello { oldest, protocol, ..Hello::new("test", "0") }
    }

    #[test]
    fn neighbouring_versions_work_together_in_both_directions() {
        assert_eq!(speaks(4, 5).agree(&speaks(3, 4)).unwrap().protocol, 4);
        assert_eq!(speaks(3, 4).agree(&speaks(4, 5)).unwrap().protocol, 4);
        assert!(speaks(4, 5).agree(&speaks(2, 3)).is_err());
        assert!(speaks(2, 3).agree(&speaks(4, 5)).is_err());
    }

    #[test]
    fn limits_and_capabilities_are_what_both_sides_have() {
        let mut ours = Hello { max_payload: 10, ..speaks(1, 1) };
        ours.capabilities = ["a".into(), "b".into()].into();
        let theirs = Hello { max_payload: 20, capabilities: ["b".into()].into(), ..speaks(1, 1) };
        let agreed = ours.agree(&theirs).unwrap();
        assert_eq!(agreed.max_payload, 10);
        assert_eq!(agreed.capabilities, ["b".to_owned()].into());
    }

    #[test]
    fn fields_of_newer_versions_are_ignored() {
        let json = r#"{"protocol":1,"oldest":1,"program":"p","version":"9","max_payload":1,"later":true}"#;
        assert!(serde_json::from_str::<Hello>(json).unwrap().capabilities.is_empty());
    }
}
