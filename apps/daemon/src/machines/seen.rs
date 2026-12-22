//! What a machine answered, as [`super::ways::look`] asked it: one line for each thing, `about|value|…`.

use std::collections::{BTreeMap, HashMap};

use crucible_proto::machine::{CardUsed, FoundScreen, HostSeen, Machine, Used, VmRuns, VmSeen};

const MIB: u64 = 1024 * 1024;

/// What was read out of one answer.
#[derive(Debug, Default, PartialEq)]
pub struct Read {
    pub host: HostSeen,
    /// Why there are no virtual machines to see.
    pub no_libvirt: Option<String>,
    pub vms: Vec<VmSeen>,
}

fn number<T: std::str::FromStr>(it: Option<&&str>) -> Option<T> {
    it?.trim().parse().ok()
}

/// A share as the programs print it, which is never more than all.
fn percent(it: Option<&&str>) -> Option<f32> {
    number::<f32>(it).filter(|it| it.is_finite()).map(|it| it.clamp(0.0, 100.0))
}

/// What is in use, from the lines of a machine or of a guest.
pub fn used(said: &str) -> Used {
    let mut used = Used::default();
    for line in said.lines() {
        let fields: Vec<&str> = line.trim_end().split('|').collect();
        match fields[0] {
            "cpu" => (used.cpus, used.cpu) = (number(fields.get(1)), percent(fields.get(2))),
            "mem" => (used.memory, used.memory_free) = (number(fields.get(1)), number(fields.get(2))),
            "disk" => (used.disk, used.disk_free) = (number(fields.get(1)), number(fields.get(2))),
            "amd" => used.cards.push(CardUsed {
                name: "AMD GPU".into(),
                busy: percent(fields.get(1)),
                memory_used: number(fields.get(2)),
                memory: number(fields.get(3)),
                warm: None,
            }),
            "nvidia" => {
                let all = fields[1..].join("|");
                let fields: Vec<&str> = all.split(',').collect();
                let mib = |at| number::<u64>(fields.get(at)).map(|it| it * MIB);
                used.cards.push(CardUsed {
                    name: fields[0].trim().to_owned(),
                    busy: percent(fields.get(1)),
                    memory_used: mib(2),
                    memory: mib(3),
                    warm: number(fields.get(4)),
                });
            }
            _ => {}
        }
    }
    used
}

/// The ports of VNC servers, the lowest first.
pub fn screens(said: &str) -> Vec<u16> {
    let mut ports: Vec<u16> =
        said.lines().filter_map(|it| it.trim().strip_prefix("vnc|")?.parse().ok()).collect();
    ports.sort_unstable();
    ports
}

fn runs(it: &str) -> VmRuns {
    match it.trim().to_lowercase().as_str() {
        "running" | "idle" | "blocked" => VmRuns::Running,
        "paused" => VmRuns::Paused,
        "shut off" => VmRuns::Off,
        "in shutdown" | "dying" => VmRuns::Stopping,
        "crashed" => VmRuns::Crashed,
        "pmsuspended" => VmRuns::Asleep,
        _ => VmRuns::Unknown,
    }
}

/// Host and port in what `virsh domdisplay` says, `vnc://127.0.0.1:0`: the display above 5900. One that listens
/// everywhere is reached on the machine itself.
pub fn display(said: &str) -> Option<(String, u16)> {
    let said = said.lines().find_map(|it| it.trim().strip_prefix("vnc://"))?;
    let (host, rest) = match said.strip_prefix('[').and_then(|it| it.split_once(']')) {
        Some((host, rest)) => (format!("[{host}]"), rest.strip_prefix(':')?),
        None => said.split_once(':').map(|(host, rest)| (host.to_owned(), rest))?,
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let port = 5900u16.checked_add(digits.parse().ok()?)?;
    let host = if matches!(host.as_str(), "" | "0.0.0.0" | "[::]" | "localhost") {
        "127.0.0.1".to_owned()
    } else {
        host
    };
    let fine = host.bytes().all(|it| it.is_ascii_alphanumeric() || b".-:[]".contains(&it));
    (fine && !host.starts_with('-')).then_some((host, port))
}

/// It ends up in a call of `ssh`, so it has to be one.
pub fn address(said: &str) -> Option<String> {
    let said = said.trim();
    said.parse::<std::net::Ipv4Addr>().is_ok().then(|| said.to_owned())
}

/// Processors and memory of each virtual machine that runs, from two looks at them.
fn domains(said: &str) -> HashMap<String, Used> {
    let mut times = [None::<f64>; 2];
    let mut samples: [HashMap<String, HashMap<&str, f64>>; 2] = Default::default();
    let mut now: [Option<String>; 2] = Default::default();
    for line in said.lines() {
        let mut fields = line.trim_end().splitn(3, '|');
        let (Some(about), Some(at), Some(rest)) = (fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        let Some(at) = at.parse::<usize>().ok().filter(|it| *it < 2) else { continue };
        match about {
            "domtime" => times[at] = rest.trim().parse().ok(),
            "dom" => {
                if let Some(name) = rest.strip_prefix("Domain: '").and_then(|it| it.strip_suffix('\'')) {
                    now[at] = Some(name.to_owned());
                    samples[at].insert(name.to_owned(), HashMap::new());
                } else if let (Some(name), Some((field, value))) = (&now[at], rest.split_once('='))
                    && let (Some(sample), Ok(value)) = (samples[at].get_mut(name), value.trim().parse())
                {
                    sample.insert(field, value);
                }
            }
            _ => {}
        }
    }
    let past = times[0].zip(times[1]).map(|(from, to)| to - from).filter(|it| *it > 0.0);
    let [before, after] = samples;
    let of = |(name, now): (String, HashMap<&str, f64>)| {
        let cpus = now.get("vcpu.current").copied().filter(|it| *it >= 1.0);
        let then = before.get(&name).and_then(|it| it.get("cpu.time"));
        let spent = now.get("cpu.time").zip(then).map(|(now, then)| now - then);
        let cpu = spent.zip(past).zip(cpus).map(|((spent, past), cpus)| spent / past / cpus * 100.0);
        let free = now.get("balloon.usable").or(now.get("balloon.unused"));
        let bytes = |kib: Option<&f64>| kib.map(|it| *it as u64 * 1024);
        let used = Used {
            cpus: cpus.map(|it| it as u32),
            cpu: cpu.map(|it| it.clamp(0.0, 100.0) as f32),
            memory: bytes(now.get("balloon.current")),
            memory_free: bytes(free),
            ..Used::default()
        };
        (name, used)
    };
    after.into_iter().map(of).collect()
}

/// Reads the answer of `it`. The virtual machines the user described come first, in that order.
pub fn read(it: &Machine, said: &str) -> Read {
    let mut read = Read { no_libvirt: Some("virsh did not answer".into()), ..Read::default() };
    let mut found: Vec<(String, VmRuns)> = Vec::new();
    let mut addresses: BTreeMap<String, String> = BTreeMap::new();
    let mut shown: BTreeMap<String, u16> = BTreeMap::new();
    for line in said.lines() {
        let Some((about, rest)) = line.trim_end().split_once('|') else { continue };
        match about {
            "host" => read.host.name = rest.trim().to_owned(),
            "os" => read.host.system = rest.trim().to_owned(),
            "up" => read.host.up = rest.trim().parse().unwrap_or(0),
            "virsh" => {
                read.no_libvirt = match rest.split_once('|') {
                    Some((_, why)) if !why.trim().is_empty() => Some(why.trim().to_owned()),
                    _ if rest == "ok" => None,
                    _ if rest == "missing" => Some("virsh is not installed".into()),
                    _ => Some("virsh failed".into()),
                }
            }
            "vm" => {
                if let Some((name, state)) = rest.split_once('|') {
                    found.push((name.to_owned(), runs(state)));
                }
            }
            "addr" => {
                if let Some((name, it)) = rest.rsplit_once('|')
                    && let Some(it) = address(it)
                {
                    addresses.insert(name.to_owned(), it);
                }
            }
            "vmvnc" => {
                if let Some((name, it)) = rest.rsplit_once('|')
                    && let Some((_, port)) = display(it)
                {
                    shown.insert(name.to_owned(), port);
                }
            }
            _ => {}
        }
    }
    read.host.used = used(said);
    read.host.screen = screens(said).into_iter().find(|it| !shown.values().any(|port| port == it));
    let mut inside = domains(said);
    let mut all: Vec<VmSeen> = found
        .into_iter()
        .map(|(domain, runs)| VmSeen {
            runs,
            address: addresses.remove(&domain),
            screen: if shown.contains_key(&domain) { FoundScreen::Libvirt } else { FoundScreen::None },
            used: inside.remove(&domain).filter(|_| runs == VmRuns::Running).unwrap_or_default(),
            domain,
            ..VmSeen::default()
        })
        .collect();
    read.vms = described(it, &mut all);
    read.vms.append(&mut all);
    read
}

/// The virtual machines that the user described, taken out of `found`, also those that are not there.
pub fn described(it: &Machine, found: &mut Vec<VmSeen>) -> Vec<VmSeen> {
    let of = |vm: &crucible_proto::machine::MachineVm| {
        let at = found.iter().position(|it| it.domain == vm.domain);
        let seen = at.map(|at| found.remove(at));
        let seen = seen.unwrap_or_else(|| VmSeen { domain: vm.domain.clone(), ..VmSeen::default() });
        VmSeen { id: Some(vm.id.clone()), ..seen }
    };
    it.vms.iter().map(of).collect()
}

/// Whether what `ssh` says means that nothing is at that address, rather than that the way in is wrong.
pub fn is_away(said: &str) -> bool {
    const SIGNS: [&str; 8] = [
        "connection timed out",
        "operation timed out",
        "no route to host",
        "network is unreachable",
        "connection refused",
        "host is down",
        "could not resolve hostname",
        "name or service not known",
    ];
    let said = said.to_lowercase();
    SIGNS.iter().any(|it| said.contains(it))
}

/// The line that says what went wrong.
pub fn trouble(said: &str) -> String {
    let lines = said.lines().map(str::trim);
    let lines: Vec<&str> =
        lines.filter(|it| !it.is_empty() && !it.starts_with("Warning: Permanently added")).collect();
    let telling = |it: &&&str| {
        let it = it.to_lowercase();
        it.starts_with("ssh:") || it.contains("permission denied") || it.contains("host key")
    };
    let line = lines.iter().find(telling).or(lines.last()).copied().unwrap_or("ssh failed");
    line.chars().take(300).collect()
}

#[cfg(test)]
mod tests {
    use crucible_proto::machine::MachineVm;

    use super::*;

    const SAID: &str = "host|atlas
os|Debian GNU/Linux 13 (trixie)
up|86400
virsh|ok
vm|win11|running
vm|builder|shut off
vm|other|paused
addr|win11|192.168.122.5
addr|other|-oProxyCommand=x
vmvnc|win11|vnc://127.0.0.1:0
vnc|5900
vnc|5901
mem|34359738368|17179869184
disk|1000|250
nvidia|NVIDIA GeForce RTX 4090, 12, 1024, 24576, 41
domtime|0|1000000000
dom|0|Domain: 'win11'
dom|0|cpu.time=1000000000
dom|0|vcpu.current=4
cpu|16|12.5
domtime|1|2000000000
dom|1|Domain: 'win11'
dom|1|cpu.time=3000000000
dom|1|vcpu.current=4
dom|1|balloon.current=8388608
dom|1|balloon.usable=4194304
";

    #[test]
    fn a_look_at_a_machine_says_what_it_and_its_virtual_machines_do() {
        let vm = |id: &str, domain: &str| MachineVm {
            id: id.into(),
            domain: domain.into(),
            ..MachineVm::default()
        };
        let it = Machine { vms: vec![vm("gone", "gone"), vm("win", "win11")], ..Machine::default() };
        let read = read(&it, SAID);
        assert_eq!((read.host.name.as_str(), read.host.up, read.host.screen), ("atlas", 86_400, Some(5901)));
        let used = &read.host.used;
        assert_eq!((used.cpus, used.cpu, used.memory_free), (Some(16), Some(12.5), Some(17_179_869_184)));
        assert_eq!((used.cards[0].memory, used.cards[0].warm), (Some(24_576 * MIB), Some(41.0)));
        assert_eq!(read.no_libvirt, None);
        // What the user described comes first, and what is not there stays unknown.
        let names: Vec<_> = read.vms.iter().map(|it| (it.domain.as_str(), it.runs)).collect();
        assert_eq!(
            names,
            [
                ("gone", VmRuns::Unknown),
                ("win11", VmRuns::Running),
                ("builder", VmRuns::Off),
                ("other", VmRuns::Paused)
            ]
        );
        let win = &read.vms[1];
        assert_eq!((win.id.as_deref(), win.address.as_deref()), (Some("win"), Some("192.168.122.5")));
        assert_eq!((win.used.cpu, win.used.memory), (Some(50.0), Some(8 << 30)));
        assert_eq!(win.screen, FoundScreen::Libvirt);
        // An address that would be an option is none.
        assert_eq!(read.vms[3].address, None);
    }

    #[test]
    fn a_machine_without_libvirt_says_so() {
        let it = Machine::default();
        assert_eq!(read(&it, "virsh|missing\n").no_libvirt.as_deref(), Some("virsh is not installed"));
        assert_eq!(read(&it, "virsh|error|error: no access").no_libvirt.as_deref(), Some("error: no access"));
        assert!(read(&it, "").no_libvirt.is_some());
        assert_eq!(used("cpu||\nmem|x"), Used::default());
    }

    #[test]
    fn a_screen_is_found_where_libvirt_says() {
        let at = |said: &str| display(said).map(|(host, port)| format!("{host} {port}"));
        assert_eq!(at("vnc://127.0.0.1:1\n").as_deref(), Some("127.0.0.1 5901"));
        assert_eq!(at("vnc://0.0.0.0:0?a=b").as_deref(), Some("127.0.0.1 5900"));
        assert_eq!(at("vnc://[::1]:2").as_deref(), Some("[::1] 5902"));
        for said in ["", "spice://127.0.0.1:0", "vnc://:x", "vnc://-a:1", "vnc://a:70000"] {
            assert_eq!(at(said), None, "{said}");
        }
    }

    #[test]
    fn a_machine_that_sleeps_is_told_from_one_that_lets_nobody_in() {
        assert!(is_away("ssh: connect to host atlas port 22: Connection timed out"));
        assert!(!is_away("anna@atlas: Permission denied (publickey)."));
        let said = "Warning: Permanently added 'x'.\nanna@atlas: Permission denied (publickey).\nbye";
        assert_eq!(trouble(said), "anna@atlas: Permission denied (publickey).");
        assert_eq!(trouble(""), "ssh failed");
    }
}
