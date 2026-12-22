//! Something secret that an agent asks the user for. It never learns the value, only the file its commands can read.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// So many values can be asked for at once.
pub const MOST_FIELDS: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretWish {
    pub label: String,
    /// What it is for, and where to get it.
    #[serde(default)]
    pub reason: String,
    /// The page where the user finds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Without any it is about a single value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<SecretField>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecretField {
    /// What the agent knows it by. Empty for the single value of a wish without fields.
    pub name: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Whether it is shown while it is typed, such as an address.
    #[serde(default)]
    pub plain: bool,
    #[serde(default)]
    pub optional: bool,
}

impl SecretWish {
    /// What there is to fill in.
    pub fn inputs(&self) -> Vec<SecretField> {
        if !self.fields.is_empty() {
            return self.fields.clone();
        }
        let (label, placeholder) = (self.label.clone(), self.placeholder.clone());
        vec![SecretField { label, placeholder, ..SecretField::default() }]
    }

    /// Whether the values answer it, by the names of the fields.
    pub fn takes(&self, values: &BTreeMap<String, String>) -> bool {
        let inputs = self.inputs();
        let given = |name: &str| values.get(name).is_some_and(|it| !it.trim().is_empty());
        !values.is_empty()
            && values.keys().all(|name| given(name) && inputs.iter().any(|it| it.name == *name))
            && inputs.iter().all(|it| it.optional || given(&it.name))
    }
}

/// How a wish ended, as the conversation keeps it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecretEnd {
    Saved,
    Declined,
    /// Nobody answered in time.
    Ended,
}

impl SecretEnd {
    const ALL: [Self; 3] = [Self::Saved, Self::Declined, Self::Ended];

    fn said(self) -> &'static str {
        match self {
            Self::Saved => " was saved for the agent's commands",
            Self::Declined => " was declined",
            Self::Ended => " was not answered",
        }
    }
}

const SECRET: &str = "The secret ";

/// What the notice says once a wish has ended.
pub fn secret_ended(label: &str, how: SecretEnd) -> String {
    format!("{SECRET}{label}{}", how.said())
}

/// The label and the end that such a notice is about.
pub fn ended_secret(notice: &str) -> Option<(&str, SecretEnd)> {
    let rest = notice.strip_prefix(SECRET)?;
    SecretEnd::ALL.into_iter().find_map(|how| Some((rest.strip_suffix(how.said())?, how)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_asked_for_answers_a_wish() {
        let values = |all: &[(&str, &str)]| {
            all.iter().map(|it| (it.0.to_owned(), it.1.to_owned())).collect::<BTreeMap<_, _>>()
        };
        let one = SecretWish { label: "Token".into(), ..SecretWish::default() };
        assert!(one.takes(&values(&[("", "t")])));
        assert!(!one.takes(&values(&[("", " ")])) && !one.takes(&values(&[])));
        assert!(!one.takes(&values(&[("", "t"), ("other", "t")])));
        let field = |name: &str, optional| SecretField { name: name.into(), optional, ..Default::default() };
        let two = SecretWish { fields: vec![field("user", false), field("code", true)], ..one };
        assert!(two.takes(&values(&[("user", "u")])) && two.takes(&values(&[("user", "u"), ("code", "c")])));
        assert!(!two.takes(&values(&[("code", "c")])) && !two.takes(&values(&[("", "u")])));
    }

    #[test]
    fn a_notice_says_how_it_ended() {
        for how in SecretEnd::ALL {
            assert_eq!(
                ended_secret(&secret_ended("A was declined key", how)),
                Some(("A was declined key", how))
            );
        }
        assert_eq!(ended_secret("The secret is out"), None);
    }
}
