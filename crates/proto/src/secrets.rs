//! Secrets that stay in a password manager. Settings only name where one lies.

use serde::{Deserialize, Serialize};

const LONGEST_NAME: usize = 64;
const LONGEST_ACCOUNT: usize = 253;
const LONGEST_PATH: usize = 1024;

/// An account of 1Password that settings may read from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretStore {
    /// Empty for a new one, which gets one from its name.
    pub id: String,
    pub name: String,
    /// As `op account list` names it.
    pub account: String,
}

/// Where a secret lies.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SecretReference {
    /// The id of the [`SecretStore`].
    pub store: String,
    /// Such as `op://vault/item/field`.
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecretStoreChange {
    /// Takes the place of the one with the same id.
    Keep(SecretStore),
    /// What was read from it is not set any more.
    Remove(String),
}

impl SecretStore {
    /// The id a new one of this name gets. The same name finds what pointed at it before.
    pub fn id_for(name: &str) -> Option<String> {
        let mut id = String::new();
        for letter in name.to_lowercase().chars() {
            if letter.is_ascii_alphanumeric() {
                id.push(letter);
            } else if !id.is_empty() && !id.ends_with('-') {
                id.push('-');
            }
        }
        id.truncate(LONGEST_NAME);
        let id = id.trim_end_matches('-');
        (!id.is_empty()).then(|| id.to_owned())
    }

    pub fn has_name(&self) -> bool {
        !self.name.trim().is_empty() && self.name.chars().count() <= LONGEST_NAME
    }

    /// Whether the program can be asked for it. It becomes an argument.
    pub fn has_account(&self) -> bool {
        let fine = |it: char| it.is_ascii_alphanumeric() || "._-".contains(it);
        self.account.len() <= LONGEST_ACCOUNT
            && self.account.starts_with(|it: char| it.is_ascii_alphanumeric())
            && self.account.chars().all(fine)
    }
}

impl SecretReference {
    /// Whether it is written as 1Password wants it: `op://vault/item/field`, with a section before the field or not.
    /// Names with other letters have to be written as ids there.
    pub fn is_fine(&self) -> bool {
        let Some(rest) = self.path.strip_prefix("op://").filter(|_| self.path.len() <= LONGEST_PATH) else {
            return false;
        };
        let (names, more) = rest.split_once('?').map_or((rest, None), |(names, more)| (names, Some(more)));
        let part = |it: char| it.is_ascii_alphanumeric() || "._-".contains(it);
        let named = |it: &str| {
            it.starts_with(part) && it.ends_with(part) && it.chars().all(|it| part(it) || it == ' ')
        };
        let asked = more.is_none_or(|it| {
            it.split_once('=').is_some_and(|(key, value)| {
                let key = !key.is_empty() && key.bytes().all(|it| it.is_ascii_lowercase() || it == b'-');
                let fine = |it: u8| it.is_ascii_alphanumeric() || it == b'_' || it == b'-';
                key && !value.is_empty() && value.bytes().all(fine)
            })
        });
        let names: Vec<&str> = names.split('/').collect();
        asked && (3..=4).contains(&names.len()) && names.into_iter().all(named)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_written_as_the_password_manager_wants_it() {
        let fine = |path: &str| SecretReference { store: "a".into(), path: path.into() }.is_fine();
        for path in ["op://Private/My key/credential", "op://a/b/c/d", "op://a/b/one-time?attribute=otp"] {
            assert!(fine(path), "{path}");
        }
        for path in [
            "",
            "op://a/b",
            "op://a/b/c/d/e",
            "a/b/c",
            "op://a//c",
            "op://a/b /c",
            "op://a/{{b}}/c",
            "op://a/b/c\n",
        ] {
            assert!(!fine(path), "{path}");
        }
    }

    #[test]
    fn an_account_gets_its_id_from_its_name_and_never_becomes_an_option() {
        assert_eq!(SecretStore::id_for(" 1Password (Work) ").as_deref(), Some("1password-work"));
        assert_eq!(SecretStore::id_for("?!"), None);
        let fine = |it: &str| SecretStore { account: it.into(), ..SecretStore::default() }.has_account();
        assert!(fine("my.1password.com") && fine("ABC123"));
        assert!(!fine("") && !fine("--help") && !fine("a b") && !fine("https://my.1password.com"));
    }
}
