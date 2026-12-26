//! Terminals that go on without a window. They are not part of the stored state, because what runs in them ends with
//! the daemon. Their text comes back, see [`crate::returning`].

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use crucible_agent::SignIn;
use crucible_proto::{
    Failure, FailureKind, ProjectAction, Reason, Terminal, TerminalData, TerminalId, TerminalPlace,
};
use crucible_pty::{Event, Size, Spec};
use crucible_term::{Colors, Screen};
use tokio::sync::{broadcast, watch};

use crate::programs::Found;
use crate::returning::Kept;

/// More than anyone looks at, and few enough for the system.
const MOST: usize = 64;
/// Pieces of output a window may fall behind before it starts again from the screen.
const BEHIND: usize = 256;
/// A program that fails this soon never really ran. Its terminal stays, so that its message can be read.
const SOON: Duration = Duration::from_secs(3);

/// The folder a terminal starts in, and what its programs find in their environment.
#[derive(Clone)]
pub struct Around {
    pub folder: PathBuf,
    pub environment: Vec<(OsString, OsString)>,
}

impl From<PathBuf> for Around {
    fn from(folder: PathBuf) -> Self {
        Self { folder, environment: Vec::new() }
    }
}

/// What a terminal begins with.
pub enum Starts {
    /// The user's own.
    Shell,
    Program(Found),
    Action(ProjectAction),
    /// It ends with what it does.
    Once(ProjectAction),
    /// The program of the account with this name.
    SignIn(String, SignIn),
}

#[derive(Clone)]
pub struct Terminals(Arc<Shared>);

struct Shared {
    open: Mutex<BTreeMap<TerminalId, Arc<Open>>>,
    list: watch::Sender<Vec<Terminal>>,
}

struct Open {
    place: TerminalPlace,
    /// Of its program, or empty.
    name: String,
    started: Instant,
    /// It is over once its thread is done.
    ends: bool,
    /// Where a shell goes on with the next daemon, or `None` for what only runs once.
    returns: Option<Around>,
    state: Mutex<State>,
}

struct State {
    screen: Screen,
    /// Empty once it has ended, and until somebody looks at one that has come back.
    program: Option<crucible_pty::Terminal>,
    /// It has come back, and this starts once somebody looks.
    waiting: Option<Spec>,
    /// Its text has changed since it was kept.
    changed: bool,
    ended: Option<Option<u32>>,
    /// What the windows get, as they get it.
    live: Option<broadcast::Sender<Arc<[u8]>>>,
    /// The size each window has room for.
    rooms: BTreeMap<u64, (u16, u16)>,
    /// The window whose size counts: the one that was typed in last.
    holder: Option<u64>,
    next: u64,
}

/// Frames as every window gets them.
pub type Live = broadcast::Receiver<Arc<[u8]>>;

/// One window's view of a terminal, until it is dropped.
pub struct View {
    number: u64,
    open: Arc<Open>,
}

impl Terminals {
    pub fn new() -> Self {
        let list = watch::Sender::new(Vec::new());
        Self(Arc::new(Shared { open: Mutex::default(), list }))
    }

    /// Every list there is from now on, beginning with this one.
    pub fn list(&self) -> watch::Receiver<Vec<Terminal>> {
        self.0.list.subscribe()
    }

    /// Asking again with the same id changes nothing.
    pub fn open(
        &self,
        id: TerminalId,
        place: TerminalPlace,
        around: impl Into<Around>,
        size: (u16, u16),
        colors: Option<([u8; 3], [u8; 3])>,
        starts: Starts,
    ) -> Result<(), Failure> {
        let mut open = locked(&self.0.open);
        if open.contains_key(&id) {
            return Ok(());
        }
        if open.len() >= MOST {
            return Err(Failure::from(Reason::TooManyTerminals));
        }
        let mut screen = Screen::new(size.0, size.1);
        if let Some((text, back)) = colors {
            screen.set_colors(Colors { text: text.into(), back: back.into() });
        }
        let size = Size { columns: screen.columns(), rows: screen.rows() };
        let state = State {
            screen,
            program: None,
            waiting: None,
            changed: true,
            ended: None,
            live: Some(broadcast::Sender::new(BEHIND)),
            rooms: BTreeMap::new(),
            holder: None,
            next: 0,
        };
        let around = around.into();
        let once = matches!(starts, Starts::Once(_) | Starts::SignIn(..));
        let returns = (!once).then(|| around.clone());
        let Around { folder, environment } = around;
        let mut spec = Spec { program: None, arguments: Vec::new(), environment, folder, size };
        let mut typed = None;
        let ends = matches!(&starts, Starts::Action(it) if it.ends);
        let name = match starts {
            Starts::Shell => String::new(),
            Starts::Program(found) => {
                spec.program = Some(found.path);
                spec.arguments = found.arguments.iter().map(|it| (*it).to_owned()).collect();
                found.program.name
            }
            Starts::Action(action) => {
                typed = Some(action.command);
                action.name
            }
            Starts::Once(action) => {
                // The shell reads the second line once the first is done.
                typed = Some(format!("{}\rexit", action.command));
                action.name
            }
            Starts::SignIn(name, how) => {
                spec.program = Some(how.program);
                spec.arguments = how.arguments;
                spec.environment = how.environment;
                name
            }
        };
        let terminal =
            Arc::new(Open { place, name, started: Instant::now(), ends, returns, state: Mutex::new(state) });
        // Held until the program is in place, because its first output may already be a question.
        let mut state = locked(&terminal.state);
        let program = self.begin(id, &terminal, &spec)?;
        if let Some(typed) = typed {
            // As if the user had typed it, so it runs with all their settings, and the shell is still there after it.
            program.write(format!("{typed}\r").as_bytes());
        }
        state.program = Some(program);
        drop(state);
        open.insert(id, terminal);
        drop(open);
        self.0.changed();
        Ok(())
    }

    fn begin(
        &self,
        id: TerminalId,
        terminal: &Arc<Open>,
        spec: &Spec,
    ) -> Result<crucible_pty::Terminal, Failure> {
        let (shared, reported) = (Arc::downgrade(&self.0), Arc::downgrade(terminal));
        let report = move |event| took(&shared, &reported, id, event);
        let program = crucible_pty::Terminal::open(spec, report);
        program.map_err(|error| Failure::new(FailureKind::Internal, format!("{error:#}")))
    }

    /// Shows again what the daemon before kept.
    pub fn bring_back(&self, all: Vec<Kept>) {
        let mut open = locked(&self.0.open);
        for kept in all.into_iter().take(MOST) {
            let mut screen = Screen::new(kept.columns, kept.rows);
            screen.feed(&kept.above());
            let around = Around { folder: kept.folder.clone(), environment: kept.environment.clone() };
            let spec = Spec {
                program: None,
                arguments: Vec::new(),
                environment: kept.environment.clone(),
                folder: kept.folder.clone(),
                size: kept.size(),
            };
            let state = State {
                screen,
                program: None,
                waiting: Some(spec),
                changed: false,
                ended: None,
                live: Some(broadcast::Sender::new(BEHIND)),
                rooms: BTreeMap::new(),
                holder: None,
                next: 0,
            };
            let terminal = Open {
                place: kept.place,
                name: kept.name,
                started: Instant::now(),
                ends: kept.ends,
                returns: Some(around),
                state: Mutex::new(state),
            };
            open.insert(kept.id, Arc::new(terminal));
        }
        drop(open);
        self.0.changed();
    }

    /// The terminals that come back with the next daemon, and the text of those that changed since the last time.
    pub fn changed_since(&self) -> (BTreeSet<TerminalId>, Vec<Kept>) {
        // Nobody else waits for the list while the texts are put together.
        let open: Vec<_> = locked(&self.0.open).iter().map(|(id, it)| (*id, it.clone())).collect();
        let (mut all, mut changed) = (BTreeSet::new(), Vec::new());
        for (id, it) in open {
            let Some(around) = &it.returns else { continue };
            all.insert(id);
            let mut state = locked(&it.state);
            if !std::mem::take(&mut state.changed) {
                continue;
            }
            changed.push(Kept {
                id,
                place: it.place,
                name: it.name.clone(),
                ends: it.ends,
                folder: around.folder.clone(),
                environment: around.environment.clone(),
                columns: state.screen.columns(),
                rows: state.screen.rows(),
                text: String::from_utf8_lossy(&state.screen.replay()).into_owned(),
            });
        }
        (all, changed)
    }

    /// Ends what runs in it.
    pub fn close(&self, id: TerminalId) {
        self.0.remove(|it, _| it == id);
    }

    pub fn close_in(&self, place: TerminalPlace) {
        self.0.remove(|_, open| open.place == place);
    }

    /// The thread is done, and with it what was only meant for as long as that.
    pub fn settle(&self, place: TerminalPlace) {
        self.0.remove(|_, open| open.ends && open.place == place);
    }

    /// Whether one is open there. One that has ended only still shows something.
    pub fn used(&self, place: TerminalPlace) -> bool {
        let open = locked(&self.0.open);
        open.values().any(|it| it.place == place && locked(&it.state).program.is_some())
    }

    pub fn close_all(&self) {
        self.0.remove(|_, _| true);
    }

    pub fn count(&self) -> usize {
        locked(&self.0.open).len()
    }

    pub fn view(&self, id: TerminalId) -> Result<View, Failure> {
        let open = locked(&self.0.open).get(&id).cloned().ok_or(Failure::from(Reason::NoTerminal))?;
        let mut state = locked(&open.state);
        if let Some(spec) = state.waiting.take() {
            // With the size and colors that count by now.
            let size = Size { columns: state.screen.columns(), rows: state.screen.rows() };
            let spec = Spec { size, ..spec };
            match self.begin(id, &open, &spec) {
                Ok(program) => state.program = Some(program),
                Err(failure) => {
                    // The next look tries again.
                    state.waiting = Some(spec);
                    return Err(failure);
                }
            }
        }
        state.next += 1;
        let number = state.next;
        drop(state);
        Ok(View { number, open })
    }
}

impl Shared {
    fn remove(&self, gone: impl Fn(TerminalId, &Open) -> bool) {
        let mut open = locked(&self.open);
        let removed: Vec<_> = open.extract_if(.., |id, it| gone(*id, it)).collect();
        drop(open);
        for (_, terminal) in &removed {
            let mut state = locked(&terminal.state);
            // Nobody waits for more after this.
            state.live = None;
            let program = state.program.take();
            drop(state);
            drop(program);
        }
        if !removed.is_empty() {
            self.changed();
        }
    }

    fn changed(&self) {
        let open = locked(&self.open);
        let list: Vec<_> = open.iter().map(|(id, it)| it.describe(*id)).collect();
        // Titles that did not change are no news.
        self.list.send_if_modified(|now| {
            let news = *now != list;
            *now = list;
            news
        });
    }
}

impl Open {
    fn describe(&self, id: TerminalId) -> Terminal {
        let state = locked(&self.state);
        let title = state.screen.title();
        Terminal {
            id,
            place: self.place,
            title: if title.is_empty() { self.name.clone() } else { short(title) },
            ended: state.ended.is_some(),
            code: state.ended.flatten(),
        }
    }
}

/// The console of Windows names a shell by where it lies, `C:\WINDOWS\system32\cmd.exe`, and puts what runs in it
/// behind that. The folders say nothing and take the room of the tab, so the name of the program stands for them.
fn short(title: &str) -> String {
    let whole = || title.to_owned();
    // Only ASCII changes, so the places stay the same.
    let Some(end) = title.to_ascii_lowercase().find(".exe") else { return whole() };
    let (path, rest) = (&title[..end], &title[end + 4..]);
    let bytes = path.as_bytes();
    let rooted = bytes.get(1) == Some(&b':') || path.starts_with(r"\\");
    let ends = rest.is_empty() || rest.starts_with(' ');
    match path.rfind(['\\', '/']) {
        Some(at) if rooted && ends && at + 1 < path.len() => format!("{}{rest}", &path[at + 1..]),
        _ => whole(),
    }
}

/// Called from the terminal's own thread. While this takes its time, the program waits with more.
fn took(shared: &Weak<Shared>, open: &Weak<Open>, id: TerminalId, event: Event) {
    let (Some(shared), Some(open)) = (shared.upgrade(), open.upgrade()) else { return };
    let mut state = locked(&open.state);
    match event {
        Event::Output(output) => {
            let title = state.screen.title().to_owned();
            let answer = state.screen.feed(&output);
            state.changed = true;
            if let Some(program) = state.program.as_ref().filter(|_| !answer.is_empty()) {
                program.write(&answer);
            }
            state.send(&TerminalData::Bytes(output));
            if state.screen.title() != title {
                drop(state);
                shared.changed();
            }
        }
        Event::Ended(code) => {
            state.ended = Some(code);
            let program = state.program.take();
            drop(state);
            drop(program);
            if code != Some(0) && open.started.elapsed() < SOON {
                shared.changed();
            } else {
                shared.remove(|it, _| it == id);
            }
        }
    }
}

impl State {
    fn send(&self, data: &TerminalData) {
        if let Some(live) = &self.live {
            // Nobody may be looking.
            let _ = live.send(data.encode().into());
        }
    }

    fn resize(&mut self, (columns, rows): (u16, u16)) {
        let before = (self.screen.columns(), self.screen.rows());
        self.screen.resize(columns, rows);
        let (columns, rows) = (self.screen.columns(), self.screen.rows());
        if (columns, rows) == before {
            return;
        }
        if let Some(program) = &self.program
            && let Err(error) = program.resize(Size { columns, rows })
        {
            log::warn!("a terminal keeps its size: {error:#}");
        }
        self.send(&TerminalData::Size { columns, rows });
    }
}

impl View {
    /// The screen as it is now, and everything after it. `None` once the terminal is closed.
    pub fn start(&self) -> Option<(Vec<u8>, Live)> {
        let mut state = locked(&self.open.state);
        let live = state.live.as_ref()?.subscribe();
        let (columns, rows) = (state.screen.columns(), state.screen.rows());
        let output = state.screen.replay();
        Some((TerminalData::Start { columns, rows, output }.encode(), live))
    }

    pub fn take(&self, data: TerminalData) {
        let mut state = locked(&self.open.state);
        match data {
            TerminalData::Bytes(input) => {
                if let Some(program) = &state.program {
                    program.write(&input);
                }
                if state.holder != Some(self.number) {
                    state.holder = Some(self.number);
                    if let Some(room) = state.rooms.get(&self.number).copied() {
                        state.resize(room);
                    }
                }
            }
            TerminalData::Size { columns, rows } => {
                state.rooms.insert(self.number, (columns, rows));
                if *state.holder.get_or_insert(self.number) == self.number {
                    state.resize((columns, rows));
                }
            }
            TerminalData::Colors { text, back } => {
                state.screen.set_colors(Colors { text: text.into(), back: back.into() });
            }
            TerminalData::Start { .. } => {}
        }
    }
}

impl Drop for View {
    fn drop(&mut self) {
        let mut state = locked(&self.open.state);
        state.rooms.remove(&self.number);
        if state.holder == Some(self.number) {
            // Another window that still shows it goes back to its own size.
            let next = state.rooms.iter().next_back().map(|(number, room)| (*number, *room));
            state.holder = next.map(|it| it.0);
            if let Some((_, room)) = next {
                state.resize(room);
            }
        }
    }
}

/// A panic elsewhere must not take every terminal with it.
fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn one_that_did_not_start_again_is_tried_at_the_next_look() {
        let dir = tempfile::tempdir().unwrap();
        let id = TerminalId::new();
        let terminals = Terminals::new();
        terminals.bring_back(vec![Kept {
            id,
            place: TerminalPlace::Project { project: crucible_proto::ProjectId::new() },
            name: String::new(),
            ends: false,
            folder: dir.path().to_owned(),
            environment: Vec::new(),
            columns: 20,
            rows: 6,
            text: "$ one".into(),
        }]);
        let runs = |program: Option<PathBuf>| {
            let open = locked(&terminals.0.open)[&id].clone();
            locked(&open.state).waiting.as_mut().unwrap().program = program;
        };
        runs(Some(dir.path().join("gone")));
        assert!(terminals.view(id).is_err());
        runs(None);
        let view = terminals.view(id).unwrap();
        assert!(locked(&view.open.state).program.is_some());
        terminals.close(id);
    }

    #[test]
    fn a_title_that_is_the_place_of_a_program_becomes_its_name() {
        assert_eq!(short(r"C:\WINDOWS\system32\cmd.exe"), "cmd");
        assert_eq!(short(r"C:\WINDOWS\system32\cmd.exe - ping localhost"), "cmd - ping localhost");
        assert_eq!(short(r"C:\Program Files\PowerShell\7\pwsh.EXE"), "pwsh");
        assert_eq!(short(r"\\server\tools\build.exe"), "build");
        assert_eq!(short("C:/Tools/nu.exe"), "nu");
        // Whatever else a program calls itself stays.
        for kept in
            ["Windows PowerShell", "vim main.rs", "npm run dev", "cmd.exe", r"edit C:\notes\a.exe.txt", ""]
        {
            assert_eq!(short(kept), kept);
        }
    }
}
