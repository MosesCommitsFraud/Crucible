//! Servers that are looked after from here over SSH: whether they are on, what they use, their virtual machines and
//! their screens.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::model::Time;
use crate::secrets::SecretReference;

/// The machines of the system, not those of a user.
pub const LIBVIRT: &str = "qemu:///system";
pub const BROADCAST: &str = "255.255.255.255";
pub const WAKE_PORT: u16 = 9;
/// Where a VNC server in a guest listens if nothing else is said.
pub const VNC_PORT: u16 = 5900;
/// Where an RDP server listens.
pub const RDP_PORT: u16 = 3389;

/// What the machine itself keeps of its memory if nothing else is said, in MB.
pub const KEEPS: u32 = 2048;
/// How many copies agents may have on a machine if nothing else is said, and how much memory each, in MB.
pub const AGENT_COPIES: u32 = 3;
pub const AGENT_MEMORY: u32 = 16 * 1024;
/// What a copy keeps when others need memory, if nothing else is said, in MB.
pub const LEAST: u32 = 4096;
/// What a virtual machine can have: its memory in MB, and its processors.
pub const MEMORY: std::ops::RangeInclusive<u32> = 1024..=1024 * 1024;
pub const CPUS: std::ops::RangeInclusive<u32> = 1..=256;

/// A server as the user described it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// Letters, digits, `-` and `_`. It stays while the name changes.
    pub id: String,
    pub name: String,
    pub ssh: SshWay,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wake: Option<WakeWay>,
    /// Where libvirt is there, or [`LIBVIRT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub libvirt: Option<String>,
    /// Its own desktop. What is left out is found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<ScreenWay>,
    /// How to sign in to its desktop over RDP. A server for it that says so itself is found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rdp: Option<SignIn>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vms: Vec<MachineVm>,
    /// Virtual machines that new ones are made from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<Template>,
    /// The memory in MB that no copy gets, or [`KEEPS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keeps: Option<u32>,
    #[serde(default)]
    pub agents: AgentAccess,
}

/// A virtual machine with everything installed, which is never started itself while there are copies of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Template {
    pub id: String,
    pub name: String,
    /// What libvirt calls it.
    pub domain: String,
    /// The way into each copy. Its address is that of the copy.
    pub guest: Guest,
    /// Copies are named after one of these, or after the template and a number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// What a copy gets if nothing else is said: memory in MB, and processors.
    #[serde(default = "copy_memory")]
    pub memory: u32,
    #[serde(default = "copy_cpus")]
    pub cpus: u32,
    /// The memory in MB that a copy keeps when others need some, or [`LEAST`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub least: Option<u32>,
    /// Whether it is updated by itself while its machine is on and has nothing else to do.
    #[serde(default = "yes")]
    pub renews: bool,
    /// How its last update went.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub renewed: Option<Renewed>,
}

/// How an update of a template went. A failed one left it as it was.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Renewed {
    pub at: Time,
    /// Why nothing came of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What is new in it, and what could not be updated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub news: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<String>,
    /// From when the Crucible is that it got from this computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub built: Option<Time>,
}

fn yes() -> bool {
    true
}

fn copy_memory() -> u32 {
    8192
}

fn copy_cpus() -> u32 {
    4
}

/// How a virtual machine came from a template.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CopyOf {
    /// The id of the template.
    pub template: String,
    /// Names are used again, so this tells two copies apart.
    pub made: Time,
    /// The most it can have while it runs, in MB.
    pub memory: u32,
    pub cpus: u32,
    /// What it keeps when others need memory, or [`LEAST`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub least: Option<u32>,
    /// What it is to have for now, if that is less than it could.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<u32>,
    /// It never gives up memory for others.
    #[serde(default)]
    pub reserved: bool,
    /// An agent made it, so agents may also change and delete it.
    #[serde(default)]
    pub by_agent: bool,
    /// It has a name and keys of its own by now.
    #[serde(default)]
    pub ready: bool,
    /// What its user signs in with over RDP, once somebody looked at it that way. The daemon made it.
    #[serde(default, skip_serializing_if = "Password::is_none")]
    pub password: Password,
}

impl CopyOf {
    /// What it keeps in any case, in MB.
    pub fn keeps(&self) -> u32 {
        self.least.unwrap_or(LEAST).min(self.memory)
    }

    /// What it has while nobody else needs some of it, in MB.
    pub fn wants(&self) -> u32 {
        self.now.unwrap_or(self.memory).min(self.memory)
    }

    pub fn is_fine(&self) -> bool {
        let part = |it: Option<u32>| it.is_none_or(|it| MEMORY.contains(&it) && it <= self.memory);
        MEMORY.contains(&self.memory) && CPUS.contains(&self.cpus) && part(self.least) && part(self.now)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshWay {
    /// `user@host`, or a name from the SSH settings of the computer the daemon runs on.
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// The file with the key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The computer to go through.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump: Option<String>,
}

/// How it is woken over the network.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakeWay {
    pub mac: String,
    /// Or [`BROADCAST`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broadcast: Option<String>,
    /// Or [`WAKE_PORT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
}

/// Where a VNC server listens, as the machine sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenWay {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default)]
    pub password: Password,
}

/// How the user signs in to a desktop over RDP that is theirs, rather than one that the daemon let them into.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignIn {
    /// Or who comes in over SSH. It may be `DOMAIN\user` or an address of an account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// Or [`RDP_PORT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default)]
    pub password: Password,
}

impl SignIn {
    /// Without a user or a password nobody gets in.
    fn wrong(&self, or: Option<&str>) -> Option<Wrong> {
        let user = self.user.as_deref().or(or);
        let all = [
            (user.is_some_and(line), Wrong::RdpUser),
            (ok(&self.port, |it| *it > 0), Wrong::Port),
            (self.password != Password::None, Wrong::RdpPassword),
            (self.password.is_fine(), Wrong::Password),
        ];
        all.into_iter().find(|it| !it.0).map(|it| it.1)
    }
}

/// A password goes to the daemon and never comes back. Where one lies in a password manager is no secret.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Password {
    #[default]
    None,
    /// The one the daemon has.
    Kept,
    Is(String),
    /// Read there whenever it is needed.
    From(SecretReference),
}

impl Password {
    fn is_none(&self) -> bool {
        *self == Self::None
    }

    fn reads(&self, store: &str) -> bool {
        matches!(self, Self::From(it) if it.store == store)
    }

    fn is_fine(&self) -> bool {
        !matches!(self, Self::From(it) if !it.is_fine())
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::None => "None",
            Self::Kept => "Kept",
            Self::Is(_) => "Is(…)",
            Self::From(_) => "From(…)",
        })
    }
}

/// How `ssh` on the computer of the daemon gets into a machine or one of its virtual machines: what stands before `--`,
/// and the name after it. No secret is in it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WayIn {
    pub options: Vec<String>,
    pub target: String,
}

/// How a window signs in to a desktop over RDP, and where that listens for the machine itself.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Desktop {
    pub user: String,
    pub password: String,
    pub port: u16,
}

impl fmt::Debug for Desktop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Desktop").field("user", &self.user).field("port", &self.port).finish_non_exhaustive()
    }
}

/// A virtual machine that the user wants to see and use.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineVm {
    pub id: String,
    pub name: String,
    /// What libvirt calls it.
    pub domain: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guest: Option<Guest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<VmScreen>,
    /// How to sign in to its desktop over RDP. A copy of a template needs none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rdp: Option<SignIn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<CopyOf>,
}

/// The SSH server inside of a virtual machine, reached through the machine it runs on.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guest {
    #[serde(default)]
    pub windows: bool,
    /// As the machine sees it. libvirt is asked if it is left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmScreen {
    /// A VNC server inside of the guest, rather than the screen that libvirt shows.
    #[serde(default)]
    pub inside: bool,
    #[serde(flatten)]
    pub way: ScreenWay,
}

/// What agents may do with a machine and its virtual machines: nothing, unless the user allows it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentAccess {
    /// Its state and pictures of its screens.
    pub see: bool,
    /// Commands and files.
    pub run: bool,
    pub power: bool,
    /// The pointer and the keys of its screens.
    pub control: bool,
    /// Copies of templates: to make them, and to change and delete those that agents made.
    pub copies: bool,
    /// How many there may be at the same time, or [`AGENT_COPIES`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub most_copies: Option<u32>,
    /// How much memory each may have in MB, or [`AGENT_MEMORY`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub most_memory: Option<u32>,
    /// For what they start, virtual machines of the user may give up memory that they do not need.
    pub shares: bool,
}

impl AgentAccess {
    pub fn any(self) -> bool {
        self.see || self.run || self.power || self.control || self.copies
    }
}

/// What of a description cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Wrong {
    Id,
    Name,
    Target,
    Key,
    Jump,
    Mac,
    Broadcast,
    Libvirt,
    ScreenHost,
    VmName,
    Domain,
    GuestAddress,
    GuestUser,
    /// Where the password of a screen lies.
    Password,
    /// The name of a copy.
    CopyName,
    /// Memory or processors.
    Size,
    /// Nobody is said to sign in over RDP.
    RdpUser,
    RdpPassword,
    #[serde(other)]
    Port,
}

impl Machine {
    /// The first thing that cannot be used. What it says goes into command lines, so nothing passes that `ssh` or a
    /// shell would read as something else.
    pub fn wrong(&self) -> Option<Wrong> {
        let own = [
            (id(&self.id), Wrong::Id),
            (line(&self.name), Wrong::Name),
            (destination(&self.ssh.target), Wrong::Target),
            (ok(&self.ssh.port, |it| *it > 0), Wrong::Port),
            (ok(&self.ssh.key, |it| key(it)), Wrong::Key),
            (ok(&self.ssh.jump, |it| destination(it)), Wrong::Jump),
            (ok(&self.wake, |it| mac(&it.mac).is_some()), Wrong::Mac),
            (
                ok(&self.wake, |it| ok(&it.broadcast, |it| it.parse::<std::net::Ipv4Addr>().is_ok())),
                Wrong::Broadcast,
            ),
            (ok(&self.wake, |it| ok(&it.port, |it| *it > 0)), Wrong::Port),
            (ok(&self.libvirt, |it| uri(it)), Wrong::Libvirt),
            (ok(&self.screen, |it| ok(&it.host, |it| host(it))), Wrong::ScreenHost),
            (ok(&self.screen, |it| ok(&it.port, |it| *it > 0)), Wrong::Port),
            (ok(&self.screen, |it| it.password.is_fine()), Wrong::Password),
        ];
        let rdp = self.rdp.as_ref().and_then(|it| it.wrong(self.ssh.user()));
        let twice =
            self.vms.iter().enumerate().any(|(at, it)| self.vms[..at].iter().any(|to| to.id == it.id));
        let known = |at: usize| self.templates[..at].iter().any(|it| it.id == self.templates[at].id);
        let twice = twice || (0..self.templates.len()).any(known);
        let sizes = [self.keeps.map(|it| it.max(1024)), self.agents.most_memory];
        let sizes = sizes.iter().flatten().all(|it| MEMORY.contains(it));
        let own = own.into_iter().chain([(!twice, Wrong::Id), (sizes, Wrong::Size)]);
        let own = own.into_iter().find(|it| !it.0).map(|it| it.1).or(rdp);
        let vms = || self.vms.iter().find_map(MachineVm::wrong);
        own.or_else(vms).or_else(|| self.templates.iter().find_map(Template::wrong))
    }

    /// Whether this is a template with copies, which would break if it changed.
    pub fn is_in_use(&self, domain: &str) -> bool {
        let template = self.templates.iter().find(|it| it.domain == domain);
        let of = |vm: &MachineVm| vm.copy.as_ref().map(|it| it.template.clone());
        template.is_some_and(|it| self.vms.iter().any(|vm| of(vm).as_ref() == Some(&it.id)))
    }

    /// As a window may see it.
    pub fn veiled(mut self) -> Self {
        for password in self.passwords_mut().filter(|it| matches!(it, Password::Is(_))) {
            *password = Password::Kept;
        }
        self
    }

    fn passwords_mut(&mut self) -> impl Iterator<Item = &mut Password> {
        let vms = self.vms.iter_mut().flat_map(|it| {
            let screen = it.screen.as_mut().map(|it| &mut it.way.password);
            let rdp = it.rdp.as_mut().map(|it| &mut it.password);
            screen.into_iter().chain(rdp).chain(it.copy.as_mut().map(|it| &mut it.password))
        });
        let rdp = self.rdp.as_mut().map(|it| &mut it.password);
        self.screen.iter_mut().map(|it| &mut it.password).chain(rdp).chain(vms)
    }

    /// Whether one of its passwords is read from this account of a password manager.
    pub fn reads(&self, store: &str) -> bool {
        let vms = self.vms.iter().filter_map(|it| Some(&it.screen.as_ref()?.way.password));
        let rdp = self.vms.iter().map(|it| &it.rdp).chain([&self.rdp]).flatten().map(|it| &it.password);
        self.screen.iter().map(|it| &it.password).chain(vms).chain(rdp).any(|it| it.reads(store))
    }

    /// Nothing is read from that account any more.
    pub fn forget_secrets(&mut self, store: &str) {
        // Nobody can sign in without a password.
        for rdp in self.vms.iter_mut().map(|it| &mut it.rdp).chain([&mut self.rdp]) {
            rdp.take_if(|it| it.password.reads(store));
        }
        for password in self.passwords_mut().filter(|it| it.reads(store)) {
            *password = Password::None;
        }
    }

    /// Puts the passwords back that a window left as they were, and copies that it does not know of. They only go when
    /// they are deleted.
    pub fn unveiled(mut self, before: Option<&Self>) -> Self {
        let known = |password: Option<&Password>| match password {
            Some(it @ (Password::Is(_) | Password::From(_))) => it.clone(),
            _ => Password::None,
        };
        if let Some(screen) = self.screen.as_mut().filter(|it| it.password == Password::Kept) {
            screen.password = known(before.and_then(|it| Some(&it.screen.as_ref()?.password)));
        }
        if let Some(rdp) = self.rdp.as_mut().filter(|it| it.password == Password::Kept) {
            rdp.password = known(before.and_then(|it| Some(&it.rdp.as_ref()?.password)));
        }
        for vm in &mut self.vms {
            let old = before.and_then(|it| it.vms.iter().find(|it| it.id == vm.id));
            if let Some(screen) = vm.screen.as_mut().filter(|it| it.way.password == Password::Kept) {
                screen.way.password = known(old.and_then(|it| Some(&it.screen.as_ref()?.way.password)));
            }
            if let Some(rdp) = vm.rdp.as_mut().filter(|it| it.password == Password::Kept) {
                rdp.password = known(old.and_then(|it| Some(&it.rdp.as_ref()?.password)));
            }
        }
        for old in before.into_iter().flat_map(|it| &it.vms).filter(|it| it.copy.is_some()) {
            match self.vms.iter_mut().find(|it| it.id == old.id) {
                Some(vm) => (vm.domain, vm.copy) = (old.domain.clone(), old.copy.clone()),
                None => self.vms.push(old.clone()),
            }
        }
        // Only the daemon knows how an update went.
        for it in &mut self.templates {
            let old = before.and_then(|before| before.templates.iter().find(|old| old.id == it.id));
            it.renewed = old.and_then(|it| it.renewed.clone());
        }
        self
    }
}

impl Template {
    fn wrong(&self) -> Option<Wrong> {
        let vm = MachineVm {
            id: self.id.clone(),
            name: self.name.clone(),
            domain: self.domain.clone(),
            guest: Some(self.guest.clone()),
            ..MachineVm::default()
        };
        let names = self.names.iter().all(|it| copy_name(it));
        let size = MEMORY.contains(&self.memory) && CPUS.contains(&self.cpus);
        let size = size && self.least.is_none_or(|it| MEMORY.contains(&it) && it <= self.memory);
        let own = || [(names, Wrong::CopyName), (size, Wrong::Size)].into_iter().find(|it| !it.0);
        vm.wrong().or_else(|| own().map(|it| it.1))
    }
}

/// Whether a copy can be called that, in libvirt and as a computer with Windows.
pub fn copy_name(it: &str) -> bool {
    let fine = it.bytes().all(|it| it.is_ascii_lowercase() || it.is_ascii_digit() || it == b'-');
    (1..=15).contains(&it.len())
        && fine
        && it.starts_with(|it: char| it.is_ascii_lowercase())
        && !it.ends_with('-')
}

impl SshWay {
    /// Who comes in, if the target says so.
    pub fn user(&self) -> Option<&str> {
        self.target.rsplit_once('@').map(|it| it.0)
    }
}

impl MachineVm {
    fn wrong(&self) -> Option<Wrong> {
        let all = [
            (id(&self.id), Wrong::Id),
            (line(&self.name), Wrong::VmName),
            (
                !self.domain.starts_with('-')
                    && line(&self.domain)
                    && !self.domain.contains(char::is_whitespace),
                Wrong::Domain,
            ),
            (ok(&self.guest, |it| ok(&it.address, |it| destination(it))), Wrong::GuestAddress),
            (ok(&self.guest, |it| ok(&it.user, |it| user(it))), Wrong::GuestUser),
            (ok(&self.guest, |it| ok(&it.port, |it| *it > 0)), Wrong::Port),
            (ok(&self.guest, |it| ok(&it.key, |it| key(it))), Wrong::Key),
            (ok(&self.screen, |it| ok(&it.way.host, |it| host(it))), Wrong::ScreenHost),
            (ok(&self.screen, |it| ok(&it.way.port, |it| *it > 0)), Wrong::Port),
            (ok(&self.screen, |it| it.way.password.is_fine()), Wrong::Password),
        ];
        let user = self.guest.as_ref().and_then(|it| it.user.as_deref());
        let rdp = || self.rdp.as_ref().and_then(|it| it.wrong(user));
        all.into_iter().find(|it| !it.0).map(|it| it.1).or_else(rdp)
    }
}

/// What is left out is fine.
fn ok<T>(it: &Option<T>, check: impl Fn(&T) -> bool) -> bool {
    it.as_ref().is_none_or(check)
}

fn id(it: &str) -> bool {
    let signs = it.bytes().all(|it| it.is_ascii_alphanumeric() || it == b'-' || it == b'_');
    (1..=64).contains(&it.len()) && signs && !it.starts_with(['-', '_'])
}

fn line(it: &str) -> bool {
    !it.trim().is_empty() && it.len() <= 200 && !it.contains(char::is_control)
}

/// A name from the SSH settings, `user@host`, or an address with brackets.
fn destination(it: &str) -> bool {
    let fine = it.bytes().all(|it| it.is_ascii_alphanumeric() || b"_.@:%[]-".contains(&it));
    (1..=253).contains(&it.len()) && fine && !it.starts_with('-')
}

fn user(it: &str) -> bool {
    let fine = it.bytes().all(|it| it.is_ascii_alphanumeric() || b"_.-".contains(&it));
    (1..=64).contains(&it.len()) && fine && !it.starts_with('-')
}

/// A path may have spaces, but nothing that a shell acts on.
fn key(it: &str) -> bool {
    line(it) && !it.starts_with('-') && !it.contains(['"', '\'', '`', '$', ';', '|', '&', '<', '>', '%'])
}

fn uri(it: &str) -> bool {
    let Some((scheme, rest)) = it.split_once("://") else { return false };
    let signs =
        scheme.bytes().all(|it| it.is_ascii_lowercase() || it.is_ascii_digit() || b"+.-".contains(&it));
    signs
        && scheme.starts_with(|it: char| it.is_ascii_lowercase())
        && !rest.contains(|it: char| it.is_whitespace() || it.is_control() || it == '\'' || it == '"')
}

/// The name of a computer, or an address, the newer kind in brackets.
fn host(it: &str) -> bool {
    if let Some(inner) = it.strip_prefix('[').and_then(|it| it.strip_suffix(']')) {
        return inner.parse::<std::net::Ipv6Addr>().is_ok();
    }
    let part = |it: &str| {
        !it.is_empty()
            && it.bytes().all(|it| it.is_ascii_alphanumeric() || it == b'-')
            && !it.starts_with('-')
            && !it.ends_with('-')
    };
    it.len() <= 253 && it.split('.').all(part)
}

/// The six bytes in `00:00:5E:00:53:01`, with other signs between them or none.
pub fn mac(it: &str) -> Option<[u8; 6]> {
    let it = it.trim();
    if !it.bytes().all(|it| it.is_ascii_hexdigit() || b":.- ".contains(&it)) {
        return None;
    }
    let digits: Vec<u8> = it.chars().filter_map(|it| it.to_digit(16)).map(|it| it as u8).collect();
    let bytes: Vec<u8> = digits.chunks(2).map(|it| it.iter().fold(0, |all, it| all << 4 | it)).collect();
    (digits.len() == 12).then(|| bytes.try_into().ok()).flatten()
}

/// A machine and what is known of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MachineNow {
    pub machine: Machine,
    /// What was found at the last look, if there was one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<MachineSeen>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub doing: Option<Doing>,
    /// By the id of the virtual machine.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vms_doing: BTreeMap<String, Doing>,
    /// How far the updates of its templates are, by the id of the template.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub renewing: BTreeMap<String, RenewStep>,
    /// The screens an agent uses right now: of these virtual machines, `None` for the machine's own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agent_uses: Vec<Option<String>>,
}

/// What an update of a template does right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenewStep {
    /// Another template of the machine comes first.
    Waiting,
    Waking,
    /// A copy is made that gets the updates.
    Copying,
    /// The updates of the system, which may take an hour.
    System,
    Checking,
    /// The template takes over what the copy has.
    Keeping,
    /// The copies that run get Crucible and the agents.
    Copies,
    #[serde(other)]
    Programs,
}

/// Something that was started and is not done yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Doing {
    Starting,
    Stopping,
    /// A copy of a template is made.
    Creating,
    Deleting,
    #[serde(other)]
    Restarting,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answers {
    Yes,
    /// Nothing is at that address: it is off, asleep or not in the network.
    #[default]
    No,
    /// It is there, but the look at it failed.
    #[serde(other)]
    Badly,
}

/// What a look at a machine found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MachineSeen {
    pub at: Time,
    pub answers: Answers,
    /// Why it does not answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<HostSeen>,
    /// Why there are no virtual machines to see.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_libvirt: Option<String>,
    /// Those the user described first, then all others.
    #[serde(default)]
    pub vms: Vec<VmSeen>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HostSeen {
    pub name: String,
    pub system: String,
    /// Seconds since it started.
    pub up: u64,
    /// The port of a VNC server that shows no virtual machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<u16>,
    #[serde(default)]
    pub used: Used,
}

/// What of a computer is in use. What could not be read is left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpus: Option<u32>,
    /// All processors together, from 0 to 100.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cpu: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_free: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_free: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<CardUsed>,
}

/// A graphics card.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardUsed {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_used: Option<u64>,
    /// In degrees Celsius.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warm: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VmRuns {
    Running,
    Paused,
    Off,
    Stopping,
    Crashed,
    Asleep,
    #[default]
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VmSeen {
    pub domain: String,
    /// `None` for one that the user did not describe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub runs: VmRuns,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// It shows a screen, from libvirt or from a server inside of it.
    #[serde(default)]
    pub screen: FoundScreen,
    #[serde(default)]
    pub used: Used,
    /// Whether the guest let the daemon in. `None` if no way in is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub let_in: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FoundScreen {
    Libvirt,
    /// The port of a VNC server inside of the guest.
    Inside(u16),
    #[default]
    #[serde(other)]
    None,
}

/// What is done to a machine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineAct {
    /// Looks at it now.
    Look,
    /// Wakes it and waits until it answers.
    Wake,
    /// Its virtual machines are shut down first.
    ShutDown,
    Restart,
    Vm {
        vm: String,
        act: VmPower,
    },
    /// Makes a copy of a template, starts it and waits until it is ready. What is left out is chosen.
    Copy {
        template: String,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        memory: Option<u32>,
        #[serde(default)]
        cpus: Option<u32>,
        /// Others may give up memory for it that they do not need. Otherwise it is only said which could.
        #[serde(default)]
        share: bool,
    },
    /// Gives a copy another size. What it can have at most and its processors only change while it is off, all else at
    /// once. See [`CopyOf`].
    Resize {
        vm: String,
        memory: u32,
        cpus: u32,
        #[serde(default)]
        least: Option<u32>,
        #[serde(default)]
        now: Option<u32>,
        #[serde(default)]
        reserved: bool,
    },
    /// Deletes a copy with its disk. It stays if there is work in it that was not pushed, or if nobody can look, unless
    /// `unsaved` says that this may go too.
    Delete {
        vm: String,
        #[serde(default)]
        unsaved: bool,
        /// What was in it and is on another computer by now, so it keeps nothing.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        moved: Option<Moved>,
    },
    /// Starts to update a template and does not wait for the end. A machine that is off is woken for it and turned off
    /// again. The template only changes once everything works in a copy of it.
    Renew {
        template: String,
    },
}

/// The work of a thread that was handed over: its folder there, and its last commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Moved {
    pub folder: String,
    pub head: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VmPower {
    Start,
    /// The same, and others may give up memory for it that they do not need.
    StartSharing,
    /// Asks the guest.
    ShutDown,
    Reboot,
    /// Pulls the plug.
    PowerOff,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine() -> Machine {
        Machine {
            id: "server".into(),
            name: "Home server".into(),
            ssh: SshWay { target: "anna@server".into(), ..SshWay::default() },
            vms: vec![MachineVm {
                id: "win11".into(),
                name: "Windows 11".into(),
                domain: "win11".into(),
                ..MachineVm::default()
            }],
            ..Machine::default()
        }
    }

    #[test]
    fn nothing_passes_that_a_shell_would_read_as_something_else() {
        assert_eq!(machine().wrong(), None);
        type Change = fn(&mut Machine);
        let changes: [(Change, Wrong); 14] = [
            (|it| it.id = "a/b".into(), Wrong::Id),
            (|it| it.name = " ".into(), Wrong::Name),
            (|it| it.ssh.target = "-oProxyCommand=x".into(), Wrong::Target),
            (|it| it.ssh.target = "a b".into(), Wrong::Target),
            (|it| it.ssh.target = "a;reboot".into(), Wrong::Target),
            (|it| it.ssh.port = Some(0), Wrong::Port),
            (|it| it.ssh.key = Some("~/.ssh/$(x)".into()), Wrong::Key),
            (|it| it.ssh.jump = Some("-J".into()), Wrong::Jump),
            (|it| it.libvirt = Some("qemu:///it's".into()), Wrong::Libvirt),
            (|it| it.wake = Some(WakeWay { mac: "00:11".into(), ..WakeWay::default() }), Wrong::Mac),
            (
                |it| it.screen = Some(ScreenWay { host: Some("a -b".into()), ..ScreenWay::default() }),
                Wrong::ScreenHost,
            ),
            (|it| it.vms[0].domain = "-c".into(), Wrong::Domain),
            (
                |it| it.vms[0].guest = Some(Guest { user: Some("a@b".into()), ..Guest::default() }),
                Wrong::GuestUser,
            ),
            (|it| it.vms.push(it.vms[0].clone()), Wrong::Id),
        ];
        for (change, wrong) in changes {
            let mut it = machine();
            change(&mut it);
            assert_eq!(it.wrong(), Some(wrong), "{it:?}");
        }
        let mut fine = machine();
        fine.ssh.key = Some("C:/Users/me/my keys/id_ed25519".into());
        fine.ssh.target = "anna@[2001:db8::1]".into();
        fine.screen =
            Some(ScreenWay { host: Some("[::1]".into()), port: Some(5901), ..ScreenWay::default() });
        assert_eq!(fine.wrong(), None);
    }

    #[test]
    fn an_address_of_a_card_is_read_however_it_is_written() {
        let bytes = Some([0, 0, 0x5e, 0, 0x53, 1]);
        for written in ["00:00:5E:00:53:01", "00-00-5e-00-53-01", "0000.5E00.5301", " 00005E005301 "] {
            assert_eq!(mac(written), bytes, "{written}");
        }
        for written in ["", "00:00:5E:00:53", "00:00:5E:00:53:0g", "00:00:5E:00:53:01:02"] {
            assert_eq!(mac(written), None, "{written}");
        }
    }

    #[test]
    fn a_password_stays_with_the_daemon() {
        let way = |password| ScreenWay { password, ..ScreenWay::default() };
        let mut kept = machine();
        kept.screen = Some(way(Password::Is("secret".into())));
        kept.vms[0].screen = Some(VmScreen { inside: true, way: way(Password::Is("other".into())) });
        let seen = kept.clone().veiled();
        let said = serde_json::to_string(&seen).unwrap();
        assert!(!said.contains("secret") && !said.contains("other"), "{said}");
        assert!(!format!("{kept:?}").contains("secret"));
        assert_eq!(seen.clone().unveiled(Some(&kept)), kept);
        // One that is new, taken away, or of a machine nobody knows.
        let mut changed = seen.clone();
        changed.screen = Some(way(Password::Is("new".into())));
        changed.vms[0].screen = Some(VmScreen { inside: true, way: way(Password::None) });
        assert_eq!(changed.clone().unveiled(Some(&kept)), changed);
        assert_eq!(seen.unveiled(None).screen, Some(way(Password::None)));
    }

    #[test]
    fn a_window_that_does_not_know_a_copy_leaves_it() {
        let copy = CopyOf { template: "bob".into(), made: 5, memory: 8192, cpus: 4, ..CopyOf::default() };
        let mut kept = machine();
        let rob =
            MachineVm { id: "rob".into(), name: "Rob".into(), domain: "rob".into(), ..MachineVm::default() };
        kept.vms.push(MachineVm { copy: Some(copy), ..rob });
        assert_eq!(machine().unveiled(Some(&kept)), kept);
        // It may get another name to show, and nothing else.
        let mut renamed = kept.clone();
        renamed.vms[1] =
            MachineVm { name: "Robert".into(), domain: "win11".into(), copy: None, ..kept.vms[1].clone() };
        kept.vms[1].name = "Robert".into();
        assert_eq!(renamed.unveiled(Some(&kept)), kept);
    }

    #[test]
    fn a_template_says_how_copies_are() {
        let json = r#"{"id":"bob","name":"Bob","domain":"bob","guest":{"windows":true}}"#;
        let bob: Template = serde_json::from_str(json).unwrap();
        assert_eq!((bob.memory, bob.cpus, bob.wrong()), (8192, 4, None));
        for name in ["", "Rob", "1rob", "rob-", "a b", "sixteen-letters-"] {
            let bob = Template { names: vec!["rob".into(), name.into()], ..bob.clone() };
            assert_eq!(bob.wrong(), Some(Wrong::CopyName), "{name}");
        }
        assert_eq!(Template { memory: 512, ..bob.clone() }.wrong(), Some(Wrong::Size));
        let twice = Machine { templates: vec![bob.clone(), bob], ..machine() };
        assert_eq!(twice.wrong(), Some(Wrong::Id));
    }

    #[test]
    fn a_machine_survives_its_way_and_needs_little() {
        let json = r#"{"id":"a","name":"A","ssh":{"target":"a"}}"#;
        let least: Machine = serde_json::from_str(json).unwrap();
        assert!(!least.agents.any());
        assert_eq!(least.wrong(), None);
        let mut all = machine();
        all.vms[0].screen = Some(VmScreen { inside: true, way: ScreenWay::default() });
        all.vms[0].guest = Some(Guest { windows: true, ..Guest::default() });
        assert_eq!(serde_json::from_str::<Machine>(&serde_json::to_string(&all).unwrap()).unwrap(), all);
        let found = [FoundScreen::Libvirt, FoundScreen::Inside(5901), FoundScreen::None];
        let said = serde_json::to_string(&found).unwrap();
        assert_eq!(serde_json::from_str::<[FoundScreen; 3]>(&said).unwrap(), found);
    }
}
