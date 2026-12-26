//! Everyone who works for the open thread, in a tab beside it.

use crucible_chat::Agent;
use crucible_kit::{Button, Dots, Kind, Link, Look, Size, Texts, duration, empty, so_far, spinner};
use crucible_proto::{Thread, ThreadId, Time, ToolState, TurnState};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, ScrollSpec, Tx, col, el, icon, row, spacer, text};

use crate::app::App;
use crate::carry::{Carried, carries};
use crate::emblem::agent as logo;
use crate::overview::{Status, ago, status};
use crate::picker::short_name;
use crate::pill::{leading, pressed};
use crate::tabs::Tab;
use crate::usage::model_name;

/// How far a subagent of a subagent is moved in, and how often at most.
const STEP: f32 = 20.0;
const DEEP: usize = 3;
/// So many have a line above the field.
const SHORT: usize = 4;

/// What someone who works for the thread is at.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Works,
    /// The user has to say something first.
    Asks(&'static str),
    Done,
    Failed,
    Stopped,
}

/// Why someone is not done, the most urgent last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Busy {
    Works,
    Question,
    Permission,
}

impl Busy {
    pub fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Works => texts.agent_runs,
            Self::Question => texts.needs_input,
            Self::Permission => texts.needs_approval,
        }
    }
}

impl App {
    /// Those with a task from this thread and those with one from them, each below who gave it.
    fn working_for(&self, thread: ThreadId) -> Vec<(ThreadId, usize)> {
        let mut found = Vec::new();
        let mut waiting = vec![(thread, 0)];
        while let Some((of, deep)) = waiting.pop() {
            if deep > 0 {
                found.push((of, deep - 1));
            }
            let known = |it: &ThreadId| self.state.threads.contains_key(it);
            let mut given: Vec<_> = self.tasks.iter().filter(|it| *it.1 == of).map(|it| *it.0).collect();
            given.retain(|it| known(it) && *it != thread && found.iter().all(|(there, _)| there != it));
            // The numbers count up with the time, and the last one is taken first.
            given.sort();
            waiting.extend(given.into_iter().rev().map(|it| (it, deep + 1)));
        }
        found
    }

    /// Who works for the open thread or did, and whether they still do.
    pub fn helpers(&self) -> Vec<(String, bool)> {
        let given = self.tasks.iter().filter(|it| Some(*it.1) == self.open);
        let given = given.filter_map(|it| self.state.threads.get(it.0));
        let given = given.map(|it| (it.id.to_string(), self.sign_of(it).is_some()));
        let own = self.chat.all_agents(self.now).into_iter();
        given.chain(own.map(|it| (it.call.to_owned(), it.state == ToolState::Running))).collect()
    }

    /// What someone at work says at the sign of a tab.
    pub fn sign_of(&self, thread: &Thread) -> Option<Busy> {
        match status(self, thread) {
            Status::Permission | Status::Plan => Some(Busy::Permission),
            Status::Question => Some(Busy::Question),
            Status::Working(_) => Some(Busy::Works),
            _ => None,
        }
    }

    /// The most urgent of all who work for the open thread.
    pub fn busy_helpers(&self) -> Option<Busy> {
        let open = self.open?;
        let threads = self.working_for(open).into_iter();
        let threads = threads.filter_map(|it| self.sign_of(self.state.threads.get(&it.0)?));
        let own = self.chat.all_agents(self.now);
        let own = own.iter().filter(|it| it.state == ToolState::Running).map(|_| Busy::Works);
        threads.chain(own).max()
    }

    /// Whether anyone works for the open thread or did.
    pub fn has_subagents(&self) -> bool {
        self.open.is_some_and(|open| self.tasks.values().any(|it| *it == open))
            || !self.chat.all_agents(self.now).is_empty()
    }
}

pub fn pane(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let page = col().key("subagents").w_full().grow(1.0).min_h(0.0);
    let Some(open) = app.open else { return page };
    let threads = app.working_for(open);
    let own = app.chat.all_agents(app.now);
    if threads.is_empty() && own.is_empty() {
        return page.child(empty(look, &icons::AGENT, texts.no_subagents, texts.no_subagents_detail, None));
    }
    let mut states = Vec::new();
    let mut lines = Vec::new();
    for (id, deep) in threads {
        let Some(thread) = app.state.threads.get(&id) else { continue };
        let at = at(app, thread, look);
        states.push(at);
        lines.push(task(app, thread, at, deep, look));
    }
    let provider = app.thread().and_then(|it| app.account_of(it)).map(|it| it.provider.as_str());
    for agent in &own {
        states.push(of_tool(agent.state));
        lines.push(helper(agent, provider, look));
    }
    let list = col().key("list").w_full().padding(6.0).role("list").label(texts.subagents).children(lines);
    let scrolled =
        col().key("scroll").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(list);
    let edge = look.theme.t.border;
    let foot = row()
        .key("foot")
        .w_full()
        .px(10.0)
        .py(6.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], edge.alpha(edge.a * 0.6))
        .child(small(counted(&states, look), look).key("said").truncate().shrink());
    page.child(scrolled).child(foot)
}

/// Those who work for the open thread now or began in its last turn, for a few lines above the field.
pub fn short(app: &App, look: &Look) -> Vec<El> {
    let Some(open) = app.open else { return Vec::new() };
    let since = app.chat.last_turn().map_or(app.now, |it| it.started);
    let provider = app.thread().and_then(|it| app.account_of(it)).map(|it| it.provider.clone());
    let mut all = Vec::new();
    for thread in app.working_for(open).iter().filter_map(|it| app.state.threads.get(&it.0)) {
        let turn = app.state.turns.get(&thread.id);
        let at = at(app, thread, look);
        if matches!(at, At::Works | At::Asks(_)) || turn.is_some_and(|it| it.started >= since) {
            let took = turn.map(|it| it.ended.unwrap_or(app.now).saturating_sub(it.started));
            let provider = app.account_of(thread).map(|it| it.provider.clone());
            all.push((thread.id.to_string(), thread.title.clone(), provider, (at, Dots::Busy), took));
        }
    }
    // What goes on in the background has its lines already.
    let background = app.thread().map_or(&[][..], |it| &it.background);
    let own = app.chat.agents(app.now);
    let own = own.iter().filter(|it| background.iter().all(|task| task.call.as_deref() != Some(it.call)));
    all.extend(own.map(|it| {
        (it.call.to_owned(), it.task.to_owned(), provider.clone(), (of_tool(it.state), it.does), it.took)
    }));
    let count = all.len();
    let shown = if count > SHORT { SHORT - 1 } else { SHORT };
    let open = |app: &mut App| app.show_beside(Tab::Subagents);
    let lines = all.into_iter().take(shown).map(|(key, title, provider, at, took)| {
        let line = leading(look, sign_of(provider.as_deref(), look), &title, short_state(at, took, look));
        pressed(line.key(format!("agent-{key}")), look, &title).on_press(open)
    });
    let all = (count > shown).then(|| {
        let says = (look.texts.show_agents_all)(count);
        let words = text(says.clone()).font(font::SMALL).color(look.theme.t.muted_foreground);
        let line =
            row().key("all-agents").w_full().h(29.0).pl(27.0).pr(4.0).center_y().radius(8.0).child(words);
        pressed(line, look, &says).on_press(open)
    });
    lines.chain(all).collect()
}

/// How long it took, and as a sign how it stands.
fn short_state((at, does): (At, Dots), took: Option<Time>, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let took = took.map(|it| {
        let said = text(so_far(texts, it)).key("took");
        said.font(font::even(font::TINY)).color(t.muted_foreground)
    });
    let of = |dots: Dots, ink, says: &'static str| {
        row().size(12.0, 12.0).role("img").label(says).child(dots.still(12.0, ink))
    };
    let sign = match at {
        At::Works => row().role("img").label(texts.agent_runs).child(does.live(12.0, t.foreground)),
        At::Asks(what) => of(Dots::Asks, t.warning_foreground, what),
        At::Done => of(Dots::Done, t.muted_foreground, texts.agent_ran),
        At::Failed => of(Dots::Failed, t.destructive, texts.failed),
        At::Stopped => of(Dots::Stopped, t.muted_foreground, texts.cancelled),
    };
    row().key("state").gap(8.0).center_y().children(took).child(sign.key("at"))
}

fn sign_of(provider: Option<&str>, look: &Look) -> El {
    match provider {
        Some(it) => logo(it, look, 14.0),
        None => icon(&icons::AGENT, 14.0).color(look.theme.t.muted_foreground).a11y_hidden(),
    }
}

fn at(app: &App, thread: &Thread, look: &Look) -> At {
    match status(app, thread) {
        Status::Permission | Status::Plan => At::Asks(look.texts.needs_approval),
        Status::Question => At::Asks(look.texts.needs_input),
        Status::Working(_) => At::Works,
        Status::Limited | Status::Failed => At::Failed,
        Status::Idle(_) => {
            let last = app.state.turns.get(&thread.id).map(|it| it.state);
            let cut = matches!(last, Some(TurnState::Stopped | TurnState::Interrupted));
            if cut { At::Stopped } else { At::Done }
        }
    }
}

fn of_tool(state: ToolState) -> At {
    match state {
        ToolState::Running => At::Works,
        ToolState::Done => At::Done,
        ToolState::Failed => At::Failed,
        ToolState::Cancelled => At::Stopped,
    }
}

/// How many are at what, and how many there are.
fn counted(all: &[At], look: &Look) -> String {
    let texts = look.texts;
    let many = |which: fn(&At) -> bool| all.iter().filter(|it| which(it)).count();
    let parts = [
        (many(|it| matches!(it, At::Works | At::Asks(_))), texts.agents_working),
        (many(|it| *it == At::Done), texts.agents_done),
        (many(|it| *it == At::Failed), texts.agents_failed),
        (many(|it| *it == At::Stopped), texts.agents_stopped),
    ];
    let said = parts.into_iter().filter(|it| it.0 > 0);
    let said = said.map(|(many, words)| words.replacen("{}", &many.to_string(), 1));
    said.chain([(texts.subagents_count)(all.len())]).collect::<Vec<_>>().join(" · ")
}

fn small(said: String, look: &Look) -> El {
    text(said).font(font::TINY).color(look.theme.t.muted_foreground)
}

/// The logo of who works, with a dot that says how it stands.
fn face(provider: Option<&str>, at: At, look: &Look) -> El {
    let t = &look.theme.t;
    let sign = sign_of(provider, look);
    let ink = match at {
        At::Works | At::Asks(_) => t.info,
        At::Done => t.success,
        At::Failed => t.destructive,
        At::Stopped => t.muted_foreground.alpha(t.muted_foreground.a * 0.6),
    };
    let dot = el().key("dot").absolute(16.0, 16.0).size(8.0, 8.0).radius(4.0).fill(ink);
    let face = row()
        .key("face")
        .size(24.0, 24.0)
        .center()
        .radius(12.0)
        .fill(t.muted)
        .border(1.0, t.border.alpha(t.border.a * 0.7))
        .child(sign)
        .cutout_circle([20.0, 20.0], 5.5, 6.5);
    el().key("who").size(24.0, 24.0).child(face).child(dot).a11y_hidden()
}

/// How it stands and how long it took.
fn trailing(at: At, took: Option<Time>, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (said, ink): (_, Color) = match at {
        At::Works => (Some(texts.agent_runs), t.info),
        At::Asks(what) => (Some(what), t.info),
        At::Failed => (Some(texts.failed), t.destructive),
        At::Done => (took.is_none().then_some(texts.agent_ran), t.muted_foreground),
        At::Stopped => (took.is_none().then_some(texts.cancelled), t.muted_foreground),
    };
    let lasted = if matches!(at, At::Works | At::Asks(_)) { so_far } else { duration };
    let dot = (said.is_some() && took.is_some()).then(|| text("·").font(font::TINY).color(ink).a11y_hidden());
    row()
        .key("state")
        .gap(4.0)
        .center_y()
        .children(said.map(|it| text(it).key("said").font(font::TINY).color(ink)))
        .children(dot)
        .children(took.map(|it| small(lasted(texts, it), look).key("took")))
}

/// Two lines beside the face: what it is about and how it stands, and below that what it did last.
fn line(face: El, title: &str, end: El, below: Vec<El>, deep: usize, look: &Look) -> El {
    let t = &look.theme.t;
    let title = text(title.to_owned()).key("title").font(font::UI_MEDIUM).color(t.foreground);
    let first = row()
        .key("first")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(title.truncate().shrink())
        .child(spacer())
        .child(end.group_opacity(1.0, 0.0));
    let below = (!below.is_empty()).then(|| row().key("below").w_full().gap(6.0).center_y().children(below));
    let deep = deep.min(DEEP);
    let edge = t.border.alpha(t.border.a * 0.7);
    // Leads from who gave the task to who has it.
    let branch = (deep > 0).then(|| {
        let at = STEP * deep as f32;
        el().key("branch").absolute(at, 0.0).size(8.0, 21.0).border_sides([0.0, 0.0, 1.0, 1.0], edge)
    });
    row()
        .w_full()
        .py(6.0)
        .pr(6.0)
        .pl(8.0 + STEP * deep as f32)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .children(branch)
        .child(face)
        .child(col().key("words").grow(1.0).min_w(0.0).child(first).children(below))
}

/// A thread with a task from the open one, or from one of those.
fn task(app: &App, thread: &Thread, at: At, deep: usize, look: &Look) -> El {
    let (t, texts, id) = (&look.theme.t, look.texts, thread.id);
    let account = app.account_of(thread);
    let title = crate::aside::title(app, thread, look);
    let turn = app.state.turns.get(&id);
    let took = turn.map(|it| it.ended.unwrap_or(app.now).saturating_sub(it.started));
    let model = thread.model.as_deref().map(|it| model_name(account, Some(it), texts));
    let model = model.map(|it| small(short_name(&it).to_owned(), look).key("model"));
    let own =
        thread.branch.as_deref().filter(|it| app.thread().and_then(|it| it.branch.as_deref()) != Some(*it));
    let branch = own.map(|it| {
        let sign = icon(&icons::GIT_BRANCH, 10.0).color(t.muted_foreground).a11y_hidden();
        let name = text(it.to_owned()).font(font::TINY.mono()).color(t.muted_foreground);
        row().key("branch-name").max_w(112.0).gap(2.0).center_y().child(sign).child(name.truncate().shrink())
    });
    let ended = turn.and_then(|it| it.ended).map(|it| small(ago(it, app.now, texts), look).key("ended"));
    let mut below: Vec<El> = model.into_iter().chain(branch).collect();
    if let Some(ended) = ended {
        below.extend([spacer(), ended.group_opacity(1.0, 0.0)]);
    }
    let sign = |glyph, name| Button::sign(glyph, name).kind(Kind::GhostMuted).size(Size::Xs).help(name);
    let stop = matches!(at, At::Works | At::Asks(_)).then(|| {
        let busy = turn.is_some_and(|it| it.state == TurnState::Stopping);
        let stop = sign(&icons::PLAYER_STOP_FILLED, texts.stop_subagent).ink(t.destructive).sign_size(12.0);
        let stop = stop.enabled(!busy).build(look, move |app: &mut App| app.stop_thread(id));
        if busy {
            row().size(24.0, 24.0).center().child(spinner(look, 12.0, t.muted_foreground))
        } else {
            stop
        }
    });
    let main =
        sign(&icons::ARROW_UP_RIGHT, texts.open_in_main).build(look, move |app: &mut App| app.open(id));
    let over = row()
        .key("over")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .pr(4.0)
        .gap(2.0)
        .justify_end()
        .center_y()
        .group_opacity(0.0, 1.0)
        .children(stop.map(|it| it.key("stop")))
        .child(main.key("main"));
    let face = face(account.map(|it| it.provider.as_str()), at, look);
    let line = line(face, title, trailing(at, took, look), below, deep, look)
        .key(format!("task-{id}"))
        .hover_group()
        .hover(t.accent.alpha(t.accent.a * 0.6))
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("button")
        .label(texts.open_task.replacen("{}", title, 1))
        .on_press(move |app: &mut App, tx: &mut Tx| app.open_aside(id, tx.mods()))
        .child(over);
    carries(line, Carried::Link(Link::Thread(id.to_string())), look)
}

/// One that the agent keeps to itself. It has no thread, only what is known of its work.
fn helper(agent: &Agent<'_>, provider: Option<&str>, look: &Look) -> El {
    let (at, item) = (of_tool(agent.state), agent.item);
    let step = agent.step.map(|it| small(it.to_owned(), look).key("step").truncate().shrink());
    let does = (at == At::Works).then(|| agent.does.live(12.0, look.theme.t.info).key("does").a11y_hidden());
    let face = face(provider, at, look);
    let line = line(
        face,
        agent.task,
        trailing(at, agent.took, look),
        does.into_iter().chain(step).collect(),
        0,
        look,
    )
    .key(format!("agent-{}", agent.call))
    .hover(look.theme.t.accent.alpha(look.theme.t.accent.a * 0.6))
    .cursor(Cursor::Pointer)
    .focusable(true)
    .role("button")
    .label(look.texts.open_task.replacen("{}", agent.task, 1))
    .help(agent.task.to_owned())
    .on_press(move |app: &mut App| app.open_helper(item));
    carries(line, Carried::Helper(item, agent.task.to_owned()), look)
}
