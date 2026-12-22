//! What caused the use, and what the page calls it.

use std::path::Path;

use crucible_kit::{Look, Texts};
use crucible_proto::{Account, ProjectId, ThreadId};
use crucible_theme::{icons, size};
use rune::{El, el, icon, row};

use super::Cause;
use super::sums::{Place, Used};
use crate::app::App;
use crate::emblem::{self, emblem};
use crate::picker;

/// A cause of use as the page names it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum By {
    /// The kind of agent and the model, by the same name in and outside Crucible.
    Model(String, String),
    /// How hard the model was asked to think, whichever it was.
    Effort(Option<String>),
    Project(Option<ProjectId>),
    /// Where somebody worked without a project.
    Folder(String),
    Thread(ThreadId),
    /// Its thread is deleted, so nobody knows more about it.
    Gone,
    /// It ran without Crucible, and nobody knows more about it.
    Elsewhere,
}

/// The efforts the agents know, from the least. Another one has a name but no place among them.
const EFFORTS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// What something was used for, told apart by `cause`.
pub fn of(app: &App, used: &Used, cause: Cause, texts: &Texts) -> By {
    let provider = used.provider().to_owned();
    let turn = match used.place {
        Place::Here(turn) => turn,
        Place::Elsewhere(it) => {
            return match cause {
                Cause::Model | Cause::Time => {
                    By::Model(provider, model_name(used.account, Some(&it.model), texts))
                }
                Cause::Effort if it.effort.is_some() => By::Effort(it.effort.clone()),
                Cause::Project => match &it.folder {
                    Some(folder) => project_at(app, folder)
                        .map_or_else(|| By::Folder(folder.clone()), |it| By::Project(Some(it))),
                    None => By::Elsewhere,
                },
                Cause::Effort | Cause::Thread => By::Elsewhere,
            };
        }
    };
    let thread = app.state.threads.get(&turn.thread);
    match (cause, thread) {
        // A turn from before its model and effort were kept counts towards what its thread has now.
        (Cause::Model | Cause::Time, _) => {
            let now = || thread.and_then(|it| it.model.as_ref());
            let model = turn.using.as_ref().map_or_else(now, |it| it.model.as_ref());
            By::Model(provider, model_name(used.account, model.map(String::as_str), texts))
        }
        (_, None) => By::Gone,
        (Cause::Effort, Some(thread)) => {
            By::Effort(turn.using.as_ref().map_or(&thread.effort, |it| &it.effort).clone())
        }
        (Cause::Project, Some(thread)) => By::Project(thread.project),
        (Cause::Thread, Some(thread)) => By::Thread(thread.id),
    }
}

/// The project somebody worked in, the innermost if there are several.
fn project_at(app: &App, folder: &str) -> Option<ProjectId> {
    let around = app.state.projects.values().filter(|it| Path::new(folder).starts_with(&it.root));
    around.max_by_key(|it| it.root.len()).map(|it| it.id)
}

/// The name of a model in the prices of its maker. Claude Code calls the same one `opus`, `claude-opus-5-5[1m]` and
/// `claude-opus-5-5-20261001`.
pub fn model_name(account: Option<&Account>, model: Option<&str>, texts: &Texts) -> String {
    let Some(model) = model else { return texts.usual_model.to_owned() };
    let base = model.split('[').next().unwrap_or(model);
    if let Some((name, date)) = base.rsplit_once('-')
        && base.starts_with("claude-")
        && date.len() == 8
        && date.bytes().all(|it| it.is_ascii_digit())
    {
        return name.to_owned();
    }
    let claude = account.is_some_and(|it| it.provider == "claude");
    let known = account.and_then(|it| it.models.iter().find(|it| it.id == model || it.id == base));
    // The list of the agent says which one a short name stands for, such as "Opus 5.5".
    let version = |name: &str| {
        let (family, version) = name.split_once(' ')?;
        let version = version.split(' ').next()?;
        let numbers = version.split('.').all(|it| !it.is_empty() && it.bytes().all(|it| it.is_ascii_digit()));
        numbers.then(|| format!("claude-{}-{}", family.to_lowercase(), version.replace('.', "-")))
    };
    match known {
        Some(it) if claude && !base.starts_with("claude-") => version(&it.name).unwrap_or(base.to_owned()),
        _ => base.to_owned(),
    }
}

/// The sign and the name of a cause.
pub fn named(app: &App, by: &By, look: &Look, side: f32) -> (El, String) {
    let texts = look.texts;
    let none = || el().key("none").size(side, side);
    let project = |id: Option<ProjectId>| id.and_then(|it| app.state.projects.get(&it));
    match by {
        By::Model(provider, name) => (emblem::agent(provider, look, side), name.clone()),
        By::Effort(effort) => {
            let level = EFFORTS.iter().position(|it| Some(*it) == effort.as_deref()).map_or(0, |it| it + 1);
            let sign = row().key("effort").w(side).child(picker::strength(
                level,
                EFFORTS.len(),
                look.theme.t.foreground,
            ));
            (sign, picker::effort_name(effort.as_deref(), texts))
        }
        By::Project(id) => match project(*id) {
            Some(project) => (emblem(app, project, look, side), project.name.clone()),
            None => (none(), texts.without_project.to_owned()),
        },
        By::Thread(id) => {
            let thread = app.state.threads.get(id);
            let title = thread.map(|it| it.title.as_str()).filter(|it| !it.is_empty());
            let picture = match project(thread.and_then(|it| it.project)) {
                Some(project) => emblem(app, project, look, side),
                None => none(),
            };
            (picture, title.unwrap_or(texts.new_thread).to_owned())
        }
        By::Folder(folder) => {
            let name = folder.rsplit(['/', '\\']).find(|it| !it.is_empty()).unwrap_or(folder);
            let sign = icon(&icons::FOLDER, side).color(look.theme.t.muted_foreground).a11y_hidden();
            (row().key("folder").size(side, side).center().child(sign), name.to_owned())
        }
        By::Gone => (none(), texts.deleted_threads.to_owned()),
        By::Elsewhere => (none(), texts.elsewhere.to_owned()),
    }
}

/// How big the pictures before the names are.
pub const SIDE: f32 = size::ICON - 2.0;

#[cfg(test)]
mod tests {
    use crucible_kit::ENGLISH;
    use crucible_proto::Model;

    use super::*;

    #[test]
    fn models_have_the_same_name_wherever_they_ran() {
        let model = |id: &str, name: &str| Model::new(id, name);
        let models = vec![model("opus", "Opus 5.5"), model("opusplan", "Opus Plan")];
        let account = Account { provider: "claude".into(), models, ..Account::default() };
        let name = |it: &str| model_name(Some(&account), Some(it), &ENGLISH);
        assert_eq!(name("claude-opus-5-5-20261001"), "claude-opus-5-5");
        assert_eq!(name("claude-opus-5-5[1m]"), "claude-opus-5-5");
        assert_eq!(name("opus"), "claude-opus-5-5");
        assert_eq!(name("opusplan"), "opusplan");
        assert_eq!(model_name(None, Some("gpt-6.2-sol"), &ENGLISH), "gpt-6.2-sol");
        assert_eq!(model_name(None, None, &ENGLISH), ENGLISH.usual_model);
    }
}
