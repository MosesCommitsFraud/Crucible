//! What caused the use, and what the page calls it.

use std::path::Path;

use crucible_kit::{Look, Texts};
use crucible_proto::{Account, ProjectId, ThreadId, priced_name};
use crucible_theme::{icons, size};
use rune::{El, el, icon, row};

use super::Cause;
use super::sums::{Place, Used};
use crate::app::App;
use crate::emblem::{self, emblem};
use crate::others::Thing;
use crate::picker;
use crate::start::groups::same;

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
                    Some(folder) => project_at(app, used.home, folder)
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
            let own = || turn.using.as_ref().map_or_else(now, |it| it.model.as_ref());
            let model = turn.counts_as.as_ref().or_else(own);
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

/// The project somebody worked in on a computer, the innermost if there are several.
fn project_at(app: &App, home: Option<&str>, folder: &str) -> Option<ProjectId> {
    let there = app.state.projects.values().filter(|it| app.machine_of(Thing::Project(it.id)) == home);
    let inside = |root: &str| Path::new(folder).ancestors().any(|it| same(&it.to_string_lossy(), root));
    let around = there.filter(|it| inside(&it.root));
    around.max_by_key(|it| it.root.len()).map(|it| it.id)
}

/// The name of a model in the prices of its maker.
pub fn model_name(account: Option<&Account>, model: Option<&str>, texts: &Texts) -> String {
    match model {
        Some(model) => priced_name(account, model).into_owned(),
        None => texts.usual_model.to_owned(),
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
            let step = EFFORTS.iter().position(|it| Some(*it) == effort.as_deref()).map(|it| it + 1);
            let step = step.map(|it| (it, EFFORTS.len()));
            let sign = row().key("effort").child(picker::gauge(step, side, look.theme.t.foreground));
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
    use crate::others::Thing;

    #[test]
    fn a_folder_belongs_to_the_project_on_its_own_computer() {
        let mut app = App::new();
        let (here, there) = crate::demo::joined::joined(&mut app);
        for project in [here, there] {
            app.state.projects.get_mut(&project).unwrap().root = "/code/app".into();
        }
        let server = app.machine_of(Thing::Project(there)).unwrap().to_owned();
        assert_eq!(project_at(&app, None, "/code/app/src"), Some(here));
        assert_eq!(project_at(&app, Some(&server), "/code/app/src"), Some(there));
        // On Windows the same folder may be written in small letters.
        let other = project_at(&app, None, "/Code/App/src").is_some();
        assert_eq!(other, cfg!(windows));
        assert_eq!(project_at(&app, None, "/code/apples"), None);
    }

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
