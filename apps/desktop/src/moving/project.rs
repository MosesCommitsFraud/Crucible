//! Moving a thread to another project, or to none. How it is asked for follows DevBench, see THIRD_PARTY_NOTICES.md.

use crucible_kit::{Button, Kind, Look};
use crucible_proto::{Command, Failure, Project, ProjectId, Reason, ThreadId};
use crucible_theme::{font, size};
use rune::{Color, Cursor, El, FocusGroupAxis, Shadow, col, el, row, text};

use crate::app::App;
use crate::others::Thing;
use crate::reason;
use crate::sheet::Sheet;
use crate::toasts::Tone;

const WIDTH: f32 = 512.0;
const RADIO: f32 = 16.0;

/// A project, or none.
type Place = Option<ProjectId>;

pub struct Relocating {
    thread: ThreadId,
    chosen: Option<Place>,
    /// It is about going on without a project, and nothing else can be chosen.
    leaves: bool,
    /// The daemon has been asked.
    waits: bool,
    problem: Option<Failure>,
}

impl Relocating {
    #[cfg(test)]
    pub fn goes_to(&self, thread: ThreadId, project: ProjectId) -> bool {
        self.thread == thread && self.chosen == Some(Some(project))
    }
}

impl App {
    /// Whether it may change its project, while it works or not.
    pub fn can_relocate(&self, thread: ThreadId) -> bool {
        let Some(it) = self.state.threads.get(&thread) else { return false };
        let here = it.gone.is_none() && it.came.as_ref().is_none_or(|it| it.open);
        here && it.side.is_none() && (it.project.is_some() || !self.ways_out_for(thread).is_empty())
    }

    /// Whether it has a folder of its own that can be that of a project. Several may work in it.
    pub fn can_become_project(&self, thread: ThreadId) -> bool {
        let Some(it) = self.state.threads.get(&thread) else { return false };
        let here = it.gone.is_none() && it.came.as_ref().is_none_or(|it| it.open);
        here && it.project.is_none() && it.side.is_none() && !it.workdir.is_empty()
    }

    /// Makes a project of the thread's folder. It goes there with all others that work in it.
    pub fn become_project(&mut self, thread: ThreadId) {
        let Some(it) = self.state.threads.get(&thread).filter(|_| self.can_become_project(thread)) else {
            return;
        };
        let (name, root) = (it.title.trim().to_owned(), it.workdir.clone());
        let home = self.home_of(Thing::Thread(thread));
        let threads = self.state.threads.values().filter(|it| {
            it.workdir == root && it.project.is_none() && self.home_of(Thing::Thread(it.id)) == home
        });
        let threads: Vec<_> = threads.filter(|it| it.side.is_none()).map(|it| it.id).collect();
        if threads.iter().any(|it| self.state.active_turn(*it).is_some()) {
            self.problem = Some(Reason::Running.into());
            return;
        }
        // It may have stopped halfway the last time.
        let known = self.state.projects.values().find(|it| it.root == root).map(|it| it.id);
        let project = known.unwrap_or_else(ProjectId::new);
        self.becoming.extend(threads.into_iter().map(|it| (it, project)));
        if known.is_some() {
            self.became(project);
            return;
        }
        if let Some(machine) = &home {
            self.others.homes.put(Thing::Project(project), machine);
        }
        let last = root.rsplit(['/', '\\']).find(|it| !it.is_empty()).unwrap_or(&root).to_owned();
        let name = if name.is_empty() { last } else { name };
        self.run(Command::AddProject { id: project, name, root });
    }

    /// The project is there, and the threads can go to it.
    pub fn became(&self, project: ProjectId) {
        if let Some(link) = &self.link {
            for (thread, _) in self.becoming.iter().filter(|it| it.1 == project) {
                link.move_thread_to(*thread, Some(project));
            }
        }
    }

    pub fn ask_to_relocate(&mut self, thread: ThreadId) {
        self.ask_to_relocate_to(thread, None);
    }

    /// The same with a project chosen already.
    pub fn ask_to_relocate_to(&mut self, thread: ThreadId, project: Option<ProjectId>) {
        self.info = false;
        let chosen = project.map(Some);
        self.relocating = Some(Relocating { thread, chosen, leaves: false, waits: false, problem: None });
    }

    pub fn ask_to_leave_project(&mut self, thread: ThreadId) {
        let asked = Relocating { thread, chosen: Some(None), leaves: true, waits: false, problem: None };
        self.relocating = Some(asked);
    }

    /// The projects on its computer that it can go to. Its own is one of them if it is not in the folder of that.
    pub fn ways_out_for(&self, thread: ThreadId) -> Vec<&Project> {
        let Some(it) = self.state.threads.get(&thread) else { return Vec::new() };
        let home = self.home_of(Thing::Thread(thread));
        let fits = |project: &&Project| {
            !project.archived
                && (it.project != Some(project.id) || it.branch.is_some())
                && self.home_of(Thing::Project(project.id)) == home
        };
        let mut places: Vec<_> = self.state.projects.values().filter(fits).collect();
        places.sort_by_key(|it| it.name.to_lowercase());
        places
    }

    fn relocate(&mut self) {
        let Some(Relocating { thread, chosen: Some(place), waits, problem, .. }) = &mut self.relocating
        else {
            return;
        };
        if let Some(link) = self.link.as_ref().filter(|_| !*waits) {
            (*waits, *problem) = (true, None);
            link.move_thread_to(*thread, *place);
        }
    }

    fn choose_place(&mut self, place: Place) {
        if let Some(it) = self.relocating.as_mut().filter(|it| !it.waits) {
            it.chosen = Some(place);
        }
    }

    fn leave_relocating(&mut self) {
        self.relocating.take_if(|it| !it.waits);
    }

    pub fn relocated(&mut self, thread: ThreadId, result: Result<(), Failure>) {
        let became = self.becoming.iter().position(|it| it.0 == thread).map(|it| self.becoming.remove(it));
        // Another one may be asked about by now.
        let asked = self.relocating.as_mut().filter(|it| it.thread == thread && it.waits);
        match (result, asked) {
            (Ok(()), asked) => {
                if asked.is_some() {
                    self.relocating = None;
                }
                let title = self.state.threads.get(&thread).map(|it| it.title.clone());
                let (said, about) = match became {
                    Some(_) => (self.spoken().project_created, title),
                    None => (self.spoken().relocated, None),
                };
                self.say(said.to_owned(), about, Tone::Good);
                if self.open == Some(thread) {
                    self.look_at_project();
                    self.look_at_changes();
                    self.look_at_files();
                }
            }
            (Err(problem), Some(asked)) => (asked.waits, asked.problem) = (false, Some(problem)),
            (Err(problem), None) => self.problem = Some(problem),
        }
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(asked) = &app.relocating else { return };
    let Some(thread) = app.state.threads.get(&asked.thread) else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let now = col()
        .key("now")
        .w_full()
        .gap(4.0)
        .child(text(texts.current_folder).font(font::UI_MEDIUM).color(t.foreground))
        .child(path(&thread.workdir, look).selectable(true));
    let projects = app.ways_out_for(thread.id).into_iter().map(|it| {
        let name = text(app.title_of(it)).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate();
        let words = col().min_w(0.0).shrink().child(name).child(path(&it.root, look));
        line(Some(it.id), asked, look, words).key(it.id.to_string()).label(app.title_of(it))
    });
    let none = thread.project.is_some().then(|| {
        let name = text(texts.without_project).font(font::UI_MEDIUM).color(t.foreground);
        line(None, asked, look, name).key("none").label(texts.without_project)
    });
    let places = col()
        .key("places")
        .w_full()
        .gap(12.0)
        .role("radiogroup")
        .label(texts.destination_project)
        .focus_group()
        .focus_group_axis(FocusGroupAxis::Both)
        .children(projects)
        .children(none);
    let problem = asked.problem.as_ref().map(|it| {
        let said =
            text(reason::said(it, texts)).key("problem").font(font::UI).color(t.destructive_foreground);
        said.wrap().live_region(rune::LiveRegion::Assertive)
    });
    let body = if asked.leaves {
        problem
    } else {
        Some(col().w_full().gap(16.0).child(now).child(places).children(problem))
    };
    let words = match asked {
        Relocating { waits: true, .. } => texts.saving,
        Relocating { leaves: true, .. } => texts.go_on,
        _ => texts.relocate,
    };
    let ready = asked.chosen.is_some() && !asked.waits && app.state.active_turn(thread.id).is_none();
    let buttons = vec![
        Button::new(texts.cancel)
            .kind(Kind::Outline)
            .enabled(!asked.waits)
            .build(look, App::leave_relocating)
            .key("cancel"),
        Button::new(words).kind(Kind::Main).enabled(ready).build(look, App::relocate).key("act"),
    ];
    let (title, why) = if asked.leaves {
        (texts.go_on_without_project, texts.go_on_without_project_detail)
    } else {
        (texts.relocate_title, texts.relocate_detail)
    };
    let back = App::leave_relocating;
    Sheet { key: "relocate", title, why, width: WIDTH, body, buttons, back }.long(look, layer);
}

fn path(said: &str, look: &Look) -> El {
    text(said.to_owned())
        .key("path")
        .font(font::CODE)
        .color(look.theme.t.muted_foreground)
        .wrap()
        .wrap_anywhere()
}

fn line(place: Place, asked: &Relocating, look: &Look, words: El) -> El {
    let on = asked.chosen == Some(place);
    row()
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(12.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .border(1.0, look.theme.t.border)
        .cursor(if asked.waits { Cursor::Default } else { Cursor::Pointer })
        .role("radio")
        .checked(on)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(radio(on, look))
        .child(words)
        .on_press(move |app: &mut App| app.choose_place(place))
}

fn radio(on: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let round = row().w(RADIO).h(RADIO).justify_center().center_y().radius(RADIO / 2.0).a11y_hidden();
    if on {
        let dot = el().w(6.0).h(6.0).radius(3.0).fill(t.primary_foreground);
        return round.fill(t.primary).child(dot);
    }
    let ground = if look.theme.dark { t.input.alpha(t.input.a * 0.32) } else { t.background };
    let shadow = Shadow { y: 1.0, blur: 2.0, color: Color::BLACK.alpha(0.05), ..Shadow::default() };
    round.fill(ground).border(1.0, t.input).box_shadow(shadow)
}
