use std::time::Instant;

use super::*;

const PATIENCE: Duration = Duration::from_secs(20);

/// A terminal with what it has said so far.
struct Window {
    terminal: Option<Terminal>,
    events: mpsc::Receiver<Event>,
    said: String,
}

impl Window {
    fn open(program: &str, arguments: &[&str], folder: &std::path::Path) -> Self {
        let window = Self::silent(program, arguments, folder);
        // ConPTY waits for the answer to where the cursor is.
        if cfg!(windows) {
            window.terminal.as_ref().unwrap().write(b"\x1b[1;1R");
        }
        window
    }

    /// Nobody answers what the terminal asks.
    fn silent(program: &str, arguments: &[&str], folder: &std::path::Path) -> Self {
        let (report, events) = mpsc::channel();
        let spec = Spec {
            program: Some(program.into()),
            arguments: arguments.iter().map(|it| (*it).to_owned()).collect(),
            environment: Vec::new(),
            folder: folder.to_owned(),
            size: Size { columns: 80, rows: 24 },
        };
        let terminal = Terminal::open(&spec, move |it| drop(report.send(it))).unwrap();
        Self { terminal: Some(terminal), events, said: String::new() }
    }

    fn until(&mut self, text: &str) {
        let start = Instant::now();
        while !self.said.contains(text) {
            let left = PATIENCE.saturating_sub(start.elapsed());
            match self.events.recv_timeout(left) {
                Ok(Event::Output(bytes)) => self.said.push_str(&String::from_utf8_lossy(&bytes)),
                other => panic!("{other:?} instead of {text:?} after {:?}", self.said),
            }
        }
    }

    fn end(&mut self) -> Option<u32> {
        loop {
            match self.events.recv_timeout(PATIENCE).expect("it did not end") {
                Event::Output(bytes) => self.said.push_str(&String::from_utf8_lossy(&bytes)),
                Event::Ended(code) => return code,
            }
        }
    }
}

#[cfg(unix)]
fn shell(script: &str) -> Window {
    Window::open("/bin/sh", &["-c", script], std::path::Path::new("/"))
}

#[cfg(windows)]
#[test]
fn a_program_talks_and_ends_with_its_code() {
    let dir = tempfile::tempdir().unwrap();
    let mut window = Window::open("cmd.exe", &["/d", "/c", "echo ready& exit 3"], dir.path());
    assert_eq!(window.end(), Some(3));
    assert!(window.said.contains("ready"), "{:?}", window.said);
}

#[cfg(windows)]
#[test]
fn a_shell_listens_and_ends_when_its_terminal_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let mut window = Window::open("cmd.exe", &["/d"], dir.path());
    window.until(">");
    // What was typed is shown as well, but without the value.
    window.terminal.as_ref().unwrap().write(b"echo got-%OS%\r");
    window.until("got-Windows_NT");
    window.terminal.as_ref().unwrap().resize(Size { columns: 100, rows: 30 }).unwrap();
    drop(window.terminal.take());
    window.end();
}

/// The keys that a terminal in the window sends it for those of other shells.
#[cfg(windows)]
#[test]
fn the_old_shell_edits_its_line_with_its_own_keys() {
    let dir = tempfile::tempdir().unwrap();
    let mut window = Window::open("cmd.exe", &["/d"], dir.path());
    window.until(">");
    let (home, end, cut_before, cut_after) = ("\x1b[H", "\x1b[F", "\x1b[1;5H", "\x1b[1;5F");
    let typed = format!("junk{cut_before}ho a-%OS%-{home}ec{end}z b\x1b[D{cut_after}\r");
    window.terminal.as_ref().unwrap().write(typed.as_bytes());
    window.until("a-Windows_NT-z ");
    drop(window.terminal.take());
    window.end();
}

#[cfg(unix)]
#[test]
fn a_program_has_a_real_terminal_in_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let script = "test -t 0 && test -t 1 && echo \"$TERM in $(pwd -P)\"; stty size; read line; echo \"got $line\"; exit 3";
    let mut window = Window::open("/bin/sh", &["-c", script], dir.path());
    let folder = dir.path().canonicalize().unwrap();
    window.until(&format!("xterm-256color in {}", folder.display()));
    window.until("24 80");
    window.terminal.as_ref().unwrap().write(b"it\r");
    assert_eq!(window.end(), Some(3));
    assert!(window.said.contains("got it"), "{:?}", window.said);
}

#[cfg(unix)]
#[test]
fn a_new_size_reaches_the_program() {
    let mut window = shell("trap 'stty size; exit' WINCH; echo ready; while :; do sleep 0.05; done");
    window.until("ready");
    window.terminal.as_ref().unwrap().resize(Size { columns: 100, rows: 30 }).unwrap();
    window.until("30 100");
    window.end();
}

#[cfg(unix)]
#[test]
fn closing_ends_also_what_ignores_it() {
    for script in ["echo $$ ready; sleep 600", "trap '' HUP TERM; echo $$ ready; while :; do sleep 0.1; done"]
    {
        let mut window = shell(script);
        window.until("ready");
        let pid = window.said.split_whitespace().next().unwrap().to_owned();
        drop(window.terminal.take());
        window.end();
        let mut alive = std::process::Command::new("kill");
        alive.args(["-0", &pid]).stderr(std::process::Stdio::null());
        assert!(!alive.status().unwrap().success(), "{script}");
    }
}

#[cfg(unix)]
#[test]
fn something_left_running_does_not_hold_back_the_end() {
    let start = Instant::now();
    let mut window = shell("trap '' HUP; sleep 5 & echo bye");
    assert_eq!(window.end(), Some(0));
    assert!(window.said.contains("bye") && start.elapsed() < Duration::from_secs(4));
}

#[test]
fn a_terminal_can_be_closed_while_it_still_starts() {
    let dir = tempfile::tempdir().unwrap();
    let program = if cfg!(windows) { "cmd.exe" } else { "/bin/sh" };
    for wait in [0, 10, 300] {
        let mut window = Window::silent(program, &[], dir.path());
        std::thread::sleep(Duration::from_millis(wait));
        let start = Instant::now();
        drop(window.terminal.take());
        assert!(start.elapsed() < Duration::from_secs(2), "closing holds up whoever asks for it");
        window.end();
    }
}

#[test]
fn a_program_that_does_not_exist_is_an_error() {
    let spec = Spec {
        program: Some("/nowhere/to/be/found".into()),
        arguments: Vec::new(),
        environment: Vec::new(),
        folder: std::env::temp_dir(),
        size: Size { columns: 80, rows: 24 },
    };
    assert!(Terminal::open(&spec, |_| {}).is_err());
}
