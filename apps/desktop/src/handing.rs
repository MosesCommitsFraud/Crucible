//! Handing a thread over to another computer. The window carries it from one daemon to the other, in four steps:
//! the source locks and packs it, the target unpacks it locked, the source gives it up, the target opens it.

mod later;

use std::sync::Arc;

use crucible_kit::{Button, Kind, Look, Size, button, chips, word, working};
use crucible_proto::{Call, Failure, HandoverId, Parcel, ProjectId, Reply, Thread, ThreadId};
use crucible_theme::{font, icons};
use rune::{El, TextEdit, Tx, col, row, spacer, text};
use rune_kit::{Dialog, TextArea};

use crate::app::App;
use crate::banner::{note, plain};
use crate::others::{Reach, Thing};
use crate::reason::said;

/// A computer: `None` is this one.
pub type Home = Option<Arc<str>>;

/// Files listed in the preview. The rest are counted.
const LISTED: usize = 8;

pub struct Handing {
    pub thread: ThreadId,
    pub id: HandoverId,
    /// Where the thread is now.
    pub from: Home,
    /// Where it goes, once chosen.
    pub to: Option<Home>,
    pub project: Option<ProjectId>,
    pub account: Option<String>,
    pub step: Step,
}

pub enum Step {
    Choosing,
    Packing,
    /// The user looks at what goes, and may shorten what the agent there is told.
    Checking {
        parcel: Box<Parcel>,
        story: Box<TextEdit>,
    },
    /// The target unpacks it.
    Taking,
    /// The source gives it up. Then it has gone there as `thread`.
    Giving {
        thread: ThreadId,
    },
    /// The target opens it.
    Opening {
        thread: ThreadId,
    },
    Failed(Failure),
}

impl App {
    /// Where a thing is: `None` here.
    pub fn home_of(&self, thing: Thing) -> Home {
        self.others.homes.of(thing)
    }

    /// The computers that answer now, apart from `except`.
    pub fn reachable(&self, except: &Home) -> Vec<Home> {
        let here = (self.connection == crate::app::Connection::Connected).then_some(None);
        let others = self
            .others
            .all
            .iter()
            .filter(|it| it.reach == Reach::Connected)
            .map(|it| Some(it.address.clone()));
        here.into_iter().chain(others).filter(|it| it != except).collect()
    }

    /// Only in a project and with somewhere to go. While the agent works, it goes when the turn ends.
    pub fn can_hand_over(&self, thread: ThreadId) -> bool {
        let Some(it) = self.state.threads.get(&thread) else { return false };
        let free = it.gone.is_none() && it.came.as_ref().is_none_or(|it| it.open);
        let from = self.home_of(Thing::Thread(thread));
        free && it.project.is_some() && !self.reachable(&from).is_empty()
    }

    pub fn ask_to_hand_over(&mut self, thread: ThreadId) {
        if !self.can_hand_over(thread) {
            return;
        }
        self.info = false;
        let from = self.home_of(Thing::Thread(thread));
        let mut handing = Handing {
            thread,
            id: HandoverId::new(),
            from: from.clone(),
            to: None,
            project: None,
            account: None,
            step: Step::Choosing,
        };
        // One place to go needs no choice.
        if let [only] = self.reachable(&from).as_slice() {
            handing.to = Some(only.clone());
        }
        self.handing = Some(handing);
        self.choose_defaults();
    }

    /// The only project and the first account there, as long as nothing is chosen.
    fn choose_defaults(&mut self) {
        let Some(to) = self.handing.as_ref().and_then(|it| it.to.clone()) else { return };
        let projects = self.projects_on(&to);
        let accounts = self.accounts_on(&to);
        let Some(handing) = &mut self.handing else { return };
        if handing.project.is_none_or(|it| !projects.contains(&it)) {
            handing.project = (projects.len() == 1).then(|| projects[0]);
        }
        if handing.account.as_ref().is_none_or(|it| !accounts.contains(it)) {
            handing.account = accounts.first().cloned();
        }
    }

    fn projects_on(&self, home: &Home) -> Vec<ProjectId> {
        let there = self.state.projects.values().filter(|it| self.home_of(Thing::Project(it.id)) == *home);
        there.filter(|it| it.trusted).map(|it| it.id).collect()
    }

    pub(crate) fn accounts_on(&self, home: &Home) -> Vec<String> {
        let accounts = match home {
            None => &self.accounts,
            Some(address) => match self.others.all.iter().find(|it| it.address == *address) {
                Some(other) => &other.accounts,
                None => return Vec::new(),
            },
        };
        accounts.iter().map(|it| it.id.clone()).collect()
    }

    /// Whether the project of the thread can be brought to where the thread is to go.
    fn could_bring(&self, handing: &Handing) -> Option<(ProjectId, Home)> {
        let project = self.state.threads.get(&handing.thread)?.project?;
        let to = handing.to.clone()?;
        self.could_place(project).contains(&to).then_some((project, to))
    }

    /// The question about the project comes first. After that the thread can go there.
    fn bring_project(&mut self, tx: &mut Tx) {
        let Some((project, to)) = self.handing.as_ref().and_then(|it| self.could_bring(it)) else { return };
        self.stop_handing();
        self.ask_to_place(project, tx);
        self.place_on(to);
    }

    fn hand(&self, home: &Home, call: Call) {
        if let Some(link) = &self.link {
            link.hand(home.as_deref(), call);
        }
    }

    /// The name the other side shows for `home`. What this window calls it means nothing there.
    fn known_as(&self, home: &Home) -> String {
        match home {
            Some(address) => address.to_string(),
            None => self.here.clone(),
        }
    }

    fn pack_up(&mut self) {
        if self.hand_over_later() {
            return;
        }
        let Some(handing) = self.handing.as_mut().filter(|it| it.to.is_some() && it.project.is_some()) else {
            return;
        };
        handing.step = Step::Packing;
        let call = Call::HandOut { thread: handing.thread, handover: handing.id };
        let from = handing.from.clone();
        self.hand(&from, call);
    }

    fn hand_on(&mut self) {
        let Some(handing) = &mut self.handing else { return };
        let Step::Checking { parcel, story } = std::mem::replace(&mut handing.step, Step::Taking) else {
            return;
        };
        let (Some(to), Some(project), Some(account)) =
            (handing.to.clone(), handing.project, handing.account.clone())
        else {
            return;
        };
        let from = handing.from.clone();
        let call = Call::TakeOver {
            parcel,
            project,
            account,
            from: self.known_as(&from),
            story: story.text.clone(),
        };
        self.hand(&to, call);
    }

    /// Lets go of what was locked for nothing.
    fn stop_handing(&mut self) {
        let Some(handing) = self.handing.take() else { return };
        if matches!(handing.step, Step::Checking { .. } | Step::Packing) {
            self.hand(&handing.from, Call::HandBack { thread: handing.thread, handover: handing.id });
        }
    }

    /// What a daemon answered to the last step.
    pub fn handed(&mut self, answer: Result<Reply, Failure>) {
        let Some(handing) = &mut self.handing else { return };
        let (from, to) = (handing.from.clone(), handing.to.clone().unwrap_or_default());
        let (thread, id) = (handing.thread, handing.id);
        let next = match (&handing.step, answer) {
            (Step::Packing, Ok(Reply::Parcel(parcel))) => {
                let story = Box::new(TextEdit::new(parcel.story.clone()));
                Step::Checking { parcel, story }
            }
            (Step::Taking, Ok(Reply::TakenOver { thread: there })) => {
                let to_name = self.known_as(&to);
                self.hand(&from, Call::HandedOver { thread, handover: id, to: to_name });
                Step::Giving { thread: there }
            }
            (Step::Taking, Err(failure)) => {
                self.hand(&from, Call::HandBack { thread, handover: id });
                Step::Failed(failure)
            }
            (Step::Giving { thread: there }, Ok(_)) => {
                let there = *there;
                self.hand(&to, Call::Arrived { thread: there, handover: id });
                Step::Opening { thread: there }
            }
            (Step::Opening { thread: there }, Ok(_)) => {
                let there = *there;
                self.handing = None;
                // It may still be on its way.
                if self.state.threads.contains_key(&there) {
                    self.open(there);
                }
                return;
            }
            // Locked on both sides, until it is finished from the thread.
            (_, Err(failure)) => Step::Failed(failure),
            _ => return,
        };
        if let Some(handing) = &mut self.handing {
            handing.step = next;
        }
    }

    /// Finishes a handover that stopped half way, by its id: the thread that went and the one that came.
    pub fn finish_handover(&mut self, id: HandoverId) {
        let went = self.state.threads.values().find(|it| it.gone.as_ref().is_some_and(|it| it.id == id));
        let came = self.state.threads.values().find(|it| it.came.as_ref().is_some_and(|it| it.id == id));
        let (Some(went), Some(came)) = (went, came) else { return };
        let (from, to) = (self.home_of(Thing::Thread(went.id)), self.home_of(Thing::Thread(came.id)));
        let given = went.gone.as_ref().and_then(|it| it.to.clone());
        let (thread, there) = (went.id, came.id);
        let step = match given {
            Some(_) => {
                self.hand(&to, Call::Arrived { thread: there, handover: id });
                Step::Opening { thread: there }
            }
            None => {
                let to_name = self.known_as(&to);
                self.hand(&from, Call::HandedOver { thread, handover: id, to: to_name });
                Step::Giving { thread: there }
            }
        };
        self.handing = Some(Handing { thread, id, from, to: Some(to), project: None, account: None, step });
    }

    /// Takes a thread back whose handover did not get through. Only before it was given up.
    pub fn take_handover_back(&mut self, thread: ThreadId) {
        let Some(gone) = self.state.threads.get(&thread).and_then(|it| it.gone.clone()) else { return };
        if gone.to.is_none() {
            let from = self.home_of(Thing::Thread(thread));
            self.hand(&from, Call::HandBack { thread, handover: gone.id });
        }
    }

    fn handover_story(&mut self) -> &mut TextEdit {
        match self.handing.as_mut().map(|it| &mut it.step) {
            Some(Step::Checking { story, .. }) => story,
            _ => &mut self.list.search,
        }
    }
}

/// The name of this computer, as the system says it.
pub fn here() -> String {
    let named = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME"));
    let named = named.ok().or_else(|| std::fs::read_to_string("/etc/hostname").ok());
    named.map(|it| it.trim().to_owned()).filter(|it| !it.is_empty()).unwrap_or_else(|| "localhost".into())
}

/// What the composer shows in place of the field while a thread is away or on its way.
pub fn bar(app: &App, look: &Look) -> Option<El> {
    if let Some(later) = later::bar(app, look) {
        return Some(later);
    }
    let texts = look.texts;
    let thread = app.thread()?;
    let busy = app.handing.as_ref().is_some_and(|it| it.thread == thread.id);
    let find = |id: HandoverId, came: bool| {
        app.state.threads.values().find(|it| {
            if came {
                it.came.as_ref().is_some_and(|it| it.id == id)
            } else {
                it.gone.as_ref().is_some_and(|it| it.id == id)
            }
        })
    };
    let (said, acts): (String, Vec<El>) = match (&thread.gone, &thread.came) {
        (Some(gone), _) => match &gone.to {
            Some(to) => {
                let open = find(gone.id, true).map(|it| {
                    let there = it.id;
                    word(look, texts.open_there)
                        .key("open-there")
                        .on_press(move |app: &mut App| app.open(there))
                });
                (texts.goes_on_at.replacen("{}", to, 1), open.into_iter().collect())
            }
            None if busy => (texts.handing_over.to_owned(), Vec::new()),
            None => {
                let id = gone.id;
                let finish = find(id, true).map(|_| {
                    word(look, texts.finish_handover)
                        .key("finish")
                        .on_press(move |app: &mut App| app.finish_handover(id))
                });
                let me = thread.id;
                let back = word(look, texts.take_back)
                    .key("take-back")
                    .on_press(move |app: &mut App| app.take_handover_back(me));
                (texts.handover_stopped.to_owned(), finish.into_iter().chain([back]).collect())
            }
        },
        (None, Some(came)) if !came.open => {
            let id = came.id;
            let finish = (!busy && find(id, false).is_some()).then(|| {
                word(look, texts.finish_handover)
                    .key("finish")
                    .on_press(move |app: &mut App| app.finish_handover(id))
            });
            (texts.coming_from.replacen("{}", &came.from, 1), finish.into_iter().collect())
        }
        _ => return None,
    };
    Some(note(look, plain(look, &icons::SERVER), said, acts).key("handed"))
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(handing) = &app.handing else { return };
    let (theme, texts) = (&look.theme, look.texts);
    let Some(thread) = app.state.threads.get(&handing.thread) else { return };
    let close = |app: &mut App| app.stop_handing();
    let muted =
        |key: &str, said: String| text(said).key(key.to_owned()).font(font::UI).color(theme.muted).wrap();
    let mut body = col().w_full().gap(16.0);
    let mut act = None;
    match &handing.step {
        Step::Choosing => {
            body = body
                .child(muted("why", texts.hand_over_detail.to_owned()))
                .children(choices(app, handing, look));
            let ready = handing.to.is_some() && handing.project.is_some() && handing.account.is_some();
            let waits = later::waits(app, handing);
            if waits {
                body = body.child(muted("later", texts.hand_over_later_detail.to_owned()));
            }
            let act_on = if waits { texts.hand_over_later } else { texts.hand_over_look };
            act = Some(button(look, act_on, true, ready, App::pack_up).key("act"));
        }
        Step::Packing => {
            body = body.child(
                row()
                    .gap(8.0)
                    .child(working(look, theme.muted))
                    .child(muted("packing", texts.packing.to_owned())),
            )
        }
        Step::Checking { parcel, story } => {
            body = body.children(preview(thread, parcel, look)).child(
                TextArea::new(story)
                    .plain()
                    .label(texts.handover_story)
                    .placeholder(texts.handover_story)
                    .auto_grow(4, 12)
                    .width(None)
                    .on_edit(App::handover_story)
                    .build(&theme.kit)
                    .key("story"),
            );
            body = body.child(muted("story-why", texts.handover_story_detail.to_owned()));
            act = Some(button(look, texts.hand_over, true, true, App::hand_on).key("act"));
        }
        Step::Taking | Step::Giving { .. } | Step::Opening { .. } => {
            body = body.child(
                row()
                    .gap(8.0)
                    .child(working(look, theme.muted))
                    .child(muted("moving", texts.moving_over.to_owned())),
            );
        }
        Step::Failed(failure) => {
            body =
                body.child(text(said(failure, texts)).key("problem").font(font::UI).color(theme.error).wrap())
        }
    }
    let cancel = !matches!(handing.step, Step::Taking | Step::Giving { .. } | Step::Opening { .. });
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .child(spacer())
        .children(cancel.then(|| button(look, texts.cancel, false, true, close).key("cancel")))
        .children(act);
    let title = texts.hand_over_title.replacen("{}", &thread.title, 1);
    let dialog = Dialog::new("hand-over", &title)
        .layer_margin(crucible_theme::size::DIALOG_MARGIN)
        .open(true)
        .width(560.0)
        .fit()
        .body_padded(true)
        .on_close(close)
        .child(body.child(buttons));
    crate::sheet::over(dialog, look, layer);
}

/// Where to, into which project, with which account.
fn choices(app: &App, handing: &Handing, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let label = |key: &str, said: &str| {
        text(said.to_owned()).key(key.to_owned()).font(font::UI_MEDIUM).color(look.theme.text)
    };
    let places = app.reachable(&handing.from);
    let names: Vec<String> = places.iter().map(|it| app.name_of(it)).collect();
    let options: Vec<(&str, Option<usize>)> = names.iter().map(|it| (it.as_str(), None)).collect();
    let chosen = places.iter().position(|it| Some(it) == handing.to.as_ref()).unwrap_or(usize::MAX);
    let to = chips(look, texts.hand_over_to, &options, chosen, |at| {
        let place = places.get(at).cloned();
        move |app: &mut App| {
            if let Some(handing) = &mut app.handing {
                handing.to = place.clone();
            }
            app.choose_defaults();
        }
    })
    .key("to");
    let mut all = vec![col().key("where").gap(6.0).child(label("to-label", texts.hand_over_to)).child(to)];
    let Some(home) = &handing.to else { return all };
    let projects = app.projects_on(home);
    let named: Vec<String> =
        projects.iter().filter_map(|it| app.state.projects.get(it)).map(|it| it.name.clone()).collect();
    let project = if projects.is_empty() {
        text(texts.no_project_there.to_owned()).key("none").font(font::UI).color(look.theme.muted).wrap()
    } else {
        let options: Vec<(&str, Option<usize>)> = named.iter().map(|it| (it.as_str(), None)).collect();
        let chosen = projects.iter().position(|it| Some(*it) == handing.project).unwrap_or(usize::MAX);
        chips(look, texts.hand_over_project, &options, chosen, |at| {
            let project = projects.get(at).copied();
            move |app: &mut App| {
                if let Some(handing) = &mut app.handing {
                    handing.project = project;
                }
            }
        })
        .key("project")
    };
    // Another repository would be refused there.
    let bring = app.could_bring(handing).map(|_| {
        let bring = Button::new(texts.bring_project).kind(Kind::Outline).size(Size::Sm);
        row().key("bringing").child(bring.build(look, App::bring_project).key("bring"))
    });
    let into = col().key("into").gap(6.0).child(label("project-label", texts.hand_over_project));
    all.push(into.child(project).children(bring));
    let accounts = app.accounts_on(home);
    let names: Vec<String> = accounts
        .iter()
        .map(|id| {
            let known = match home {
                None => app.accounts.iter().find(|it| it.id == *id),
                Some(address) => app
                    .others
                    .all
                    .iter()
                    .find(|it| it.address == *address)
                    .and_then(|it| it.accounts.iter().find(|it| it.id == *id)),
            };
            known.map_or_else(|| id.clone(), |it| it.name.clone())
        })
        .collect();
    let options: Vec<(&str, Option<usize>)> = names.iter().map(|it| (it.as_str(), None)).collect();
    let chosen = accounts.iter().position(|it| Some(it) == handing.account.as_ref()).unwrap_or(usize::MAX);
    let account = chips(look, texts.hand_over_account, &options, chosen, |at| {
        let account = accounts.get(at).cloned();
        move |app: &mut App| {
            if let Some(handing) = &mut app.handing {
                handing.account = account.clone();
            }
        }
    })
    .key("account");
    all.push(
        col().key("with").gap(6.0).child(label("account-label", texts.hand_over_account)).child(account),
    );
    all
}

/// What goes: the branch, its commits, the files.
fn preview(thread: &Thread, parcel: &Parcel, look: &Look) -> Vec<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let branch = parcel.branch.clone().or_else(|| thread.branch.clone()).unwrap_or_default();
    let about = format!(
        "{} · {} · {}",
        branch,
        (texts.commits_along)(parcel.commits as usize),
        (texts.files_along)(parcel.files.len())
    );
    let files = parcel.files.iter().take(LISTED).enumerate().map(|(at, it)| {
        text(it.clone()).key(format!("file-{at}")).font(font::CODE).color(theme.muted).truncate()
    });
    let more = parcel.files.len().saturating_sub(LISTED);
    let more =
        (more > 0).then(|| text((texts.files_more)(more)).key("more").font(font::UI).color(theme.muted));
    vec![
        text(about).key("about").font(font::UI_MEDIUM).color(theme.text).wrap(),
        col().key("files").gap(2.0).children(files).children(more),
        text(texts.stays_behind.to_owned()).key("behind").font(font::UI).color(theme.muted).wrap(),
    ]
}
