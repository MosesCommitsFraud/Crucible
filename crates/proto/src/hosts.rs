//! The servers repositories are on: what speaks with each on the computer, and who is signed in there.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostKind {
    Github,
    Gitlab,
    /// And Gitea.
    Forgejo,
    Bitbucket,
    Azure,
}

impl HostKind {
    pub const ALL: [Self; 5] = [Self::Github, Self::Gitlab, Self::Forgejo, Self::Bitbucket, Self::Azure];

    pub fn name(self) -> &'static str {
        match self {
            Self::Github => "GitHub",
            Self::Gitlab => "GitLab",
            Self::Forgejo => "Forgejo / Gitea",
            Self::Bitbucket => "Bitbucket",
            Self::Azure => "Azure DevOps",
        }
    }
}

/// What the user chose about one server.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostChoice {
    /// It is not asked at all.
    pub off: bool,
    /// The sign-in that is used there. Without one it is the one its program uses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// The sign-in for all that belongs to somebody there, by the name in small letters.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub owners: BTreeMap<String, String>,
    /// The sign-in for one repository, by its `owner/name` in small letters.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub repositories: BTreeMap<String, String>,
}

impl HostChoice {
    /// Who was chosen for `owner/name`, the most exact first. One that is signed out by now gives way to the next.
    pub fn accounts_for(&self, path: &str) -> impl Iterator<Item = &str> {
        let path = path.to_lowercase();
        let owner = self.owners.get(path.split('/').next().unwrap_or_default());
        [self.repositories.get(&path), owner, self.account.as_ref()].into_iter().flatten().map(String::as_str)
    }
}

/// What was found out about servers of one kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSeen {
    pub kind: HostKind,
    /// The program that speaks with it, such as `gh`. Empty if none is needed.
    #[serde(default)]
    pub program: String,
    /// What the program says about itself. `None` if it is not installed or does not answer.
    #[serde(default)]
    pub version: Option<String>,
    pub sign: HostSign,
    /// Everyone who is signed in, as far as the program tells.
    #[serde(default)]
    pub accounts: Vec<HostAccount>,
}

impl HostSeen {
    pub fn there(&self) -> bool {
        self.version.is_some() || self.program.is_empty()
    }

    /// Whether anything can be done there.
    pub fn ready(&self) -> bool {
        self.there() && matches!(self.sign, HostSign::In { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum HostSign {
    In {
        /// Empty if it is not known.
        #[serde(default)]
        account: String,
        #[serde(default)]
        host: String,
    },
    Out,
    /// Somebody is signed in, but the user turned every server off.
    Off,
    /// It could not be asked.
    Unknown {
        #[serde(default)]
        said: String,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HostAccount {
    pub host: String,
    pub name: String,
    pub works: bool,
    /// The one the program uses by itself.
    pub active: bool,
    /// Why it does not work.
    pub said: String,
    /// The variable of the system it comes from, which goes before every choice.
    pub variable: String,
}

/// The account that is used on the server.
pub fn account_on<'a>(
    host: &str,
    accounts: &'a [HostAccount],
    choices: &BTreeMap<String, HostChoice>,
) -> Option<&'a HostAccount> {
    let choice = choices.get(host);
    if choice.is_some_and(|it| it.off) {
        return None;
    }
    let usable = || accounts.iter().filter(|it| it.host == host && it.works);
    let chosen = choice.and_then(|it| it.account.as_deref());
    let chosen = chosen.and_then(|name| usable().find(|it| it.name == name));
    let forced = usable().find(|it| !it.variable.is_empty());
    forced.or(chosen).or_else(|| usable().find(|it| it.active)).or_else(|| usable().next())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_is_the_one_from_the_system_or_the_chosen_or_the_active_one() {
        let account = |name: &str, active: bool, variable: &str| HostAccount {
            host: "github.com".into(),
            name: name.into(),
            works: name != "gone",
            active,
            variable: variable.into(),
            ..HostAccount::default()
        };
        let mut all = vec![account("anna", false, ""), account("ben", true, ""), account("gone", false, "")];
        let mut choices = BTreeMap::new();
        let who = |all: &[HostAccount], choices: &BTreeMap<_, _>| {
            account_on("github.com", all, choices).map(|it| it.name.clone())
        };
        assert_eq!(who(&all, &choices).as_deref(), Some("ben"));
        for (chosen, used) in [("anna", "anna"), ("gone", "ben"), ("nobody", "ben")] {
            let choice = HostChoice { account: Some(chosen.into()), ..HostChoice::default() };
            choices.insert("github.com".to_owned(), choice);
            assert_eq!(who(&all, &choices).as_deref(), Some(used), "{chosen}");
        }
        all.push(account("robot", false, "GH_TOKEN"));
        choices.insert(
            "github.com".into(),
            HostChoice { account: Some("anna".into()), ..HostChoice::default() },
        );
        assert_eq!(who(&all, &choices).as_deref(), Some("robot"));
        choices.insert("github.com".into(), HostChoice { off: true, ..HostChoice::default() });
        assert_eq!(who(&all, &choices), None);
    }

    #[test]
    fn the_most_exact_choice_goes_first() {
        let rule = |name: &str, who: &str| BTreeMap::from([(name.to_owned(), who.to_owned())]);
        let choice = HostChoice {
            account: Some("anna".into()),
            owners: rule("harbor", "anna-w"),
            repositories: rule("harbor/site", "robot"),
            ..HostChoice::default()
        };
        let who = |path| choice.accounts_for(path).collect::<Vec<_>>();
        assert_eq!(who("Harbor/Site"), ["robot", "anna-w", "anna"]);
        assert_eq!(who("harbor/app"), ["anna-w", "anna"]);
        assert_eq!(who("harbors/site"), ["anna"]);
        assert!(HostChoice::default().accounts_for("harbor/site").next().is_none());
        let read: HostChoice = serde_json::from_str(r#"{"off":true}"#).unwrap();
        assert!(read.off && read.owners.is_empty());
    }
}
