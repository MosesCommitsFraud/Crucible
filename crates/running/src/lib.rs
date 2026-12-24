//! Which programs an agent has started that listen for connections, and ending them. They are told by a variable
//! that everything an agent starts inherits, because a server often outlives the shell it came from.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use anyhow::{Result, bail};
use listeners::SocketState;
use sysinfo::{Pid, Process, ProcessRefreshKind, ProcessesToUpdate, Signal, System, UpdateKind};

/// The variable and what it says.
pub type Mark<'a> = (&'a str, &'a str);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub pid: u32,
    pub name: String,
    pub ports: Vec<u16>,
    /// In seconds since 1970.
    pub since: u64,
}

/// The programs with this mark, the oldest first. Agents themselves may listen too, which nobody needs to know:
/// they are children of this process, or have a name in `agents`.
pub fn listening(mark: Mark, agents: &[&str]) -> Result<Vec<Program>> {
    let mut found = listeners::get_all().map_err(|error| anyhow::anyhow!("{error}"))?;
    // Connections to somewhere else are among them, too.
    found.retain(|it| it.state == SocketState::Listen);
    let pids: BTreeSet<u32> = found.iter().map(|it| it.process.pid).collect();
    let pids: Vec<Pid> = pids.into_iter().map(Pid::from_u32).collect();
    let system = look_at(&pids)?;
    let own = Pid::from_u32(std::process::id());
    let mut programs: Vec<Program> = pids
        .iter()
        .filter_map(|pid| system.process(*pid))
        .filter(|it| carries(it, mark) && it.parent() != Some(own))
        .map(|it| {
            let ports = found.iter().filter(|other| other.process.pid == it.pid().as_u32());
            let ports: BTreeSet<u16> = ports.map(|it| it.socket.port()).collect();
            let name = it.name().to_string_lossy();
            let name = Path::new(&*name).file_stem().unwrap_or_default().to_string_lossy().into_owned();
            Program {
                pid: it.pid().as_u32(),
                name,
                ports: ports.into_iter().collect(),
                since: it.start_time(),
            }
        })
        .filter(|it| !agents.contains(&it.name.as_str()))
        .collect();
    programs.sort_by_key(|it| (it.since, it.pid));
    Ok(programs)
}

/// What became of the process with a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    Same,
    Gone,
    /// Its number belongs to a process that began at another time or has no such mark.
    Another,
}

/// Asks a program to end, if it is still the one that was found. Windows knows no asking, it ends there at once.
pub fn end(mark: Mark, pid: u32, since: u64) -> Result<bool> {
    let pid = Pid::from_u32(pid);
    let mut system = System::new()?;
    let now = until_sure(pid, || {
        system = look_at(&[pid])?;
        Ok(judge(&system, pid, mark, |began| began == since))
    })?;
    let found = system.process(pid).filter(|_| now == Now::Same);
    Ok(found.is_some_and(|it| it.kill_with(Signal::Term).unwrap_or_else(|| it.kill())))
}

/// Whether this process has the mark and began at about `since`, so that it is not another one with its old number.
pub fn is_still(mark: Mark, pid: u32, since: u64) -> Result<Now> {
    const ABOUT: u64 = 10;
    let pid = Pid::from_u32(pid);
    until_sure(pid, || Ok(judge(&look_at(&[pid])?, pid, mark, |began| began.abs_diff(since) <= ABOUT)))
}

/// What one look says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seen {
    Sure(Now),
    Unmarked,
    /// Nothing of its environment could be read, which `sysinfo` does not call an error.
    Unread,
}

fn judge(system: &System, pid: Pid, mark: Mark, began: impl Fn(u64) -> bool) -> Seen {
    match system.process(pid) {
        None => Seen::Sure(Now::Gone),
        Some(it) if !began(it.start_time()) => Seen::Sure(Now::Another),
        Some(it) if carries(it, mark) => Seen::Sure(Now::Same),
        Some(it) if it.environ().is_empty() => Seen::Unread,
        Some(_) => Seen::Unmarked,
    }
}

/// Looks again at a process that seems to have no mark. Windows moves the environment of a process while it starts,
/// and about one look in 1700 then finds none or only a part of it.
fn until_sure(pid: Pid, mut look: impl FnMut() -> Result<Seen>) -> Result<Now> {
    const WAITS: [u64; 4] = [5, 20, 50, 100];
    let mut seen = look()?;
    for wait in WAITS {
        if let Seen::Sure(now) = seen {
            return Ok(now);
        }
        std::thread::sleep(Duration::from_millis(wait));
        seen = look()?;
    }
    match seen {
        Seen::Sure(now) => Ok(now),
        Seen::Unmarked => Ok(Now::Another),
        Seen::Unread => bail!("the environment of process {pid} cannot be read"),
    }
}

fn look_at(pids: &[Pid]) -> Result<System> {
    let mut system = System::new()?;
    let what = ProcessRefreshKind::nothing().with_environ(UpdateKind::Always);
    system.refresh_processes_specifics(ProcessesToUpdate::Some(pids), true, what);
    Ok(system)
}

fn carries(process: &Process, (name, value): Mark) -> bool {
    let is_it = |it: &str| it.split_once('=').is_some_and(|it| it.0 == name && it.1 == value);
    process.environ().iter().any(|it| it.to_str().is_some_and(is_it))
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::process::{Command, Stdio};

    use super::*;

    const NAME: &str = "CRUCIBLE_TEST_MARK";

    /// Not a test, but the program the others look for: this binary once more.
    #[test]
    fn serve() {
        if std::env::var_os("CRUCIBLE_TEST_SERVES").is_none() {
            return;
        }
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        println!("\nport {}", listener.local_addr().unwrap().port());
        // Until the test lets go, also if it fails.
        let _ = std::io::stdin().read(&mut [0]);
    }

    #[test]
    fn a_marked_server_is_found_and_ended_also_without_the_shell_it_came_from() {
        let value = format!("{}-{}", std::process::id(), line!());
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["tests::serve", "--exact", "--nocapture", "--test-threads=1"]);
        command.env("CRUCIBLE_TEST_SERVES", "1").env(NAME, &value);
        let mut server = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let said = BufReader::new(server.stdout.take().unwrap()).lines();
        let port = said.map_while(Result::ok).find_map(|it| it.strip_prefix("port ")?.parse().ok());
        let port: u16 = port.expect("it says its port");

        // Its parent is this process, as that of an agent would be.
        assert_eq!(listening((NAME, &value), &[]).unwrap(), []);
        let pid = server.id();
        let system = look_at(&[Pid::from_u32(pid)]).unwrap();
        let process = system.process(Pid::from_u32(pid)).unwrap();
        assert!(carries(process, (NAME, &value)) && !carries(process, (NAME, "another")));
        let found = listeners::get_all().unwrap();
        assert!(found.iter().any(|it| it.process.pid == pid && it.socket.port() == port));

        let since = process.start_time();
        let still = |value: &str, since| is_still((NAME, value), pid, since).unwrap();
        assert_eq!(still(&value, since + 1), Now::Same);
        assert_eq!(still("another", since), Now::Another);
        assert_eq!(still(&value, since + 60), Now::Another);
        let end = |value: &str, since| end((NAME, value), pid, since).unwrap();
        assert!(!end("another", since));
        assert!(!end(&value, since + 1));
        assert!(end(&value, since));
        server.wait().unwrap();
        assert!(!end(&value, since));
    }

    #[test]
    fn a_process_that_seems_unmarked_is_looked_at_again() {
        let pid = Pid::from_u32(1);
        let say = |seen: &[Seen]| {
            let mut seen = seen.iter().copied();
            let said = until_sure(pid, || Ok(seen.next().expect("no look too many")));
            (said.ok(), seen.count())
        };
        let same = Seen::Sure(Now::Same);
        assert_eq!(say(&[Seen::Unread, Seen::Unmarked, same, Seen::Unread]), (Some(Now::Same), 1));
        assert_eq!(say(&[Seen::Sure(Now::Gone), same]), (Some(Now::Gone), 1));
        assert_eq!(say(&[Seen::Unmarked; 5]), (Some(Now::Another), 0));
        // Nobody knows whose it is, which is not the same as knowing that it is another one.
        assert_eq!(say(&[Seen::Unread; 5]), (None, 0));
    }
}
