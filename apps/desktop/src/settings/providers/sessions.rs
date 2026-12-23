//! The sessions that an added agent keeps itself: which there are for a project, and making threads of them.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Account, AgentSession, AgentSessions, Call, Failure, ProjectId};
use crucible_theme::{font, size};
use rune::{El, TextStyle, Tx, col, row, text};

use super::super::lines::{List, held, line_with};
use crate::app::App;
use crate::confirm::Confirm;

const ID: TextStyle = TextStyle { size: 10.0, line_height: 14.0, ..font::CODE };
/// Of the field for the project.
const FIELD: f32 = 160.0;

/// What was asked about them. Another account or project starts anew.
#[derive(Default)]
pub struct Sessions {
    account: String,
    project: Option<ProjectId>,
    known: Vec<AgentSession>,
    /// Asks for the ones after these.
    next: Option<String>,
    /// It answered at least once.
    listed: bool,
    /// What the agent is busy with.
    doing: Option<Doing>,
    /// The one that is about to be deleted.
    deleting: Option<AgentSession>,
}

/// What the agent is asked, of one of its sessions or for all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doing {
    Listing { more: bool },
    Bringing(String),
    Forgetting(String),
}

/// A question about the sessions of an account in a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    account: String,
    project: ProjectId,
    doing: Doing,
}

impl App {
    /// The project whose sessions are shown: the chosen one, or else the first.
    fn sessions_of(&self, account: &str) -> Option<ProjectId> {
        let asked = &self.agents.sessions;
        let chosen = asked.project.filter(|_| asked.account == account);
        let first = || self.session_projects().first().map(|it| it.0);
        chosen.filter(|it| self.state.projects.contains_key(it)).or_else(first)
    }

    fn session_projects(&self) -> Vec<(ProjectId, String)> {
        let mut projects: Vec<_> = self.state.projects.values().map(|it| (it.id, it.name.clone())).collect();
        projects.sort_by_key(|it| it.1.to_lowercase());
        projects
    }

    fn choose_sessions(&mut self, account: &str, project: ProjectId) {
        let project = Some(project);
        self.agents.sessions = Sessions { account: account.to_owned(), project, ..Sessions::default() };
    }

    fn ask_sessions(&mut self, account: &str, doing: Doing) {
        let Some(project) = self.sessions_of(account) else { return };
        let asked = &self.agents.sessions;
        if asked.account != account || asked.project != Some(project) {
            self.choose_sessions(account, project);
        }
        let Some(link) = &self.link else { return };
        let sessions = &mut self.agents.sessions;
        if sessions.doing.is_some() {
            return;
        }
        let of = |session: &String| sessions.known.iter().find(|it| it.session == *session).cloned();
        let account = account.to_owned();
        let call = match &doing {
            Doing::Listing { more } => {
                let after = sessions.next.clone().filter(|_| *more);
                Call::AgentSessions { account: account.clone(), project, after }
            }
            Doing::Bringing(session) => {
                let Some(session) = of(session) else { return };
                Call::BringSession { account: account.clone(), project, session }
            }
            Doing::Forgetting(session) => {
                Call::ForgetSession { account: account.clone(), project, session: session.clone() }
            }
        };
        sessions.doing = Some(doing.clone());
        link.agent_sessions(Asked { account, project, doing }, call);
    }

    /// The agent answered. What it was asked about others than the ones that are shown is of no interest any more.
    pub fn sessions_known(&mut self, asked: Asked, answer: Result<Option<AgentSessions>, Failure>) {
        let sessions = &mut self.agents.sessions;
        if sessions.account != asked.account || sessions.project != Some(asked.project) {
            return;
        }
        sessions.doing = None;
        match (answer, asked.doing) {
            (Err(problem), _) => self.problem = Some(problem),
            (Ok(listed), Doing::Listing { more }) => {
                let listed = listed.unwrap_or_default();
                if !more {
                    sessions.known.clear();
                }
                sessions.known.extend(listed.sessions);
                (sessions.next, sessions.listed) = (listed.next, true);
            }
            (Ok(_), Doing::Bringing(session)) => {
                let brought = sessions.known.iter_mut().filter(|it| it.session == session);
                brought.for_each(|it| it.here = true);
            }
            (Ok(_), Doing::Forgetting(session)) => sessions.known.retain(|it| it.session != session),
        }
    }

    fn forget_session(&mut self) {
        let sessions = &mut self.agents.sessions;
        if let Some(gone) = sessions.deleting.take() {
            let account = sessions.account.clone();
            self.ask_sessions(&account, Doing::Forgetting(gone.session));
        }
    }
}

#[cfg(debug_assertions)]
impl Sessions {
    /// As if the agent had answered.
    pub fn shown(account: &str, project: ProjectId, known: Vec<AgentSession>, next: Option<String>) -> Self {
        let account = account.to_owned();
        Self { account, project: Some(project), known, next, listed: true, ..Self::default() }
    }
}

/// Nothing for an agent that does not name its sessions.
pub fn rows(app: &App, account: &Account, look: &Look, layer: &mut Vec<El>) -> Option<Vec<El>> {
    if !account.capabilities.lists {
        return None;
    }
    let texts = look.texts;
    let projects = app.session_projects();
    let project = app.sessions_of(&account.id);
    let shown = Some(&app.agents.sessions).filter(|it| it.account == account.id && it.project == project);
    let doing = shown.and_then(|it| it.doing.as_ref());
    let known = shown.map_or(&[][..], |it| &it.known);
    let ready = app.link.is_some() && doing.is_none();
    let detail = if projects.is_empty() { texts.sessions_no_project } else { texts.sessions_detail };
    let line = line_with(look, texts.agent_sessions, Some(detail), None).key("sessions");
    let Some(project) = project else { return Some(vec![line]) };
    let names: Vec<&str> = projects.iter().map(|it| it.1.as_str()).collect();
    let field = List {
        key: "sessions-project".into(),
        name: texts.sessions_project,
        choices: &names,
        chosen: projects.iter().position(|it| it.0 == project),
        wide: FIELD,
        picture: None,
    };
    let (ids, id) = (projects.iter().map(|it| it.0).collect::<Vec<_>>(), account.id.clone());
    let field = field.build(app, look, layer, move |app: &mut App, at, _: &mut Tx| {
        if let Some(project) = ids.get(at) {
            app.choose_sessions(&id, *project);
        }
    });
    let lists = doing == Some(&Doing::Listing { more: false });
    let words = match () {
        () if lists => texts.loading,
        () if known.is_empty() => texts.sessions_list,
        () => texts.refresh_provider,
    };
    let id = account.id.clone();
    let list = Button::new(words).kind(Kind::Outline).size(Size::Sm).enabled(ready);
    let list = list.build(look, move |app: &mut App| app.ask_sessions(&id, Doing::Listing { more: false }));
    let acts =
        row().key("acts").gap(6.0).center_y().child(held(look, field)).child(held(look, list.key("list")));
    let mut rows = vec![line.child(acts)];
    rows.extend(known.iter().map(|it| session(account, it, (doing, ready), look)));
    if shown.is_some_and(|it| it.next.is_some()) {
        let loads = doing == Some(&Doing::Listing { more: true });
        let words = if loads { texts.loading } else { texts.load_more };
        let id = account.id.clone();
        let more = Button::new(words).kind(Kind::Ghost).size(Size::Xs).enabled(ready);
        let more =
            more.build(look, move |app: &mut App| app.ask_sessions(&id, Doing::Listing { more: true }));
        rows.push(row().key("more").w_full().px(12.0).py(6.0).child(held(look, more.key("load-more"))));
    }
    if shown.is_some_and(|it| it.next.is_none() && it.known.is_empty() && it.listed) {
        let none = text(texts.sessions_none).font(font::SMALL).color(look.theme.t.muted_foreground);
        rows.push(row().key("none").w_full().px(16.0).py(8.0).child(none.role("status")));
    }
    Some(rows)
}

fn session(account: &Account, of: &AgentSession, (doing, ready): (Option<&Doing>, bool), look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let name = of.title.as_deref().unwrap_or(&of.session);
    let title = text(name.to_owned()).key("title").font(font::SMALL).color(t.foreground).truncate();
    let native = of
        .title
        .is_some()
        .then(|| text(of.session.clone()).key("id").font(ID).color(t.muted_foreground).truncate());
    let names = col().key("names").grow(1.0).w(0.0).gap(2.0).child(title).children(native);
    let brings = doing == Some(&Doing::Bringing(of.session.clone()));
    let words = match () {
        () if of.here => texts.session_brought,
        () if brings => texts.session_bringing,
        () => texts.session_bring,
    };
    let (id, native) = (account.id.clone(), of.session.clone());
    let bring = Button::new(words).kind(Kind::Ghost).size(Size::Xs);
    let bring = bring.enabled(ready && !of.here && account.capabilities.resume);
    let bring =
        bring.build(look, move |app: &mut App| app.ask_sessions(&id, Doing::Bringing(native.clone())));
    let bring = bring.key("bring").label(format!("{words}: {name}"));
    let forget = account.capabilities.forgets.then(|| {
        let forgets = doing == Some(&Doing::Forgetting(of.session.clone()));
        let words = if forgets { texts.session_deleting } else { texts.delete };
        let gone = of.clone();
        let forget = Button::new(words).kind(Kind::Ghost).size(Size::Xs).enabled(ready && !of.here);
        let forget =
            forget.build(look, move |app: &mut App| app.agents.sessions.deleting = Some(gone.clone()));
        held(look, forget.key("delete").label(format!("{words}: {name}")))
    });
    let acts = row().key("acts").gap(4.0).center_y().child(held(look, bring)).children(forget);
    let line = row().key(format!("session-{}", of.session)).w_full().min_h(size::TARGET);
    line.px(16.0).py(8.0).gap(12.0).center_y().child(names).child(acts)
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let Some(gone) = &app.agents.sessions.deleting else { return };
    let name = gone.title.as_deref().unwrap_or(&gone.session);
    Confirm {
        key: "delete-session",
        title: &texts.session_delete_ask.replacen("{}", name, 1),
        why: texts.session_delete_detail,
        lines: Vec::new(),
        cancel: (texts.cancel, |app: &mut App| app.agents.sessions.deleting = None),
        act: Some((texts.delete, App::forget_session)),
        harmless: false,
    }
    .show(look, layer);
}

#[cfg(test)]
mod tests {
    use crucible_proto::FailureKind;

    use super::*;

    fn some(names: &[&str], next: Option<&str>) -> AgentSessions {
        let of = |it: &&str| AgentSession { session: (*it).into(), ..AgentSession::default() };
        AgentSessions { sessions: names.iter().map(of).collect(), next: next.map(str::to_owned) }
    }

    #[test]
    fn answers_change_only_the_list_they_belong_to() {
        let mut app = App::new();
        let project = ProjectId::new();
        app.choose_sessions("boat", project);
        let asked = |project, doing| Asked { account: "boat".into(), project, doing };
        let names = |app: &App| -> Vec<String> {
            app.agents.sessions.known.iter().map(|it| it.session.clone()).collect()
        };
        let list = |more| asked(project, Doing::Listing { more });
        app.sessions_known(list(false), Ok(Some(some(&["a", "b"], Some("on")))));
        app.sessions_known(list(true), Ok(Some(some(&["c"], None))));
        assert_eq!((names(&app).concat(), app.agents.sessions.next.clone()), ("abc".into(), None));

        app.sessions_known(asked(project, Doing::Bringing("b".into())), Ok(None));
        app.sessions_known(asked(project, Doing::Forgetting("a".into())), Ok(None));
        assert_eq!(names(&app).concat(), "bc");
        assert!(app.agents.sessions.known[0].here && !app.agents.sessions.known[1].here);

        // The user looks at another project by now.
        app.sessions_known(asked(ProjectId::new(), Doing::Listing { more: false }), Ok(None));
        assert_eq!(names(&app).concat(), "bc");
        let failed = Failure::new(FailureKind::Internal, "no");
        app.sessions_known(list(false), Err(failed));
        assert!(app.problem.is_some() && names(&app).concat() == "bc");
    }
}
