//! Keeps the computer from going to sleep while an agent works. A program of the system holds it awake, and lets go
//! of it when it ends. It ends by itself if the daemon goes away.

use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;
use tokio::sync::watch;
use tokio::time::{sleep, timeout};

/// No computer falls asleep this fast, and many turns are over by then.
const FIRST: Duration = Duration::from_secs(10);
/// One turn often follows another, and the computer is not to fall asleep in between.
const GRACE: Duration = Duration::from_secs(60);
/// How long until it is tried again where it did not work, at first and at most.
const AGAIN: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(10 * 60)];

/// The same flags as a film in a player, set by the program that then waits for the end of its input.
const WINDOWS: &str = "$t = Add-Type -Name Power -Namespace Crucible -PassThru -MemberDefinition \
    '[DllImport(\"kernel32.dll\")] public static extern uint SetThreadExecutionState(uint f);'; \
    [void]$t::SetThreadExecutionState([uint32]2147483649); [void][Console]::In.ReadToEnd()";

pub struct Awake(watch::Sender<bool>);

impl Awake {
    pub fn new() -> Self {
        Self::with(program, FIRST, GRACE)
    }

    fn with(program: fn() -> Command, first: Duration, grace: Duration) -> Self {
        let (wanted, told) = watch::channel(false);
        tokio::spawn(keep(told, program, (first, grace)));
        Self(wanted)
    }

    pub fn want(&self, wanted: bool) {
        self.0.send_if_modified(|it| std::mem::replace(it, wanted) != wanted);
    }
}

async fn keep(
    mut told: watch::Receiver<bool>,
    program: fn() -> Command,
    (first, grace): (Duration, Duration),
) {
    loop {
        if told.wait_for(|it| *it).await.is_err() {
            return;
        }
        match timeout(first, told.wait_for(|it| !*it)).await {
            Ok(Ok(_)) => continue,
            Ok(Err(_)) => return,
            Err(_) => {}
        }
        let holds = hold(program);
        tokio::pin!(holds);
        loop {
            tokio::select! {
                () = &mut holds => {}
                over = told.wait_for(|it| !*it) => {
                    if over.is_err() {
                        return;
                    }
                }
            }
            // A new turn within that time keeps it.
            let again = tokio::select! {
                () = &mut holds => false,
                again = timeout(grace, told.wait_for(|it| *it)) => matches!(again, Ok(Ok(_))),
            };
            if !again {
                break;
            }
        }
        // Leaving here ends the program.
    }
}

/// Runs the program for as long as this is polled, and starts it again if it ends.
async fn hold(program: fn() -> Command) {
    let [mut pause, longest] = AGAIN;
    loop {
        let mut command = program();
        command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
        crucible_agent::process::quiet(command.as_std_mut());
        match command.spawn() {
            Ok(mut child) => {
                log::info!("the computer stays awake");
                // Its input stays open as long as the daemon lives.
                let input = child.stdin.take();
                let status = child.wait().await;
                drop(input);
                log::warn!("nothing keeps the computer awake any more: {status:?}");
            }
            Err(error) => log::warn!("the computer cannot be kept awake: {error}"),
        }
        sleep(pause).await;
        pause = (pause * 2).min(longest);
    }
}

fn program() -> Command {
    if cfg!(windows) || in_windows() {
        let mut command = Command::new("powershell.exe");
        command.args(["-NoProfile", "-NonInteractive", "-Command", WINDOWS]);
        command
    } else if cfg!(target_os = "macos") {
        let mut command = Command::new("caffeinate");
        command.args(["-i", "-w", &std::process::id().to_string()]);
        command
    } else {
        let mut command = Command::new("systemd-inhibit");
        command.args(["--what=sleep", "--who=Crucible", "--why=Agents are working", "--mode=block", "cat"]);
        command
    }
}

/// Linux inside Windows cannot keep Windows awake by itself.
fn in_windows() -> bool {
    cfg!(target_os = "linux")
        && std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .is_ok_and(|it| it.to_lowercase().contains("microsoft"))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    static STARTS: AtomicUsize = AtomicUsize::new(0);

    /// Every system has this one, and it waits for the end of its input.
    fn waits() -> Command {
        STARTS.fetch_add(1, Ordering::SeqCst);
        Command::new("sort")
    }

    #[tokio::test]
    async fn the_computer_is_held_from_turn_to_turn() {
        let short = Duration::from_millis(20);
        let long = Duration::from_millis(400);
        let awake = Awake::with(waits, short * 5, long);
        let starts = || STARTS.load(Ordering::SeqCst);
        awake.want(true);
        sleep(short).await;
        awake.want(false);
        sleep(long).await;
        assert_eq!(starts(), 0, "a turn that is over at once needs nothing");

        awake.want(true);
        sleep(long).await;
        assert_eq!(starts(), 1);
        awake.want(false);
        sleep(short).await;
        awake.want(true);
        sleep(long * 2).await;
        assert_eq!(starts(), 1, "the next turn came soon");
        awake.want(false);
        sleep(long * 2).await;
        awake.want(true);
        sleep(long).await;
        assert_eq!(starts(), 2, "it was let go of in between");
    }
}
