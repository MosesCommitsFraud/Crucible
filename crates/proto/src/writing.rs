//! How the daemon has short texts written: titles of threads, names of branches, messages of commits, and titles and
//! descriptions of pull requests.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::defaults::Chosen;
use crate::generators::Generator;
use crate::ids::ProjectId;

/// What commits and pull requests follow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Conventional Commits.
    Conventional,
    /// What the user wants, in their words.
    Own,
    /// What the project did so far.
    #[default]
    #[serde(other)]
    Project,
}

/// How the branch of a new worktree is named.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Naming {
    /// Before the name comes what kind of work it is, such as `feat/` or `fix/`.
    Kind,
    /// As the user wants it, in their words.
    Own,
    /// Before the name always comes the same.
    #[default]
    #[serde(other)]
    Prefix,
}

/// What a project does differently. What is left open is as it is for all projects.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnWriting {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writer: Option<Chosen>,
    /// `Some(None)` takes the model for everything else, even if all other projects have another one.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub forge_writer: Option<Option<Chosen>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub titles: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<Style>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_words: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub templates: Option<bool>,
    /// The same as for `forge_writer`.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "given")]
    pub guide_writer: Option<Option<Chosen>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide_words: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub naming: Option<Naming>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub naming_words: Option<String>,
}

/// Nothing at all is something else than a `null`.
fn given<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Option<Chosen>>, D::Error> {
    Option::deserialize(from).map(Some)
}

/// What the user chose for them. Kept by the daemon, so that it holds for every window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Writing {
    /// `None` leaves it to the daemon, which takes a cheap one. Of what it is told, only the effort counts.
    pub writer: Option<Chosen>,
    /// Another one for commits, pull requests and branches.
    pub forge_writer: Option<Chosen>,
    /// What the user wants of titles of threads.
    pub titles: String,
    pub style: Style,
    /// What the user wants of commits and pull requests, for [`Style::Own`].
    pub style_words: String,
    /// The description of a pull request follows the project's template.
    pub templates: bool,
    pub naming: Naming,
    /// For [`Naming::Prefix`], with or without a slash at its end.
    pub prefix: String,
    /// For [`Naming::Own`].
    pub naming_words: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<ProjectId, OwnWriting>,
    /// An agent may write guides through pull requests.
    pub guides: bool,
    /// Another one for those.
    pub guide_writer: Option<Chosen>,
    /// What the user wants of them.
    pub guide_words: String,
}

impl Default for Writing {
    fn default() -> Self {
        Self {
            writer: None,
            forge_writer: None,
            titles: String::new(),
            style: Style::default(),
            style_words: String::new(),
            templates: true,
            naming: Naming::default(),
            prefix: "crucible".into(),
            naming_words: String::new(),
            projects: BTreeMap::new(),
            guides: false,
            guide_writer: None,
            guide_words: String::new(),
        }
    }
}

impl Writing {
    /// How it is for a project.
    pub fn of(&self, project: Option<ProjectId>) -> Self {
        let mut all = self.clone();
        if let Some(own) = project.and_then(|it| self.projects.get(&it)).cloned() {
            all.writer = own.writer.or(all.writer);
            all.forge_writer = own.forge_writer.unwrap_or(all.forge_writer);
            all.titles = own.titles.unwrap_or(all.titles);
            all.style = own.style.unwrap_or(all.style);
            all.style_words = own.style_words.unwrap_or(all.style_words);
            all.templates = own.templates.unwrap_or(all.templates);
            all.guide_writer = own.guide_writer.unwrap_or(all.guide_writer);
            all.guide_words = own.guide_words.unwrap_or(all.guide_words);
            all.naming = own.naming.unwrap_or(all.naming);
            all.prefix = own.prefix.unwrap_or(all.prefix);
            all.naming_words = own.naming_words.unwrap_or(all.naming_words);
        }
        all
    }
}

/// What was chosen, and what comes of it at the moment.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritingNow {
    pub writing: Writing,
    /// The model that writes now, if there is one that can.
    #[serde(default)]
    pub writer: Option<Chosen>,
    /// The same for commits, pull requests and branches.
    #[serde(default)]
    pub forge_writer: Option<Chosen>,
    /// The services that can write beside the accounts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generators: Vec<Generator>,
    /// The same for guides.
    #[serde(default)]
    pub guide_writer: Option<Chosen>,
    /// The same three for the projects that say something themselves.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub projects: BTreeMap<ProjectId, Writers>,
}

/// The models that write now.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Writers {
    pub writer: Option<Chosen>,
    pub forge_writer: Option<Chosen>,
    pub guide_writer: Option<Chosen>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_names_branches_as_it_says_and_else_like_all() {
        let project = ProjectId::new();
        let mut all = Writing { naming_words: "short".into(), ..Writing::default() };
        let own = OwnWriting { prefix: Some(String::new()), ..OwnWriting::default() };
        all.projects.insert(project, own);
        let here = all.of(Some(project));
        assert_eq!((here.naming, &here.prefix[..], &here.naming_words[..]), (Naming::Prefix, "", "short"));
        assert_eq!(all.of(Some(ProjectId::new())).prefix, "crucible");
        // It takes the model for everything else, while the others have another one.
        let chosen = |model: &str| Chosen {
            account: "one".into(),
            model: model.into(),
            effort: None,
            extras: Default::default(),
        };
        all.forge_writer = Some(chosen("large"));
        assert_eq!(all.of(Some(project)).forge_writer, all.forge_writer);
        let own =
            OwnWriting { forge_writer: Some(None), writer: Some(chosen("small")), ..OwnWriting::default() };
        all.projects.insert(project, own);
        let here = all.of(Some(project));
        assert_eq!((here.forge_writer, here.writer), (None, Some(chosen("small"))));
        let written = serde_json::to_string(&all).unwrap();
        assert_eq!(serde_json::from_str::<Writing>(&written).unwrap(), all);
    }

    #[test]
    fn choices_of_another_version_are_read_as_far_as_they_are_known() {
        let json = serde_json::json!({ "style": "haiku", "naming": "own", "naming_words": "x", "new": 1 });
        let writing: Writing = serde_json::from_value(json).unwrap();
        let expected = Writing { naming: Naming::Own, naming_words: "x".into(), ..Writing::default() };
        assert_eq!(writing, expected);
        let written = serde_json::to_value(Writing::default()).unwrap();
        assert_eq!((&written["style"], &written["naming"]), (&"project".into(), &"prefix".into()));
        assert_eq!(serde_json::from_value::<Writing>(written).unwrap(), Writing::default());
    }
}
