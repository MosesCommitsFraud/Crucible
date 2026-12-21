//! Shuts this computer down or starts it again, when the user asks for it from another one.

use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

/// A system that takes longer than this to take the order did not take it.
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum System {
    Windows,
    Mac,
    Linux,
}

const HERE: System = if cfg!(windows) {
    System::Windows
} else if cfg!(target_os = "macos") {
    System::Mac
} else {
    System::Linux
};

/// The ways to ask, in the order they are tried: first as the user the daemon runs as, then with `sudo` if that may
/// be done without a password.
fn ways(system: System, restart: bool) -> Vec<(&'static str, Vec<&'static str>)> {
    match system {
        System::Windows => vec![("shutdown", vec![if restart { "/r" } else { "/s" }, "/t", "0"])],
        System::Mac => {
            let script = if restart {
                "tell application \"System Events\" to restart"
            } else {
                "tell application \"System Events\" to shut down"
            };
            let flag = if restart { "-r" } else { "-h" };
            vec![("osascript", vec!["-e", script]), ("sudo", vec!["-n", "shutdown", flag, "now"])]
        }
        System::Linux => {
            let how = if restart { "reboot" } else { "poweroff" };
            vec![("systemctl", vec![how]), ("sudo", vec!["-n", "systemctl", how])]
        }
    }
}

/// Fine once the system took the order on. Else what it said against it, by the last way that was tried.
pub async fn now(restart: bool) -> Result<(), String> {
    let mut said = String::new();
    for (program, arguments) in ways(HERE, restart) {
        let mut command = Command::new(program);
        command.args(&arguments).stdin(Stdio::null()).kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        match tokio::time::timeout(PATIENCE, command.output()).await {
            Ok(Ok(output)) if output.status.success() => return Ok(()),
            Ok(Ok(output)) => said = String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            Ok(Err(error)) => said = format!("{program}: {error}"),
            Err(_) => said = format!("{program} did not answer"),
        }
    }
    Err(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Nothing here runs a way. The test would shut down the computer it runs on.
    #[test]
    fn each_system_is_asked_in_its_own_words() {
        assert_eq!(ways(System::Windows, false), [("shutdown", vec!["/s", "/t", "0"])]);
        assert_eq!(ways(System::Windows, true), [("shutdown", vec!["/r", "/t", "0"])]);
        let linux = ways(System::Linux, true);
        assert_eq!(linux, [("systemctl", vec!["reboot"]), ("sudo", vec!["-n", "systemctl", "reboot"])]);
        let mac = ways(System::Mac, false);
        assert_eq!(mac[1], ("sudo", vec!["-n", "shutdown", "-h", "now"]));
        assert!(mac[0].1[1].ends_with("shut down"));
        // `sudo` never waits for a password that nobody can type.
        for system in [System::Windows, System::Mac, System::Linux] {
            for restart in [false, true] {
                let sudo = ways(system, restart).into_iter().filter(|(it, _)| *it == "sudo");
                assert!(sudo.into_iter().all(|(_, arguments)| arguments[0] == "-n"));
            }
        }
    }
}
