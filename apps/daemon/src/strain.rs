//! Whether work on this computer waits for memory, processors, the drives or room on them. The limits and when a
//! warning ends follow T3 Code, see THIRD_PARTY_NOTICES.md.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use crucible_proto::strain::{Need, Short, Strain};
use crucible_proto::{Load, Time};
use sysinfo::System;

/// It ends only well below where it began, so that it does not flicker.
const ENDS: f64 = 0.4;
/// Work waits for processors only while hardly any of them is idle.
const IDLE: f64 = 0.1;
/// Waiting for memory only counts while hardly any is left.
const MEMORY: f64 = 0.1;
const GB: u64 = 1 << 30;
/// Whether it was over in between is not known after nobody looked for this long.
const GAP: Time = 3 * 60_000;
/// How long a program of the system may take. On a computer that is short of memory it may never start.
const PATIENCE: Duration = Duration::from_secs(1);

/// What was seen last, and when.
static LAST: Mutex<Option<(Strain, Time)>> = Mutex::new(None);

/// What the system says. What it does not say stays as it was.
#[derive(Clone, Copy, Debug, Default)]
struct Signs {
    /// In percent, how much of the time some or all work waited for memory, of late.
    memory_some: Option<f64>,
    memory_all: Option<f64>,
    /// How much of the memory can be had, from 0 to 1.
    available: Option<f64>,
    /// What macOS says: 1 is usual, 2 a warning and 4 the worst.
    level: Option<u8>,
    cpu_some: Option<f64>,
    io_all: Option<f64>,
    /// How much work there is for each processor.
    queue: Option<f64>,
    /// From 0 to 1.
    idle: f64,
    free: u64,
    total: u64,
}

pub async fn now(load: &Load, now: Time) -> Strain {
    let signs = Signs {
        available: (load.memory_total > 0).then(|| 1.0 - load.memory_used as f64 / load.memory_total as f64),
        idle: 1.0 - f64::from(load.cpu) / 100.0,
        free: load.disk_free,
        total: load.disk_total,
        ..read().await
    };
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let strain = next(last.as_ref(), &signs, now);
    *last = Some((strain.clone(), now));
    strain
}

async fn read() -> Signs {
    if cfg!(target_os = "linux") {
        let read = |what: &str| std::fs::read_to_string(format!("/proc/pressure/{what}")).unwrap_or_default();
        let (memory, cpu, io) = (read("memory"), read("cpu"), read("io"));
        let signs = Signs {
            memory_some: waited(&memory, "some", "avg10"),
            memory_all: waited(&memory, "full", "avg10"),
            // A minute, so that the start of a build is not too much work.
            cpu_some: waited(&cpu, "some", "avg60"),
            io_all: waited(&io, "full", "avg60"),
            ..Signs::default()
        };
        return Signs { queue: signs.cpu_some.is_none().then(queue).flatten(), ..signs };
    }
    if cfg!(target_os = "macos") {
        let mut command = tokio::process::Command::new("sysctl");
        command.args(["-n", "kern.memorystatus_vm_pressure_level"]).kill_on_drop(true);
        let said = tokio::time::timeout(PATIENCE, command.output()).await;
        let level = said.ok().and_then(Result::ok).and_then(|it| String::from_utf8(it.stdout).ok());
        let level = level.and_then(|it| it.trim().parse().ok());
        return Signs { level, queue: queue(), ..Signs::default() };
    }
    // Windows says nothing of the kind.
    Signs::default()
}

fn queue() -> Option<f64> {
    let processors = std::thread::available_parallelism().map_or(1, usize::from);
    System::load_average().ok().map(|it| it.one / processors as f64)
}

/// One number of a file such as `/proc/pressure/cpu`: `some avg10=0.00 avg60=1.25 avg300=0.40 total=12345`.
fn waited(file: &str, line: &str, over: &str) -> Option<f64> {
    let line = file.lines().find_map(|it| it.strip_prefix(line)?.strip_prefix(' '))?;
    line.split(' ').find_map(|it| it.strip_prefix(over)?.strip_prefix('=')?.parse().ok())
}

fn grade(before: Short, value: Option<f64>, somewhat: f64, badly: f64) -> Short {
    let Some(value) = value else { return Short::No };
    let holds = |at: Short, limit: f64| value >= if before >= at { limit * ENDS } else { limit };
    if holds(Short::Badly, badly) {
        Short::Badly
    } else if holds(Short::Somewhat, somewhat) {
        Short::Somewhat
    } else {
        Short::No
    }
}

/// Work also waits for other reasons, so it counts only while the processors are nearly all busy.
fn while_busy(before: Short, short: Short, idle: f64) -> Short {
    let busy = |at: Short| idle < if before >= at { IDLE / ENDS } else { IDLE };
    match short {
        Short::Badly if busy(Short::Badly) => Short::Badly,
        Short::Badly | Short::Somewhat if busy(Short::Somewhat) => Short::Somewhat,
        _ => Short::No,
    }
}

fn room(before: Short, free: u64, total: u64) -> Short {
    let below = |at: Short, limit: u64| free < if before >= at { limit / 4 * 5 } else { limit };
    if total == 0 {
        Short::No
    } else if below(Short::Badly, (5 * GB).min(total / 20)) {
        Short::Badly
    } else if below(Short::Somewhat, (20 * GB).min(total / 20 * 3)) {
        Short::Somewhat
    } else {
        Short::No
    }
}

fn next(last: Option<&(Strain, Time)>, signs: &Signs, now: Time) -> Strain {
    let calm = Strain::default();
    let last = last.filter(|(_, at)| now.saturating_sub(*at) <= GAP).map(|it| &it.0);
    let before = last.unwrap_or(&calm);
    let little = signs.available.is_none_or(|it| it < MEMORY);
    let waits = |value: Option<f64>| value.filter(|_| little);
    let said = match signs.level {
        Some(4..) => Short::Badly,
        Some(2..) => Short::Somewhat,
        _ => Short::No,
    };
    let memory = grade(before.memory, waits(signs.memory_some), 10.0, f64::INFINITY)
        .max(grade(before.memory, waits(signs.memory_all), 2.0, 10.0))
        .max(said);
    let cpu = match signs.cpu_some {
        Some(_) => grade(before.cpu, signs.cpu_some, 25.0, 60.0),
        None => grade(before.cpu, signs.queue, 1.5, 3.0),
    };
    let mut strain = Strain {
        memory,
        disk: room(before.disk, signs.free, signs.total),
        cpu: while_busy(before.cpu, cpu, signs.idle),
        io: grade(before.io, signs.io_all, 10.0, 30.0),
        since: Default::default(),
    };
    // macOS counts what the agents use as memory of the window, and says so itself.
    let told = |it: &Need| !(*it == Need::Memory && signs.level.is_some());
    strain.since = Need::ALL
        .into_iter()
        .filter(|it| strain.of(*it) == Short::Badly && told(it))
        .map(|it| (it, before.since.get(&it).copied().unwrap_or(now)))
        .collect();
    strain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(signs: Signs) -> Strain {
        next(None, &signs, 1)
    }

    fn roomy() -> Signs {
        Signs { idle: 0.9, free: 500 * GB, total: 1000 * GB, ..Signs::default() }
    }

    #[test]
    fn linux_says_how_much_work_waits() {
        let file =
            "some avg10=1.50 avg60=62.25 avg300=0.40 total=12\nfull avg10=0.00 avg60=3.00 avg300=0 total=1\n";
        assert_eq!(waited(file, "some", "avg60"), Some(62.25));
        assert_eq!(waited(file, "full", "avg10"), Some(0.0));
        assert_eq!(waited("", "full", "avg10"), None);
    }

    #[test]
    fn a_full_drive_is_told_until_there_is_clearly_more_room() {
        let free = |free: u64| Signs { free, ..roomy() };
        assert!(at(roomy()).is_calm());
        assert_eq!(at(free(15 * GB)).disk, Short::Somewhat);
        let full = at(free(4 * GB));
        assert_eq!((full.disk, full.since.get(&Need::Disk)), (Short::Badly, Some(&1)));
        // It goes on until there is more room than where it began.
        let still = next(Some(&(full.clone(), 1)), &free(6 * GB), 1000);
        assert_eq!((still.disk, still.since.get(&Need::Disk)), (Short::Badly, Some(&1)));
        let better = next(Some(&(full.clone(), 1)), &free(7 * GB), 1000);
        assert_eq!(better.disk, Short::Somewhat);
        assert!(better.since.is_empty());
        // Nobody looked for a while.
        let later = next(Some(&(full, 1)), &free(4 * GB), GAP + 2);
        assert_eq!(later.since.get(&Need::Disk), Some(&(GAP + 2)));
        // On a small drive less is enough.
        assert!(at(Signs { free: 10 * GB, total: 40 * GB, ..roomy() }).is_calm());
        assert!(at(Signs { free: 0, total: 0, ..roomy() }).is_calm());
    }

    #[test]
    fn a_busy_computer_is_not_one_that_is_short_of_something() {
        // Work waits, but not for the processors.
        assert_eq!(at(Signs { cpu_some: Some(80.0), idle: 0.5, ..roomy() }).cpu, Short::No);
        assert_eq!(at(Signs { cpu_some: Some(80.0), idle: 0.02, ..roomy() }).cpu, Short::Badly);
        assert_eq!(at(Signs { queue: Some(2.0), idle: 0.02, ..roomy() }).cpu, Short::Somewhat);
        // There is memory left, so the work of something else waits for its own share of it.
        let waits = Signs { memory_all: Some(20.0), available: Some(0.5), ..roomy() };
        assert_eq!(at(waits).memory, Short::No);
        assert_eq!(at(Signs { available: Some(0.05), ..waits }).memory, Short::Badly);
        // It is shown, but macOS warns by itself.
        let mac = at(Signs { level: Some(4), ..roomy() });
        assert!(mac.memory == Short::Badly && mac.since.is_empty());
        assert_eq!(at(Signs { io_all: Some(12.0), ..roomy() }).io, Short::Somewhat);
    }
}
