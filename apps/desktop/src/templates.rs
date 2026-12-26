//! Team templates of the user's own: made from one of the fixed ones with other classes of model, for all
//! projects or one.

use crucible_kit::{Look, Sunk, button, icon_button};
use crucible_proto::{Call, Failure, ModelClass, ProjectId, Team, TeamTemplate, ThreadId};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, row, text};
use rune_kit::{SegmentedControl, TextInput};

use crate::app::App;
use crate::settings::{group, line};

/// The classes a worker may get, in the order of the choice.
const CLASSES: [ModelClass; 4] =
    [ModelClass::Strong, ModelClass::Medium, ModelClass::Cheap, ModelClass::Local];

pub struct Templates {
    /// What is saved, once the daemon said it.
    pub list: Option<Vec<TeamTemplate>>,
    pub name: TextEdit,
    pub base: Team,
    /// For search, light, normal and hard tasks.
    pub workers: [ModelClass; 4],
    pub advisor_elsewhere: bool,
    /// Whether the new one is for the project in front only.
    pub here: bool,
    pub failed: Option<Failure>,
}

impl Default for Templates {
    fn default() -> Self {
        Self {
            list: None,
            name: TextEdit::default(),
            base: Team::Balanced,
            workers: [ModelClass::Cheap, ModelClass::Cheap, ModelClass::Cheap, ModelClass::Medium],
            advisor_elsewhere: false,
            here: false,
            failed: None,
        }
    }
}

impl App {
    pub fn look_at_templates(&self) {
        if let Some(link) = &self.link {
            link.templates(Call::TeamTemplates);
        }
    }

    /// Saves the template as the fields say. Shown at once.
    pub fn save_template(&mut self) {
        let project = self.templates.here.then(|| self.project()).flatten();
        let Some(template) = typed(&self.templates, project) else { return };
        if let Some(list) = &mut self.templates.list {
            list.retain(|it| !(it.name == template.name && it.project == template.project));
            list.push(template.clone());
        }
        self.templates.name = TextEdit::default();
        self.templates.failed = None;
        if let Some(link) = &self.link {
            link.templates(Call::SaveTeamTemplate { template });
        }
    }

    fn remove_template(&mut self, name: &str, project: Option<ProjectId>) {
        if let Some(list) = &mut self.templates.list {
            list.retain(|it| !(it.name == name && it.project == project));
        }
        if let Some(link) = &self.link {
            link.templates(Call::RemoveTeamTemplate { name: name.to_owned(), project });
        }
    }
}

/// The template the fields describe, if they name one.
fn typed(templates: &Templates, project: Option<ProjectId>) -> Option<TeamTemplate> {
    let name = templates.name.text.trim().to_owned();
    (!name.is_empty()).then_some(TeamTemplate {
        name,
        project,
        base: templates.base,
        workers: templates.workers,
        advisor_elsewhere: templates.advisor_elsewhere,
    })
}

/// The templates a thread may work with: its project's own, and those for every project it has no own of.
pub fn usable(app: &App, thread: ThreadId) -> Vec<&TeamTemplate> {
    let project = app.state.threads.get(&thread).and_then(|it| it.project);
    let all = app.templates.list.as_deref().unwrap_or_default();
    let own: Vec<&TeamTemplate> =
        all.iter().filter(|it| it.project.is_some() && it.project == project).collect();
    let everywhere =
        all.iter().filter(|it| it.project.is_none() && !own.iter().any(|own| own.name == it.name));
    everywhere.chain(own.iter().copied()).collect()
}

fn class_name(class: ModelClass, look: &Look) -> &'static str {
    let texts = look.texts;
    match class {
        ModelClass::Strong => texts.class_strong,
        ModelClass::Medium => texts.class_medium,
        ModelClass::Cheap => texts.class_cheap,
        ModelClass::Local => texts.class_local,
    }
}

fn team_name(team: Team, look: &Look) -> &'static str {
    let texts = look.texts;
    match team {
        Team::Frugal => texts.team_frugal,
        Team::Balanced => texts.team_balanced,
        Team::Thorough => texts.team_thorough,
    }
}

pub fn page(app: &App, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let head = text(texts.team_templates_detail)
        .key("head")
        .font(font::UI)
        .color(theme.muted)
        .wrap()
        .px(16.0)
        .pb(12.0);
    let place = |project: Option<ProjectId>| match project {
        None => texts.all_projects.to_owned(),
        Some(id) => app.state.projects.get(&id).map_or_else(|| id.to_string(), |it| it.name.clone()),
    };
    let kinds = [texts.kind_search, texts.kind_light, texts.kind_normal, texts.kind_hard];
    let rows: Vec<El> = match &app.templates.list {
        None => Vec::new(),
        Some(list) if list.is_empty() => vec![line(look, texts.team_template_none, None).key("none")],
        Some(list) => list
            .iter()
            .map(|template| {
                let workers = kinds.iter().zip(template.workers);
                let workers: Vec<String> =
                    workers.map(|(kind, class)| format!("{kind}: {}", class_name(class, look))).collect();
                let detail = format!(
                    "{} · {} · {}",
                    team_name(template.base, look),
                    workers.join(", "),
                    place(template.project)
                );
                let (name, project) = (template.name.clone(), template.project);
                let remove = icon_button(look, &icons::TRASH, texts.remove)
                    .key("remove")
                    .on_press(move |app: &mut App, _: &mut Tx| app.remove_template(&name, project));
                let key = format!(
                    "{}-{}",
                    template.name,
                    template.project.map_or_else(String::new, |it| it.to_string())
                );
                line(look, &template.name, Some(&detail)).key(key).child(remove)
            })
            .collect(),
    };
    let choice =
        |key: &'static str, label: &'static str, names: &[&str], at: usize, pick: fn(&mut App, usize)| {
            SegmentedControl::new(names, Some(at))
                .key(key)
                .label(label)
                .fit()
                .look(theme.segmented())
                .on_pick(move |app: &mut App, at, _| pick(app, at))
                .build(&theme.kit)
        };
    let name = TextInput::new(&app.templates.name)
        .label(texts.team_template_name)
        .placeholder(texts.team_template_example)
        .width(Some(320.0))
        .on_edit(|app: &mut App| &mut app.templates.name)
        .on_submit(|app: &mut App, _| app.save_template())
        .build(&theme.kit)
        .sunk_line(look)
        .key("field");
    let bases = Team::ALL.map(|it| team_name(it, look));
    let base_at = Team::ALL.iter().position(|it| *it == app.templates.base).unwrap_or(1);
    let base = choice("choice", texts.team_template_base, &bases, base_at, |app, at| {
        app.templates.base = Team::ALL[at];
    });
    let classes = CLASSES.map(|it| class_name(it, look));
    let mut add = vec![
        line(look, texts.team_template_name, None).key("name").child(name),
        line(look, texts.team_template_base, Some(texts.team_template_base_detail)).key("base").child(base),
    ];
    let picks: [fn(&mut App, usize); 4] = [
        |app, at| app.templates.workers[0] = CLASSES[at],
        |app, at| app.templates.workers[1] = CLASSES[at],
        |app, at| app.templates.workers[2] = CLASSES[at],
        |app, at| app.templates.workers[3] = CLASSES[at],
    ];
    for (at, (kind, pick)) in kinds.iter().zip(picks).enumerate() {
        let now = CLASSES.iter().position(|it| *it == app.templates.workers[at]).unwrap_or(2);
        let control = choice("choice", kind, &classes, now, pick);
        add.push(line(look, kind, None).key(["search", "light", "normal", "hard"][at]).child(control));
    }
    let advisors = [texts.team_template_advisor_first, texts.team_template_advisor_elsewhere];
    let advisor = choice(
        "choice",
        texts.team_template_advisor,
        &advisors,
        usize::from(app.templates.advisor_elsewhere),
        |app, at| app.templates.advisor_elsewhere = at == 1,
    );
    add.push(line(look, texts.team_template_advisor, None).key("advisor").child(advisor));
    if let Some(project) = app.project() {
        let names = [texts.all_projects.to_owned(), place(Some(project))];
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let here = choice("choice", texts.for_which, &names, usize::from(app.templates.here), |app, at| {
            app.templates.here = at == 1;
        });
        add.push(line(look, texts.for_which, None).key("where").child(here));
    }
    let ready = typed(&app.templates, None).is_some();
    let go = button(look, texts.save, false, ready, App::save_template).key("save");
    add.push(row().key("go").w_full().px(14.0).py(10.0).child(rune::spacer()).child(go));
    if let Some(failure) = &app.templates.failed {
        let said = crate::reason::said(failure, texts);
        add.push(text(said).key("failed").font(font::SMALL).color(theme.attention).wrap().px(14.0).py(10.0));
    }
    vec![
        head,
        group(look, "templates", Some(texts.team_templates_own), rows),
        group(look, "add", Some(texts.team_template_new), add),
    ]
}
