//! What a tab is told apart by: the path of a file or the id of a page.

use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Deserializer, Serialize};

/// The same text is the same one everywhere, so tabs can be copied and compared like numbers. They are kept until the
/// window closes, and there are only as many as the user opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Name(&'static str);

static KNOWN: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);

impl Name {
    pub fn of(text: &str) -> Self {
        let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let known = known.get_or_insert_default();
        if let Some(it) = known.get(text) {
            return Self(it);
        }
        let kept: &'static str = String::leak(text.to_owned());
        known.insert(kept);
        Self(kept)
    }

    pub fn text(self) -> &'static str {
        self.0
    }

    /// The folder that is shown instead of a file. Its path ends with a slash.
    pub fn folder(self) -> Option<&'static str> {
        self.0.strip_suffix('/')
    }
}

impl<'de> Deserialize<'de> for Name {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        String::deserialize(from).map(|it| Self::of(&it))
    }
}

#[cfg(test)]
mod tests {
    use super::Name;

    #[test]
    fn a_name_comes_back_as_the_same_one() {
        let name = Name::of("src/main.rs");
        let read: Name = serde_json::from_str(&serde_json::to_string(&name).unwrap()).unwrap();
        assert!(read == name && std::ptr::eq(read.text(), name.text()));
        assert_eq!((name.folder(), Name::of("src/").folder()), (None, Some("src")));
    }
}
