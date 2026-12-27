//! Another computer over SSH: whether its key is known, what it brings along, and putting the daemon there. The
//! user's own `ssh` does the talking, with their settings and keys. Nothing here asks for a password.
//!
//! What runs there is written twice, for `sh` and for the PowerShell of Windows. Which of them a computer has shows
//! when the first line runs there, and is remembered as long as this program runs.

mod windows;

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::Duration;

use crucible_proto::machine::WayIn;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use crate::launch;
use crate::route::{Lead, Refused, Route, Stream, quiet};

const PATIENCE: Duration = Duration::from_secs(30);
/// The daemon is some ten megabytes, and some lines are slow.
const UPLOAD: Duration = Duration::from_secs(10 * 60);
/// Where [`Host::install`] puts the daemon, below the user's home folder.
const FOLDER: &str = ".local/share/Crucible/bin";
/// What a line says first, so that it is certain that its shell was there to read it.
pub(crate) const SHELL: &str = "crucible shell";
/// What `ssh` ends with when the trouble is its own, and not that of what ran there.
pub(crate) const OWN_TROUBLE: i32 = 255;

/// The computers that turned out to have Windows, as they are written.
static WINDOWS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
/// The ways into the machines that the daemon here looks after, by what [`Host::machine`] writes.
static WAYS: LazyLock<Mutex<HashMap<String, WayIn>>> = LazyLock::new(Mutex::default);

/// `name`, `user@name` or either with `:port`. The name may be one from the user's SSH settings. Computers to go
/// through on the way stand before it, each with a comma, as `ssh -J` takes them: `server,user@192.168.122.5`.
///
/// `@machine` or `@machine/vm` is one that the daemon here looks after. It knows the way, which may change: a virtual
/// machine gets another address, and a name goes to another one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    name: String,
    port: Option<u16>,
    jumps: Vec<String>,
}

/// More would be a way that nobody keeps in their head.
const MOST_JUMPS: usize = 3;

/// Why another computer is not usable.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Trouble {
    #[error("there is no ssh on this computer")]
    NoSsh,
    /// Nobody has confirmed its key yet.
    #[error("the key of this computer is not known")]
    Unknown,
    /// It shows another key than before. It may be another computer.
    #[error("the key of this computer has changed")]
    Changed,
    #[error("the computer does not let this user in with a key")]
    Denied,
    #[error("{0}")]
    Other(String),
}

/// The keys that a computer shows before anyone trusts it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keys {
    /// As they stand in a file of known hosts.
    pub lines: String,
    /// What the user compares, such as `SHA256:… (ED25519)`.
    pub prints: Vec<String>,
}

/// What another computer brings along.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// As Rust names them: `linux` and `x86_64`.
    pub system: String,
    pub machine: String,
    /// The version of the daemon that is there.
    pub daemon: Option<String>,
    /// Free bytes in the home folder.
    pub free: Option<u64>,
    pub root: bool,
    /// The system ends what a user started when they sign out.
    pub ends: bool,
}

/// The computers that the user's own SSH knows by name, to choose from. Nothing is asked of any of them.
pub fn names() -> Vec<String> {
    let Some(folder) = std::env::home_dir().map(|it| it.join(".ssh")) else { return Vec::new() };
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap_or_default();
    named(&read("config"), &read("known_hosts"))
}

/// Those with an entry of their own first, then those whose key is known. Patterns and hashed names say nothing.
fn named(settings: &str, known: &str) -> Vec<String> {
    let own = settings.lines().filter_map(|it| {
        let (word, rest) = it.trim().split_once([' ', '\t', '='])?;
        word.eq_ignore_ascii_case("host").then_some(rest)
    });
    let own = own
        .flat_map(|it| it.trim_matches(['=', ' ', '\t']).split_whitespace())
        .map(|it| it.trim_matches('"'));
    let seen = known.lines().filter(|it| !it.starts_with(['#', '@', '|']));
    let seen = seen.filter_map(|it| it.split_whitespace().next()).flat_map(|it| it.split(','));
    let mut names: Vec<String> = Vec::new();
    for name in own.chain(seen).filter(|it| !it.contains(['*', '?', '!', '[']) && Host::parse(it).is_some()) {
        if !names.iter().any(|it| it == name) {
            names.push(name.to_owned());
        }
    }
    names
}

impl std::fmt::Display for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for jump in &self.jumps {
            write!(f, "{jump},")?;
        }
        f.write_str(&self.name)?;
        self.port.map_or(Ok(()), |it| write!(f, ":{it}"))
    }
}

impl Host {
    /// Nothing that `ssh` or a shell would read as something else.
    pub fn parse(said: &str) -> Option<Self> {
        if let Some(place) = said.trim().strip_prefix('@') {
            let (machine, vm) = place.split_once('/').map_or((place, None), |(it, vm)| (it, Some(vm)));
            let good = |it: &str| {
                !it.is_empty() && it.chars().all(|it| it.is_ascii_alphanumeric() || "-_".contains(it))
            };
            return (good(machine) && vm.is_none_or(good)).then(|| Self::machine(machine, vm));
        }
        let mut parts: Vec<&str> = said.trim().split(',').map(str::trim).collect();
        let last = parts.pop()?;
        if parts.len() > MOST_JUMPS {
            return None;
        }
        let jumps =
            parts.into_iter().map(|it| Self::one(it).map(|it| it.to_string())).collect::<Option<_>>()?;
        Some(Self { jumps, ..Self::one(last)? })
    }

    /// A machine that the daemon here looks after, or one of its virtual machines, by their ids.
    pub fn machine(machine: &str, vm: Option<&str>) -> Self {
        let name = vm.map_or_else(|| format!("@{machine}"), |vm| format!("@{machine}/{vm}"));
        Self { name, port: None, jumps: Vec::new() }
    }

    /// The ids of the machine and the virtual machine, for one that the daemon here looks after.
    pub fn place(&self) -> Option<(&str, Option<&str>)> {
        let place = self.name.strip_prefix('@')?;
        Some(place.split_once('/').map_or((place, None), |(it, vm)| (it, Some(vm))))
    }

    /// From now on this way leads there, also for whoever has a [`Route`] already. Says whether it is another one.
    pub fn goes(&self, way: WayIn) -> bool {
        let mut ways = WAYS.lock().unwrap_or_else(PoisonError::into_inner);
        ways.insert(self.name.clone(), way.clone()).as_ref() != Some(&way)
    }

    fn one(said: &str) -> Option<Self> {
        let said = said.trim().trim_start_matches("ssh://").trim_end_matches('/');
        let (name, port) = match said.rsplit_once(':') {
            Some((name, port)) => (name, Some(port.parse().ok().filter(|it| *it != 0)?)),
            None => (said, None),
        };
        let allowed = |it: char| it.is_alphanumeric() || "._-@".contains(it);
        let good = name.chars().all(allowed)
            && name.matches('@').count() <= 1
            && name.split('@').all(|it| !it.is_empty() && !it.starts_with('-'));
        good.then(|| Self { name: name.to_owned(), port, jumps: Vec::new() })
    }

    /// The call of `ssh` that runs `line` there. Keys that were confirmed in Crucible are in `known`.
    fn ssh(&self, known: &Path, line: &str) -> Vec<OsString> {
        let mut call = if self.place().is_some() { settings_within() } else { settings(known) };
        self.named(&mut call);
        call.push(line.into());
        call
    }

    /// The call of `ssh` whose input and output go to `port` there, as only programs on that computer reach it.
    /// Nothing runs there, and what the user's own settings forward is left out.
    pub fn dial(&self, known: &Path, port: u16) -> Vec<OsString> {
        let mut call = if self.place().is_some() { settings_within() } else { settings(known) };
        call.extend(["-W".into(), format!("localhost:{port}").into()]);
        self.named(&mut call);
        call
    }

    fn named(&self, call: &mut Vec<OsString>) {
        if self.place().is_some() {
            let ways = WAYS.lock().unwrap_or_else(PoisonError::into_inner);
            // Without a way `ssh` says that there is no computer with such a name.
            let (options, target) =
                ways.get(&self.name).map_or((&[][..], &self.name), |it| (&it.options, &it.target));
            call.extend(options.iter().map(Into::into));
            call.extend(["--".into(), target.into()]);
            return;
        }
        if !self.jumps.is_empty() {
            call.extend(["-J".into(), self.jumps.join(",").into()]);
        }
        if let Some(port) = self.port {
            call.extend(["-p".into(), port.to_string().into()]);
        }
        call.extend(["--".into(), self.name.clone().into()]);
    }

    /// To the daemon there, which is started if it does not run.
    pub fn route(&self, known: &Path) -> Route {
        Route::There(self.clone(), known.to_owned())
    }

    pub(crate) async fn lead(&self, known: &Path) -> io::Result<(Lead, Stream)> {
        let unix = self.ssh(known, &in_shell(&format!("{FIND}; exec \"$p\" relay")));
        let windows = self.ssh(known, &windows::relay());
        if self.has_windows() {
            return Lead::open(&windows).await.map_err(|it| it.error);
        }
        match Lead::open(&unix).await {
            Err(Refused { error, unread: true }) => match Lead::open(&windows).await {
                Ok(lead) => {
                    self.is_windows();
                    Ok(lead)
                }
                Err(Refused { unread: true, .. }) => Err(error),
                Err(Refused { error, .. }) => {
                    self.is_windows();
                    Err(error)
                }
            },
            other => other.map_err(|it| it.error),
        }
    }

    pub async fn look(&self, known: &Path) -> Result<Found, Trouble> {
        let said = self.run(known, &in_shell(&probe()), &windows::probe(), None, PATIENCE).await?;
        found(&said).ok_or_else(|| Trouble::Other(said.trim().to_owned()))
    }

    /// Puts this program there as the daemon, for this user alone, with the one for Crucible's own tools if it lies
    /// beside it. One that runs goes on with the old file.
    pub async fn install(&self, known: &Path, program: &Path) -> Result<(), Trouble> {
        let tools =
            program.file_name().and_then(|it| it.to_str()).map(|it| it.replacen("crucibled", "crucible", 1));
        let tools = tools.map(|it| program.with_file_name(it)).filter(|it| it != program && it.is_file());
        // The daemon comes last: once it is there, all is.
        for (name, from) in [("crucible", tools.as_deref()), ("crucibled", Some(program))] {
            let Some(from) = from else { continue };
            let bytes = std::fs::read(from)
                .map_err(|error| Trouble::Other(format!("could not read {}: {error}", from.display())))?;
            self.run(known, &in_shell(&upload(name)), &windows::upload(name), Some(bytes), UPLOAD).await?;
        }
        Ok(())
    }

    fn has_windows(&self) -> bool {
        WINDOWS.lock().unwrap_or_else(PoisonError::into_inner).contains(&self.to_string())
    }

    fn is_windows(&self) {
        WINDOWS.lock().unwrap_or_else(PoisonError::into_inner).insert(self.to_string());
    }

    /// Runs the line there that its system understands.
    async fn run(
        &self,
        known: &Path,
        unix: &str,
        windows: &str,
        input: Option<Vec<u8>>,
        patience: Duration,
    ) -> Result<String, Trouble> {
        let windows = self.ssh(known, windows);
        if self.has_windows() {
            return ended(&spoken(&windows, input, patience).await?);
        }
        let first = spoken(&self.ssh(known, unix), input.clone(), patience).await?;
        if !unread(&first) {
            return ended(&first);
        }
        let second = spoken(&windows, input, patience).await?;
        if unread(&second) {
            return ended(&first);
        }
        self.is_windows();
        ended(&second)
    }

    /// Asks the computer for its keys. Who answers is not certain, so the user has to compare them.
    pub async fn keys(&self, known: &Path) -> Result<Keys, Trouble> {
        if self.place().is_some() {
            // The daemon keeps those of virtual machines, and the user confirmed that of the machine.
            return Err(Trouble::Unknown);
        }
        if let Some(through) = self.through() {
            // The last computer on the way sees this one, and asks it in its place.
            let (name, port) = (self.name.rsplit('@').next().unwrap_or(&self.name), self.port.unwrap_or(22));
            let scan = format!("ssh-keyscan -T 10 -p {port} -- {name}");
            let lines = through.run(known, &in_shell(&scan), &windows::line(&scan), None, PATIENCE).await?;
            let lines: String = lines
                .lines()
                .filter(|it| !it.starts_with('#') && it.trim() != SHELL)
                .map(|it| format!("{}\n", it.trim()))
                .collect();
            return prints(lines, name).await;
        }
        let mut call: Vec<OsString> = vec!["ssh".into(), "-G".into()];
        self.named(&mut call);
        let target = target(&run(&call, None, PATIENCE).await?);
        if target.jumps {
            // Only `ssh` itself finds the way there.
            return Err(Trouble::Unknown);
        }
        let call = ["ssh-keyscan", "-T", "10", "-p", &target.port, "--", &target.name].map(Into::into);
        let lines = run(&call, None, PATIENCE).await?;
        let lines: String = lines.lines().filter_map(|it| target.known(it)).collect();
        prints(lines, &target.name).await
    }

    /// The last computer on the way, reached through those before it.
    fn through(&self) -> Option<Self> {
        let (last, before) = self.jumps.split_last()?;
        let mut through = Self::one(last)?;
        through.jumps = before.to_vec();
        Some(through)
    }
}

/// `ssh` as it is always called: it asks nothing, trusts nobody new and forwards nothing by itself.
/// For a machine that the daemon here looks after, whose way brings all else.
fn settings_within() -> Vec<OsString> {
    ["ssh", "-T", "-x", "-o", "ClearAllForwardings=yes"].map(Into::into).into()
}

fn settings(known: &Path) -> Vec<OsString> {
    // Backslashes would be read as something else inside of the quotes.
    let known = known.to_string_lossy().replace('\\', "/");
    let hosts = format!("UserKnownHostsFile=~/.ssh/known_hosts ~/.ssh/known_hosts2 \"{known}\"");
    let mut call: Vec<OsString> = ["ssh", "-T", "-x"].map(Into::into).into();
    for option in [
        "BatchMode=yes",
        "StrictHostKeyChecking=yes",
        "ConnectTimeout=10",
        "ServerAliveInterval=15",
        "ServerAliveCountMax=3",
        "ClearAllForwardings=yes",
        "ForwardAgent=no",
        &hosts,
    ] {
        call.extend(["-o".into(), option.into()]);
    }
    call
}

impl Keys {
    /// From now on the computer has to show one of these.
    pub fn trust(&self, known: &Path) -> io::Result<()> {
        if let Some(folder) = known.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::File::options().create(true).append(true).open(known)?.write_all(self.lines.as_bytes())
    }
}

/// The daemon that came with this program for such a computer.
pub fn program_for(found: &Found) -> Option<PathBuf> {
    let own = found.system == std::env::consts::OS && found.machine == std::env::consts::ARCH;
    let suffix = if found.system == "windows" { ".exe" } else { "" };
    let name = format!("crucibled-{}-{}{suffix}", found.system, found.machine);
    let other = launch::shipped(&name).ok().filter(|it| it.is_file());
    other.or_else(|| launch::program().ok().filter(|it| own && it.is_file()))
}

/// Whatever the user's own shell is, `sh` reads the line.
fn in_shell(line: &str) -> String {
    debug_assert!(!line.contains('\''));
    format!("exec sh -c 'echo {SHELL}; {line}'")
}

/// The one that Crucible put there comes first, then one that a package brought.
const FIND: &str = "p=; for c in \"$HOME/.local/share/Crucible/bin/crucibled\" \"$(command -v crucibled)\" \
    /usr/share/crucible-desktop/crucibled /Applications/Crucible.app/Contents/Resources/crucibled; \
    do if [ -x \"$c\" ]; then p=$c; break; fi; done";

fn probe() -> String {
    format!(
        "{FIND}; echo crucible=1; echo system=$(uname -s); echo machine=$(uname -m); echo user=$(id -u); \
         echo free=$(df -Pk \"$HOME\" | tail -n 1 | tr -s \" \" | cut -d \" \" -f 4); \
         [ -n \"$p\" ] && echo daemon=$(\"$p\" --version); \
         echo ends=$(loginctl show-session -p KillUserProcesses --value 2>/dev/null); \
         echo stays=$(loginctl show-user \"$(id -u)\" -p Linger --value 2>/dev/null)"
    )
}

/// The old file stays until the new one has shown that it runs there.
fn upload(name: &str) -> String {
    format!(
        "umask 077; cd \"$HOME\" && mkdir -p {FOLDER} && cd {FOLDER} && cat > part.$$ && chmod 700 part.$$ && \
         ./part.$$ --version && mv -f part.$$ {name} || {{ rm -f part.$$; exit 1; }}"
    )
}

fn found(said: &str) -> Option<Found> {
    // A shell may say something before.
    let said = said.split_once("crucible=1")?.1;
    let value = |name: &str| {
        let value = said.lines().find_map(|it| it.strip_prefix(name)?.strip_prefix('='));
        value.map(str::trim).filter(|it| !it.is_empty())
    };
    let system = match value("system")? {
        "Darwin" => "macos".to_owned(),
        other => other.to_lowercase(),
    };
    let machine = match value("machine")? {
        "arm64" | "ARM64" => "aarch64",
        "amd64" | "AMD64" => "x86_64",
        other => other,
    };
    Some(Found {
        system,
        machine: machine.to_owned(),
        daemon: value("daemon").and_then(|it| it.strip_prefix("crucibled ")).map(str::to_owned),
        free: value("free").and_then(|it| it.parse::<u64>().ok()).map(|it| it * 1024),
        root: value("user") == Some("0"),
        ends: value("ends") == Some("yes") && value("stays") != Some("yes"),
    })
}

/// Where `ssh` would really go.
struct Target {
    name: String,
    port: String,
    /// What stands in the file of known hosts.
    alias: Option<String>,
    jumps: bool,
}

impl Target {
    /// A line of `ssh-keyscan` under the name that `ssh` will look for.
    fn known(&self, line: &str) -> Option<String> {
        let (name, key) = line.split_once(' ').filter(|_| !line.starts_with('#'))?;
        Some(format!("{} {}\n", self.alias.as_deref().unwrap_or(name), key.trim()))
    }
}

/// From what `ssh -G` says.
fn target(said: &str) -> Target {
    let value = |name: &str| {
        let value = said.lines().find_map(|it| it.strip_prefix(name)?.strip_prefix(' '));
        value.map(str::trim).filter(|it| !it.is_empty() && *it != "none")
    };
    Target {
        name: value("hostname").unwrap_or_default().to_owned(),
        port: value("port").unwrap_or("22").to_owned(),
        alias: value("hostkeyalias").map(str::to_owned),
        jumps: value("proxyjump").is_some() || value("proxycommand").is_some(),
    }
}

/// What the user compares for the keys of `name`.
async fn prints(lines: String, name: &str) -> Result<Keys, Trouble> {
    if lines.is_empty() {
        return Err(Trouble::Other(format!("{name} shows no key")));
    }
    let call = ["ssh-keygen", "-l", "-f", "-"].map(Into::into);
    let said = run(&call, Some(lines.clone().into_bytes()), PATIENCE).await?;
    Ok(Keys { lines, prints: said.lines().filter_map(print).collect() })
}

/// `256 SHA256:abc host (ED25519)` without what does not have to be compared.
fn print(line: &str) -> Option<String> {
    let mut words = line.split_whitespace();
    let print = words.nth(1)?;
    Some(format!("{print} {}", words.next_back()?))
}

async fn run(call: &[OsString], input: Option<Vec<u8>>, patience: Duration) -> Result<String, Trouble> {
    ended(&spoken(call, input, patience).await?)
}

/// No shell there read the line, though `ssh` got that far.
fn unread(output: &Output) -> bool {
    !output.status.success()
        && output.status.code() != Some(OWN_TROUBLE)
        && !String::from_utf8_lossy(&output.stdout).contains(SHELL)
}

fn ended(output: &Output) -> Result<String, Trouble> {
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        Err(Trouble::said(&String::from_utf8_lossy(&output.stderr)))
    }
}

async fn spoken(call: &[OsString], input: Option<Vec<u8>>, patience: Duration) -> Result<Output, Trouble> {
    match tokio::time::timeout(patience, output(call, input)).await {
        Ok(Ok(output)) => Ok(output),
        Ok(Err(error)) if error.kind() == io::ErrorKind::NotFound => Err(Trouble::NoSsh),
        Ok(Err(error)) => Err(Trouble::Other(error.to_string())),
        Err(_) => Err(Trouble::Other("no answer in time".into())),
    }
}

async fn output(call: &[OsString], input: Option<Vec<u8>>) -> io::Result<Output> {
    let (program, arguments) = call.split_first().ok_or(io::ErrorKind::InvalidInput)?;
    let mut child = quiet(Command::new(program).args(arguments))
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let pipe = child.stdin.take();
    let feed = async move {
        if let (Some(mut pipe), Some(input)) = (pipe, input) {
            // If it is not read to the end, the program says why.
            let _ = pipe.write_all(&input).await;
            let _ = pipe.shutdown().await;
        }
    };
    tokio::join!(child.wait_with_output(), feed).0
}

impl Trouble {
    /// From what `ssh` says, which is English everywhere.
    pub fn said(complaint: &str) -> Self {
        if complaint.contains("HOST IDENTIFICATION HAS CHANGED") {
            Self::Changed
        } else if complaint.contains("Host key verification failed") {
            Self::Unknown
        } else if complaint.contains("Permission denied (") || complaint.contains("Too many authentication") {
            Self::Denied
        } else {
            let last = complaint.lines().map(str::trim).rfind(|it| !it.is_empty());
            Self::Other(last.unwrap_or("ssh ended without a word").to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_names_of_computers_reach_ssh() {
        let host = Host::parse(" anna@server.lan:2222 ").unwrap();
        assert_eq!((host.name.as_str(), host.port), ("anna@server.lan", Some(2222)));
        assert_eq!(host.to_string(), "anna@server.lan:2222");
        assert!(Host::parse("build-1").is_some() && Host::parse("ssh://server/").is_some());
        for bad in [
            "",
            "-oProxyCommand=x",
            "a@-b",
            "a b",
            "a;b",
            "a@b@c",
            "a:0",
            "a:x",
            "@",
            "@a b",
            "@/a",
            "@a/",
            "a'b",
            "$(a)",
        ] {
            assert!(Host::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_computer_may_be_reached_through_others() {
        let host = Host::parse("anna@server:2222, dev@192.168.122.5").unwrap();
        assert_eq!(
            (host.name.as_str(), host.jumps.as_slice()),
            ("dev@192.168.122.5", &["anna@server:2222".to_owned()][..])
        );
        assert_eq!(host.to_string(), "anna@server:2222,dev@192.168.122.5");
        assert_eq!(Host::parse(&host.to_string()), Some(host.clone()));
        let call = host.ssh(Path::new("known"), "true");
        let call: Vec<_> = call.iter().map(|it| it.to_str().unwrap()).collect();
        let jump = call.iter().position(|it| *it == "-J").unwrap();
        assert_eq!(call[jump + 1], "anna@server:2222");
        assert!(jump < call.iter().position(|it| *it == "--").unwrap());
        // The last one on the way, reached through those before it.
        let far = Host::parse("a,b:2200,c").unwrap().through().unwrap();
        assert_eq!(
            (far.name.as_str(), far.port, far.jumps.as_slice()),
            ("b", Some(2200), &["a".to_owned()][..])
        );
        for bad in [",a", "a,,b", "a,-J,b", "a,b c,d", "a,b,c,d,e"] {
            assert!(Host::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_machine_is_reached_the_way_that_its_daemon_says() {
        let vm = Host::parse(" @atlas/rob ").unwrap();
        assert_eq!((vm.to_string().as_str(), vm.place()), ("@atlas/rob", Some(("atlas", Some("rob")))));
        assert_eq!(Host::parse("@atlas").unwrap().place(), Some(("atlas", None)));
        assert_eq!(Host::parse("anna@atlas").unwrap().place(), None);
        for bad in ["@", "@/rob", "@atlas/", "@atlas/a/b", "@at las", "@-oX=y;", "gate,@atlas"] {
            assert!(Host::parse(bad).is_none(), "{bad}");
        }
        let call = |line: &str| {
            let call = vm.ssh(Path::new("known"), line);
            call.iter().map(|it| it.to_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert!(call("true").ends_with(&["--".into(), "@atlas/rob".into(), "true".into()]));
        let way = |address: &str| WayIn { options: vec!["-p".into(), "2222".into()], target: address.into() };
        assert!(vm.goes(way("bob@10.0.0.8")) && !vm.goes(way("bob@10.0.0.8")));
        assert!(call("true").ends_with(&["-p", "2222", "--", "bob@10.0.0.8", "true"].map(String::from)));
        assert!(!call("true").iter().any(|it| it.contains("known")), "the daemon keeps its keys elsewhere");
        assert!(vm.goes(way("bob@10.0.0.9")));
        assert!(vm.dial(Path::new("known"), 80).ends_with(&["--", "bob@10.0.0.9"].map(OsString::from)));
    }

    #[test]
    fn the_call_never_asks_and_never_trusts_by_itself() {
        let host = Host::parse("server:22").unwrap();
        let call = host.ssh(Path::new(r"C:\a b\known"), "true");
        let call: Vec<_> = call.iter().map(|it| it.to_str().unwrap()).collect();
        assert!(call.contains(&"BatchMode=yes") && call.contains(&"StrictHostKeyChecking=yes"));
        assert!(call.iter().any(|it| it.ends_with("\"C:/a b/known\"")));
        assert_eq!(call[call.len() - 3..][..2], ["--", "server"]);
    }

    #[test]
    fn a_port_is_dialled_without_running_anything() {
        let call = Host::parse("gate,anna@server:2222").unwrap().dial(Path::new("known"), 5173);
        let call: Vec<_> = call.iter().map(|it| it.to_str().unwrap()).collect();
        assert!(call.contains(&"BatchMode=yes") && call.contains(&"ClearAllForwardings=yes"));
        let to = call.iter().position(|it| *it == "-W").unwrap();
        assert_eq!(
            call[to..],
            ["-W", "localhost:5173", "-J", "gate", "-p", "2222", "--", "anna@server"],
            "nothing after the name, which would be run there"
        );
    }

    #[test]
    fn what_the_computer_says_about_itself_is_read() {
        let said = "Welcome\ncrucible=1\nsystem=Linux\nmachine=aarch64\nuser=1000\nfree=2048\n\
                    daemon=crucibled 0.1.0\nends=yes\nstays=no\n";
        let server = found(said).unwrap();
        assert_eq!((server.system.as_str(), server.machine.as_str()), ("linux", "aarch64"));
        assert_eq!((server.daemon.as_deref(), server.free), (Some("0.1.0"), Some(2 * 1024 * 1024)));
        assert!(server.ends && !server.root);
        let mac = found("crucible=1\nsystem=Darwin\nmachine=arm64\nuser=0\nfree=\nends=\nstays=\n").unwrap();
        assert_eq!((mac.system.as_str(), mac.machine.as_str()), ("macos", "aarch64"));
        assert!(mac.daemon.is_none() && mac.root && !mac.ends && mac.free.is_none());
        assert_eq!(found("This account is not available."), None);
    }

    #[test]
    fn windows_is_read_like_the_others() {
        let said = "crucible shell\r\ncrucible=1\r\nsystem=Windows\r\nmachine=AMD64\r\nuser=\r\nfree=2048\r\n\
                    daemon=crucibled 0.3.1\r\n";
        let vm = found(said).unwrap();
        assert_eq!((vm.system.as_str(), vm.machine.as_str()), ("windows", "x86_64"));
        assert_eq!((vm.daemon.as_deref(), vm.free), (Some("0.3.1"), Some(2 * 1024 * 1024)));
        assert!(!vm.root && !vm.ends);
    }

    /// What a computer answers to a line that is not for it, without one that would answer.
    #[tokio::test]
    async fn only_a_line_that_no_shell_read_is_tried_in_the_other_way() {
        let of = async |line: &str| {
            let call = if cfg!(windows) { ["cmd", "/c", line] } else { ["sh", "-c", line] };
            unread(&spoken(&call.map(Into::into), None, PATIENCE).await.unwrap())
        };
        assert!(of("crucible-no-such-program").await);
        assert!(!of("exit 255").await, "ssh itself had trouble");
        assert!(!of("echo crucible shell&& exit 3").await, "it was read and failed");
        assert!(!of("exit 0").await);
    }

    #[test]
    fn keys_are_kept_under_the_name_that_ssh_looks_for() {
        let plain = target("hostname 10.0.0.2\nport 2222\nproxyjump none\n");
        assert!(!plain.jumps && plain.port == "2222");
        let line = "[10.0.0.2]:2222 ssh-ed25519 AAAA";
        assert_eq!(plain.known(line).unwrap(), format!("{line}\n"));
        assert_eq!(plain.known("# 10.0.0.2:2222 SSH-2.0"), None);
        let named = target("hostname 10.0.0.2\nhostkeyalias box\nproxyjump gate\n");
        assert!(named.jumps);
        assert_eq!(named.known("10.0.0.2 ssh-ed25519 AAAA").unwrap(), "box ssh-ed25519 AAAA\n");
        assert_eq!(print("256 SHA256:abc 10.0.0.2 (ED25519)").unwrap(), "SHA256:abc (ED25519)");
    }

    #[test]
    fn the_names_of_the_users_own_ssh_are_offered_once() {
        let settings =
            "Host server nas\n  HostName 10.0.0.2\nhost = \"box\"\nHost *.lan !gate *\n  User anna\n";
        let known = "# note\nserver,10.0.0.2 ssh-ed25519 A\n|1|x|y ssh-rsa B\n[git]:2222 ssh-rsa C\n";
        assert_eq!(named(settings, known), ["server", "nas", "box", "10.0.0.2"]);
        assert!(named("", "").is_empty());
    }

    #[test]
    fn confirmed_keys_are_added_to_what_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let known = dir.path().join("data").join("known_hosts");
        for lines in ["a ssh-ed25519 A\n", "b ssh-ed25519 B\n"] {
            Keys { lines: lines.into(), prints: Vec::new() }.trust(&known).unwrap();
        }
        assert_eq!(std::fs::read_to_string(known).unwrap(), "a ssh-ed25519 A\nb ssh-ed25519 B\n");
    }

    #[test]
    fn complaints_are_told_apart() {
        let changed = "@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\nHost key verification failed.";
        let late = "ssh: connect to host b port 22: timed out";
        for (said, trouble) in [
            ("No ED25519 host key is known for a.\nHost key verification failed.", Trouble::Unknown),
            (changed, Trouble::Changed),
            ("a@b: Permission denied (publickey).", Trouble::Denied),
            (&format!("\n{late}\n"), Trouble::Other(late.into())),
        ] {
            assert_eq!(Trouble::said(said), trouble);
        }
    }

    /// What runs on the other computer, here in the shell of this one and with an empty home folder.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_lines_work_in_a_shell() {
        use std::env::consts::{ARCH, OS};
        let home = tempfile::tempdir().unwrap();
        let here = async |line: String, input: Option<&str>| {
            let home = format!("HOME={}", home.path().display());
            let call = ["env", &home, "sh", "-c", &line].map(OsString::from);
            run(&call, input.map(|it| it.as_bytes().to_vec()), PATIENCE).await
        };
        let look = async || found(&here(in_shell(&probe()), None).await.unwrap()).unwrap();
        let before = look().await;
        assert_eq!((before.system.as_str(), before.machine.as_str()), (OS, ARCH));
        assert!(before.free.is_some());
        here(in_shell(&upload("crucibled")), Some("#!/bin/sh\necho crucibled 1.2.3\n")).await.unwrap();
        assert_eq!(look().await.daemon.as_deref(), Some("1.2.3"));
        // One that does not run there leaves the old one alone, and nothing else behind.
        here(in_shell(&upload("crucibled")), Some("#!/bin/sh\nexit 1\n")).await.unwrap_err();
        assert_eq!(look().await.daemon.as_deref(), Some("1.2.3"));
        assert_eq!(std::fs::read_dir(home.path().join(FOLDER)).unwrap().count(), 1);
    }
}
