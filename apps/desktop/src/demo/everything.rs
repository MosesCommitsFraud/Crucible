//! One update of everything: the button, the question before it, and how far it is. Nothing is loaded or installed.

use std::sync::Arc;

use crucible_client::Update;
use crucible_proto::{Account, Event, Turn, TurnState};

use super::providers::install;
use super::{Scene, machines};
use crate::app::App;
use crate::daemon::OWN;
use crate::link::News;
use crate::others::Thing;
use crate::updates::{Shown, Updates};

const SERVER: &str = "anna@server";

pub const SCENES: &[Scene] = &[
    ("everything", ready),
    ("everything-asked", |app| {
        ready(app);
        app.everything.asked = true;
    }),
    ("everything-skipped", |app| {
        ready(app);
        (app.everything.asked, app.everything.unfolded) = (true, true);
    }),
    ("everything-goes", |app| {
        begun(app);
        app.everything.open = true;
    }),
    ("everything-countdown", |app| {
        begun(app);
        app.updates.stage = Updates::still(Shown::Loaded).stage;
        app.program_installed(&None, "codex", None);
        app.program_installed(&Some(SERVER.into()), "codex", None);
        app.everything.open = true;
    }),
    ("everything-counts", |app| {
        begun(app);
        app.updates.stage = Updates::still(Shown::Loaded).stage;
        app.program_installed(&None, "codex", None);
        app.program_installed(&Some(SERVER.into()), "codex", None);
        app.list.edge.wide = Some(420.0);
    }),
    ("everything-copying", |app| {
        old(app);
        broken(app);
    }),
    ("everything-failed", |app| {
        old(app);
        met(app, OWN);
        broken(app);
        app.list.edge.wide = Some(360.0);
        app.everything.open = true;
    }),
];

/// Two old programs, an old daemon, and a computer that is out of reach. Gives back a turn from before.
fn old(app: &mut App) -> Option<Turn> {
    machines(app);
    let account = Account { id: "opencode".into(), provider: "opencode".into(), ..app.accounts[0].clone() };
    app.accounts.push(account);
    let codex = || install("codex", "Codex", Some("0.178.0"), Some("0.179.2"));
    let mut open = install("opencode", "OpenCode", Some("1.0.0"), Some("1.1.0"));
    (open.runs, open.line) = (false, Some("brew upgrade opencode".into()));
    app.hear(News::Installs(vec![codex(), open]));
    let server: Arc<str> = SERVER.into();
    app.hear(News::OtherInstalls(server, vec![codex()]));
    met(app, "0.0.0");
    // Nobody works with it here.
    app.state.requests.clear();
    let turn = app.state.turns.values().next().cloned();
    app.state.turns.clear();
    turn
}

/// The same with a new version of this app, while an agent works on the other computer.
fn ready(app: &mut App) {
    let turn = old(app);
    app.updates = Updates::still(Shown::Offered);
    let there = |id| app.machine_of(Thing::Thread(id)) == Some(SERVER);
    let thread = app.state.threads.values().find(|it| there(it.id)).cloned();
    let Some((mut thread, turn)) = thread.zip(turn) else { return };
    // With another agent than the one that is updated there.
    thread.account = "claude".into();
    let turn = Turn { thread: thread.id, state: TurnState::Running, ..turn };
    for event in [Event::Thread(thread), Event::Turn(turn)] {
        app.happened(1, event);
    }
}

/// Codex could be updated here, but not on the other computer.
fn broken(app: &mut App) {
    app.update_everything();
    app.program_installed(&None, "codex", None);
    let why = "npm error EACCES: permission denied, mkdir '/usr/local/lib/node_modules'";
    if let Some(it) = app.others.get_mut(SERVER) {
        it.installs[0].problem = Some(why.into());
    }
    app.program_installed(&Some(SERVER.into()), "codex", None);
}

fn met(app: &mut App, version: &str) {
    let met = Update::Met { version: version.into(), built: None };
    app.hear(News::Other(SERVER.into(), Box::new(met)));
}

fn begun(app: &mut App) {
    ready(app);
    app.updates = Updates::still(Shown::Loading);
    app.update_everything();
}
