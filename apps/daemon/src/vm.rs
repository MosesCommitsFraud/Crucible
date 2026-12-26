//! The virtual machines of this computer, through libvirt's `virsh`.

use std::process::Stdio;
use std::time::Duration;

use crucible_proto::{Vm, VmAct, VmState, Vms};
use tokio::process::Command;

/// Listing takes a moment. A libvirt that takes longer hangs.
const PATIENCE: Duration = Duration::from_secs(15);
/// Keeping the memory of a large machine takes its time.
const ACTING: Duration = Duration::from_secs(300);

/// The machines of the system, not those of the user the daemon runs as, unless libvirt is told otherwise.
fn uri() -> String {
    std::env::var("LIBVIRT_DEFAULT_URI").unwrap_or_else(|_| "qemu:///system".into())
}

/// What `virsh` printed, or what it said against it. `None` if it is not there.
async fn virsh(arguments: &[&str], patience: Duration) -> Option<Result<String, String>> {
    let uri = uri();
    let mut command = Command::new("virsh");
    command.arg("-c").arg(&uri).args(arguments).stdin(Stdio::null()).kill_on_drop(true);
    // Its states are compared.
    command.env("LC_ALL", "C");
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    match tokio::time::timeout(patience, command.output()).await {
        Ok(Ok(output)) if output.status.success() => {
            Some(Ok(String::from_utf8_lossy(&output.stdout).into_owned()))
        }
        Ok(Ok(output)) => {
            let said = String::from_utf8_lossy(&output.stderr);
            Some(Err(said.trim().trim_start_matches("error: ").to_owned()))
        }
        Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => None,
        Ok(Err(error)) => Some(Err(format!("virsh: {error}"))),
        Err(_) => Some(Err("virsh did not answer".into())),
    }
}

pub async fn all() -> Vms {
    let listed = match virsh(&["list", "--all"], PATIENCE).await {
        None => return Vms { libvirt: None },
        Some(Err(said)) => return Vms { libvirt: Some(Err(said)) },
        Some(Ok(listed)) => listed,
    };
    let mut vms = Vec::new();
    for (name, state) in machines(&listed) {
        let (cpus, memory) = match virsh(&["dominfo", &name], PATIENCE).await {
            Some(Ok(info)) => size(&info),
            _ => (0, 0),
        };
        let snapshots = match virsh(&["snapshot-list", &name], PATIENCE).await {
            Some(Ok(listed)) => snapshots(&listed),
            _ => Vec::new(),
        };
        let addresses = match virsh(&["domifaddr", &name], PATIENCE).await {
            Some(Ok(listed)) if state == VmState::Running => addresses(&listed),
            _ => Vec::new(),
        };
        vms.push(Vm { name, state, cpus, memory, snapshots, addresses });
    }
    Vms { libvirt: Some(Ok(vms)) }
}

/// Says why not, in libvirt's words.
pub async fn act(vm: &str, act: &VmAct) -> Result<(), String> {
    for name in [Some(vm), snapshot_of(act)].into_iter().flatten() {
        if !named(name) {
            return Err(format!("{name:?} is no name libvirt takes"));
        }
    }
    let arguments: Vec<&str> = match act {
        VmAct::Start => vec!["start", vm],
        VmAct::ShutDown => vec!["shutdown", vm],
        VmAct::Reboot => vec!["reboot", vm],
        VmAct::PowerOff => vec!["destroy", vm],
        VmAct::Snapshot { name } => vec!["snapshot-create-as", vm, "--name", name],
        VmAct::Revert { snapshot } => vec!["snapshot-revert", vm, "--snapshotname", snapshot],
        VmAct::DeleteSnapshot { snapshot } => vec!["snapshot-delete", vm, "--snapshotname", snapshot],
    };
    match virsh(&arguments, ACTING).await {
        Some(Ok(_)) => Ok(()),
        Some(Err(said)) => Err(said),
        None => Err("libvirt is not installed".into()),
    }
}

/// Where the screen of the machine listens on this computer.
pub async fn screen(vm: &str) -> Result<std::net::SocketAddr, String> {
    if !named(vm) {
        return Err(format!("{vm:?} is no name libvirt takes"));
    }
    match virsh(&["vncdisplay", vm], PATIENCE).await {
        Some(Ok(said)) => display(&said).ok_or_else(|| format!("{vm} has no screen over VNC")),
        Some(Err(said)) => Err(said),
        None => Err("libvirt is not installed".into()),
    }
}

/// From `virsh vncdisplay`: `127.0.0.1:0` or `:1`, the display above 5900. A screen that listens everywhere is
/// reached here too.
fn display(said: &str) -> Option<std::net::SocketAddr> {
    let said = said.lines().map(str::trim).find(|it| !it.is_empty())?;
    let (host, number) = said.rsplit_once(':')?;
    let port = 5900u16.checked_add(number.parse().ok()?)?;
    let host = host.trim_matches(['[', ']']);
    let ip = match host {
        "" | "0.0.0.0" | "localhost" => std::net::IpAddr::from([127, 0, 0, 1]),
        "::" => std::net::IpAddr::from(std::net::Ipv6Addr::LOCALHOST),
        host => host.parse().ok()?,
    };
    Some(std::net::SocketAddr::new(ip, port))
}

fn snapshot_of(act: &VmAct) -> Option<&str> {
    match act {
        VmAct::Snapshot { name } => Some(name),
        VmAct::Revert { snapshot } | VmAct::DeleteSnapshot { snapshot } => Some(snapshot),
        _ => None,
    }
}

/// Nothing that `virsh` would take for an option, and nothing unprintable.
fn named(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('-') && name.len() <= 200 && !name.chars().any(char::is_control)
}

/// The rows below the line of dashes.
fn rows(table: &str) -> impl Iterator<Item = &str> {
    table
        .lines()
        .skip_while(|it| !it.trim_start().starts_with("---"))
        .skip(1)
        .filter(|it| !it.trim().is_empty())
}

/// The columns of a row. Names may have spaces, so columns are apart by more than one, unless one is too long for that.
fn columns(row: &str) -> Vec<String> {
    let wide: Vec<_> = row.split("  ").map(str::trim).filter(|it| !it.is_empty()).collect();
    if wide.len() > 2 {
        return wide.into_iter().map(str::to_owned).collect();
    }
    row.split_whitespace().map(str::to_owned).collect()
}

/// From `virsh list --all`: ` 1    builder   running` or ` -    win11     shut off`.
fn machines(table: &str) -> Vec<(String, VmState)> {
    rows(table)
        .filter_map(|row| {
            let columns = columns(row);
            let name = columns.get(1)?.clone();
            let state = match columns[2..].join(" ").as_str() {
                "running" | "idle" => VmState::Running,
                "paused" | "pmsuspended" => VmState::Paused,
                "shut off" => VmState::Off,
                _ => VmState::Other,
            };
            Some((name, state))
        })
        .collect()
}

/// From `virsh dominfo`: the processors and the most memory, in bytes.
fn size(info: &str) -> (u32, u64) {
    let field = |name: &str| {
        info.lines()
            .find_map(|it| it.strip_prefix(name))
            .map(|it| it.trim_start_matches(':').trim().to_owned())
    };
    let cpus = field("CPU(s)").and_then(|it| it.parse().ok()).unwrap_or(0);
    let memory = field("Max memory")
        .and_then(|it| it.split_whitespace().next().and_then(|it| it.parse::<u64>().ok()))
        .map_or(0, |kib| kib * 1024);
    (cpus, memory)
}

/// From `virsh domifaddr`: ` vnet0  52:54:00:aa:bb:cc  ipv4  192.168.122.5/24`, without the length of the prefix.
fn addresses(table: &str) -> Vec<String> {
    let mut found: Vec<(bool, String)> = rows(table)
        .filter_map(|row| {
            let words: Vec<&str> = row.split_whitespace().collect();
            let (protocol, address) = (words.get(words.len().checked_sub(2)?)?, words.last()?);
            let address = address.split('/').next()?;
            address.parse::<std::net::IpAddr>().ok()?;
            Some((*protocol != "ipv4", address.to_owned()))
        })
        .collect();
    found.sort();
    found.dedup();
    found.into_iter().map(|(_, it)| it).collect()
}

/// From `virsh snapshot-list`, oldest first: ` clean   2024-01-01 10:00:00 +0100   shutoff`.
fn snapshots(table: &str) -> Vec<String> {
    let mut all: Vec<(String, String)> = rows(table)
        .filter_map(|row| {
            let columns = columns(row);
            let made = columns.get(1..).map(|it| it.join(" ")).unwrap_or_default();
            Some((made, columns.into_iter().next()?))
        })
        .collect();
    all.sort();
    all.into_iter().map(|(_, name)| name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_virsh_prints_is_read() {
        let listed = " Id   Name      State\n--------------------------\n 1    builder   running\n -    win11     shut off\n 3    db        paused\n\n";
        let found = machines(listed);
        assert_eq!(
            found,
            [
                ("builder".into(), VmState::Running),
                ("win11".into(), VmState::Off),
                ("db".into(), VmState::Paused)
            ]
        );
        let listed = " Id   Name         State\n-----------------------------\n 12   Windows 11   running\n -    my old pc    shut off\n 3    a-name-too-long-for-its-column shut off\n";
        let found: Vec<_> = machines(listed);
        assert_eq!(found[0], ("Windows 11".into(), VmState::Running));
        assert_eq!(found[1], ("my old pc".into(), VmState::Off));
        assert_eq!(found[2], ("a-name-too-long-for-its-column".into(), VmState::Off));
        assert!(machines(" Id   Name   State\n----------------------\n\n").is_empty());
        let info = "Id:             1\nName:           builder\nOS Type:        hvm\nState:          running\nCPU(s):         4\nMax memory:     8388608 KiB\nUsed memory:    8388608 KiB\n";
        assert_eq!(size(info), (4, 8 * 1024 * 1024 * 1024));
        assert_eq!(size("Name: x\n"), (0, 0));
        let listed = " Name     Creation Time               State\n---------------------------------------------------\n updated  2024-03-01 10:00:00 +0100   running\n clean    2024-01-01 10:00:00 +0100   shutoff\n";
        assert_eq!(snapshots(listed), ["clean", "updated"]);
        let listed = " Name          Creation Time               State\n-----------------------------\n before 11     2024-03-01 10:00:00 +0100   running\n all is well   2024-01-01 10:00:00 +0100   shutoff\n";
        assert_eq!(snapshots(listed), ["all is well", "before 11"]);
        let listed = " Name       MAC address          Protocol     Address\n-------------------------------------------------------\n vnet0      52:54:00:aa:bb:cc    ipv6         fe80::1/64\n vnet0      52:54:00:aa:bb:cc    ipv4         192.168.122.5/24\n";
        assert_eq!(addresses(listed), ["192.168.122.5", "fe80::1"]);
        assert!(addresses(" Name MAC address Protocol Address\n----\n\n").is_empty());
    }

    #[test]
    fn the_screen_is_found_where_libvirt_says() {
        assert_eq!(display("127.0.0.1:0\n\n"), Some("127.0.0.1:5900".parse().unwrap()));
        assert_eq!(display(":3"), Some("127.0.0.1:5903".parse().unwrap()));
        assert_eq!(display("[::]:1"), Some("[::1]:5901".parse().unwrap()));
        assert_eq!(display("192.168.122.1:2"), Some("192.168.122.1:5902".parse().unwrap()));
        assert_eq!(display(""), None);
        assert_eq!(display("no screen"), None);
    }

    #[test]
    fn nothing_is_passed_that_virsh_takes_for_an_option() {
        assert!(named("builder") && named("Windows 11"));
        assert!(!named("") && !named("--all") && !named("a\nb"));
    }

    #[tokio::test]
    async fn a_name_is_checked_before_virsh_is_asked() {
        let act = VmAct::Revert { snapshot: "--force".into() };
        assert!(super::act("builder", &act).await.unwrap_err().contains("--force"));
    }
}
