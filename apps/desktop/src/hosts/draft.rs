//! A machine as it is typed into its dialog. What is half written stays as it is until it makes sense.

use crucible_proto::Failure;
use crucible_proto::machine::{
    AgentAccess, CopyOf, Guest, Machine, MachineSeen, MachineVm, Password, ScreenWay, SignIn, SshWay,
    Template, VmScreen, WakeWay, Wrong,
};
use rune::TextEdit;

use super::copies::{gigabytes, megabytes};
use crate::handing::Home;
use crate::secrets::Source;

/// The fields for a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Target,
    Key,
    Port,
    Jump,
    Mac,
    Broadcast,
    WakePort,
    ScreenHost,
    ScreenPort,
    ScreenPassword,
    Libvirt,
    /// The memory that no copy of a template gets.
    Keeps,
    MostCopies,
    MostMemory,
    RdpUser,
    RdpPort,
    RdpPassword,
}

/// The fields for a template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateField {
    Name,
    Domain,
    User,
    Key,
    Names,
    Memory,
    Cpus,
    Least,
}

/// The fields for one of its virtual machines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmField {
    Name,
    Domain,
    Address,
    User,
    Port,
    Key,
    ScreenHost,
    ScreenPort,
    ScreenPassword,
    RdpUser,
    RdpPort,
    RdpPassword,
}

/// Which field of the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Own(Field),
    /// Of the virtual machine in this place.
    Vm(usize, VmField),
    /// Of the template in this place.
    Template(usize, TemplateField),
}

/// What a guest runs, if the daemon may go in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Inside {
    #[default]
    Nothing,
    Windows,
    Linux,
}

/// Where the screen of a virtual machine is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScreenAt {
    #[default]
    Found,
    Libvirt,
    Guest,
}

impl Inside {
    pub const ALL: [Self; 3] = [Self::Nothing, Self::Windows, Self::Linux];
}

impl ScreenAt {
    pub const ALL: [Self; 3] = [Self::Found, Self::Libvirt, Self::Guest];
}

/// What is known of a password beside its field.
#[derive(Clone, Default)]
pub struct Word {
    /// The daemon has one, which is not shown.
    pub kept: bool,
    pub from: Source,
}

impl Word {
    fn of(it: Option<&Password>) -> Self {
        let from = match it {
            Some(Password::From(it)) => Source::of(Some(it)),
            _ => Source::default(),
        };
        Self { kept: matches!(it, Some(Password::Is(_) | Password::Kept)), from }
    }

    /// An emptied field leaves the password as it was. There is a button that takes it away.
    fn password(&self, field: &TextEdit) -> Password {
        if let Some(from) = self.from.reference() {
            return Password::From(from);
        }
        match (field.text.is_empty(), self.kept) {
            (false, _) => Password::Is(field.text.clone()),
            (true, true) => Password::Kept,
            (true, false) => Password::None,
        }
    }

    /// How to sign in over RDP, if anything is said about it.
    fn sign_in(&self, user: &TextEdit, at: &TextEdit, field: &TextEdit) -> Result<Option<SignIn>, Wrong> {
        let it = SignIn { user: said(user), port: port(at)?, password: self.password(field) };
        Ok((it != SignIn::default()).then_some(it))
    }
}

/// Edited before it is saved.
#[derive(Clone, Default)]
pub struct VmDraft {
    /// Empty until it is saved.
    id: String,
    fields: [TextEdit; 12],
    pub inside: Inside,
    pub screen: ScreenAt,
    /// The passwords of its screen and of its desktop.
    pub vnc: Word,
    pub rdp: Word,
    /// Whether the sign-in for its desktop is unfolded.
    pub signs_in: bool,
    /// It was made from a template, and is changed on the page rather than here.
    pub copy: Option<CopyOf>,
}

#[derive(Clone, Default)]
pub struct TemplateDraft {
    /// Empty until it is saved.
    id: String,
    fields: [TextEdit; 8],
    /// What has no field.
    guest: Guest,
    pub renews: bool,
}

/// What came of trying it, or of saving it.
pub enum Tested {
    Running,
    Seen(Box<MachineSeen>),
    Failed(Failure),
}

#[derive(Default)]
pub struct Draft {
    pub home: Home,
    /// Empty for a new one.
    pub id: String,
    fields: [TextEdit; 18],
    /// Whether the options for SSH are unfolded.
    pub options: bool,
    /// The passwords of its own screen and desktop.
    pub vnc: Word,
    pub rdp: Word,
    /// Whether the sign-in for its desktop is unfolded.
    pub signs_in: bool,
    pub vms: Vec<VmDraft>,
    pub templates: Vec<TemplateDraft>,
    pub agents: AgentAccess,
    tested: Option<Tested>,
    /// What the fields for the machine itself said then.
    tried: Vec<String>,
    pub saving: bool,
}

fn edit(it: Option<&str>) -> TextEdit {
    TextEdit::new(it.unwrap_or_default())
}

fn number(it: Option<u16>) -> TextEdit {
    TextEdit::new(it.map(|it| it.to_string()).unwrap_or_default())
}

fn said(it: &TextEdit) -> Option<String> {
    Some(it.text.trim().to_owned()).filter(|it| !it.is_empty())
}

fn port(it: &TextEdit) -> Result<Option<u16>, Wrong> {
    said(it).map(|it| it.parse().map_err(|_| Wrong::Port)).transpose()
}

/// A readable id made of `name` that is not `taken`, such as `home-server-2`.
fn free_id(name: &str, taken: &[String], or: &str) -> String {
    let mut id = String::new();
    for sign in name.to_lowercase().chars() {
        match sign {
            'ä' => id.push_str("ae"),
            'ö' => id.push_str("oe"),
            'ü' => id.push_str("ue"),
            'ß' => id.push_str("ss"),
            _ if sign.is_ascii_alphanumeric() => id.push(sign),
            _ if id.ends_with('-') || id.is_empty() => {}
            _ => id.push('-'),
        }
    }
    id.truncate(56);
    let id = Some(id.trim_end_matches('-')).filter(|it| !it.is_empty()).unwrap_or(or).to_owned();
    let mut numbered = (2..).map(|it| format!("{id}-{it}"));
    if taken.contains(&id) { numbered.find(|it| !taken.contains(it)).unwrap_or(id) } else { id }
}

impl VmDraft {
    pub fn found(domain: &str) -> Self {
        let mut it = Self::default();
        *it.field(VmField::Name) = edit(Some(domain));
        *it.field(VmField::Domain) = edit(Some(domain));
        it
    }

    fn of(vm: &MachineVm) -> Self {
        let (guest, way) = (vm.guest.as_ref(), vm.screen.as_ref().map(|it| &it.way));
        Self {
            id: vm.id.clone(),
            fields: [
                edit(Some(&vm.name)),
                edit(Some(&vm.domain)),
                edit(guest.and_then(|it| it.address.as_deref())),
                edit(guest.and_then(|it| it.user.as_deref())),
                number(guest.and_then(|it| it.port)),
                edit(guest.and_then(|it| it.key.as_deref())),
                edit(way.and_then(|it| it.host.as_deref())),
                number(way.and_then(|it| it.port)),
                TextEdit::default(),
                edit(vm.rdp.as_ref().and_then(|it| it.user.as_deref())),
                number(vm.rdp.as_ref().and_then(|it| it.port)),
                TextEdit::default(),
            ],
            inside: match guest {
                None => Inside::Nothing,
                Some(it) if it.windows => Inside::Windows,
                Some(_) => Inside::Linux,
            },
            screen: match &vm.screen {
                None => ScreenAt::Found,
                Some(it) if it.inside => ScreenAt::Guest,
                Some(_) => ScreenAt::Libvirt,
            },
            vnc: Word::of(way.map(|it| &it.password)),
            rdp: Word::of(vm.rdp.as_ref().map(|it| &it.password)),
            signs_in: vm.rdp.is_some(),
            copy: vm.copy.clone(),
        }
    }

    pub fn field(&mut self, it: VmField) -> &mut TextEdit {
        &mut self.fields[it as usize]
    }

    pub fn shows(&self, it: VmField) -> &TextEdit {
        &self.fields[it as usize]
    }

    fn vm(&self, taken: &[String]) -> Result<MachineVm, Wrong> {
        let of = |it| said(self.shows(it));
        let domain = of(VmField::Domain).unwrap_or_default();
        let name = of(VmField::Name).unwrap_or_else(|| domain.clone());
        let guest = match self.inside {
            Inside::Nothing => None,
            inside => Some(Guest {
                windows: inside == Inside::Windows,
                address: of(VmField::Address),
                user: of(VmField::User),
                port: port(self.shows(VmField::Port))?,
                key: of(VmField::Key),
            }),
        };
        let screen = match self.screen {
            ScreenAt::Found => None,
            at => Some(VmScreen {
                inside: at == ScreenAt::Guest,
                way: ScreenWay {
                    host: of(VmField::ScreenHost),
                    port: port(self.shows(VmField::ScreenPort))?,
                    password: self.vnc.password(self.shows(VmField::ScreenPassword)),
                },
            }),
        };
        let [user, at, field] =
            [VmField::RdpUser, VmField::RdpPort, VmField::RdpPassword].map(|it| self.shows(it));
        let rdp = self.rdp.sign_in(user, at, field)?;
        let id = if self.id.is_empty() { free_id(&name, taken, "vm") } else { self.id.clone() };
        Ok(MachineVm { id, name, domain, guest, screen, rdp, copy: self.copy.clone() })
    }
}

impl TemplateDraft {
    /// Windows with programs in it, as most are.
    pub fn new() -> Self {
        let fresh = Template {
            guest: Guest { windows: true, ..Guest::default() },
            memory: 8192,
            cpus: 4,
            renews: true,
            ..Template::default()
        };
        Self::of(&fresh)
    }

    fn of(it: &Template) -> Self {
        Self {
            id: it.id.clone(),
            fields: [
                edit(Some(&it.name)),
                edit(Some(&it.domain)),
                edit(it.guest.user.as_deref()),
                edit(it.guest.key.as_deref()),
                edit(Some(&it.names.join(", "))),
                edit(Some(&gigabytes(it.memory))),
                edit(Some(&it.cpus.to_string())),
                edit(it.least.map(gigabytes).as_deref()),
            ],
            guest: it.guest.clone(),
            renews: it.renews,
        }
    }

    fn template(&self, taken: &[String]) -> Result<Template, Wrong> {
        let of = |it: TemplateField| said(&self.fields[it as usize]);
        let domain = of(TemplateField::Domain).unwrap_or_default();
        let name = of(TemplateField::Name).unwrap_or_else(|| domain.clone());
        let names = of(TemplateField::Names).unwrap_or_default().to_lowercase();
        let names = names.split([',', ' ', ';']).filter(|it| !it.is_empty()).map(str::to_owned).collect();
        let cpus = of(TemplateField::Cpus).unwrap_or_default().parse().map_err(|_| Wrong::Size)?;
        Ok(Template {
            id: if self.id.is_empty() { free_id(&name, taken, "template") } else { self.id.clone() },
            name,
            domain,
            guest: Guest { user: of(TemplateField::User), key: of(TemplateField::Key), ..self.guest.clone() },
            names,
            memory: megabytes(&of(TemplateField::Memory).unwrap_or_default()).ok_or(Wrong::Size)?,
            cpus,
            least: memory(&self.fields[TemplateField::Least as usize])?,
            renews: self.renews,
            // The daemon keeps what it knows.
            renewed: None,
        })
    }
}

/// Memory in MB from a field in GB that may be empty.
fn memory(it: &TextEdit) -> Result<Option<u32>, Wrong> {
    said(it).map(|it| megabytes(&it).ok_or(Wrong::Size)).transpose()
}

impl Draft {
    pub fn new(home: Home) -> Self {
        Self { home, ..Self::default() }
    }

    pub fn of(home: Home, it: &Machine) -> Self {
        let (wake, screen) = (it.wake.as_ref(), it.screen.as_ref());
        Self {
            home,
            id: it.id.clone(),
            fields: [
                edit(Some(&it.name)),
                edit(Some(&it.ssh.target)),
                edit(it.ssh.key.as_deref()),
                number(it.ssh.port),
                edit(it.ssh.jump.as_deref()),
                edit(wake.map(|it| it.mac.as_str())),
                edit(wake.and_then(|it| it.broadcast.as_deref())),
                number(wake.and_then(|it| it.port)),
                edit(screen.and_then(|it| it.host.as_deref())),
                number(screen.and_then(|it| it.port)),
                TextEdit::default(),
                edit(it.libvirt.as_deref()),
                edit(it.keeps.map(gigabytes).as_deref()),
                edit(it.agents.most_copies.map(|it| it.to_string()).as_deref()),
                edit(it.agents.most_memory.map(gigabytes).as_deref()),
                edit(it.rdp.as_ref().and_then(|it| it.user.as_deref())),
                number(it.rdp.as_ref().and_then(|it| it.port)),
                TextEdit::default(),
            ],
            options: it.ssh.port.is_some() || it.ssh.key.is_some() || it.ssh.jump.is_some(),
            vnc: Word::of(screen.map(|it| &it.password)),
            rdp: Word::of(it.rdp.as_ref().map(|it| &it.password)),
            signs_in: it.rdp.is_some(),
            vms: it.vms.iter().map(VmDraft::of).collect(),
            templates: it.templates.iter().map(TemplateDraft::of).collect(),
            agents: it.agents,
            tested: None,
            tried: Vec::new(),
            saving: false,
        }
    }

    pub fn shows(&self, at: At) -> &TextEdit {
        match at {
            At::Own(it) => &self.fields[it as usize],
            At::Vm(vm, it) => self.vms[vm].shows(it),
            At::Template(at, it) => &self.templates[at].fields[it as usize],
        }
    }

    fn own(&self) -> Vec<String> {
        self.fields.iter().map(|it| it.text.trim().to_owned()).collect()
    }

    /// Notes what came of trying the machine as it is now.
    pub fn found(&mut self, tested: Option<Tested>) {
        (self.tested, self.tried) = (tested, self.own());
    }

    /// What came of it, unless it is about something else since a field changed.
    pub fn result(&self) -> Option<&Tested> {
        self.tested.as_ref().filter(|it| matches!(it, Tested::Running) || self.tried == self.own())
    }

    /// The answer to what was tried, or to what was `saved`. Nothing else waits for one.
    pub fn answered(&mut self, saved: bool, tested: Tested) {
        let waits = if saved {
            std::mem::take(&mut self.saving)
        } else {
            matches!(self.tested, Some(Tested::Running))
        };
        if waits {
            self.tested = Some(tested);
        }
    }

    pub fn field(&mut self, at: At) -> Option<&mut TextEdit> {
        match at {
            At::Own(it) => Some(&mut self.fields[it as usize]),
            At::Vm(vm, it) => Some(self.vms.get_mut(vm)?.field(it)),
            At::Template(at, it) => Some(&mut self.templates.get_mut(at)?.fields[it as usize]),
        }
    }

    /// What is known of the password for this field.
    pub fn word(&mut self, at: At) -> Option<&mut Word> {
        match at {
            At::Own(Field::RdpPassword) => Some(&mut self.rdp),
            At::Own(_) => Some(&mut self.vnc),
            At::Vm(vm, VmField::RdpPassword) => Some(&mut self.vms.get_mut(vm)?.rdp),
            At::Vm(vm, _) => Some(&mut self.vms.get_mut(vm)?.vnc),
            At::Template(..) => None,
        }
    }

    /// Whether anything can be said about it yet.
    pub fn is_begun(&self) -> bool {
        said(self.shows(At::Own(Field::Target))).is_some()
    }

    /// The machine that the fields describe. `taken` are the ids of all others.
    pub fn machine(&self, taken: &[String]) -> Result<Machine, Wrong> {
        let own = |it| self.shows(At::Own(it));
        let of = |it| said(own(it));
        let target = of(Field::Target).unwrap_or_default();
        let name = of(Field::Name).unwrap_or_else(|| target.clone());
        let mut vms: Vec<MachineVm> = Vec::new();
        for vm in &self.vms {
            // One without an id must not get that of another, before or behind it.
            let others = self.vms.iter().filter(|it| !it.id.is_empty()).map(|it| it.id.clone());
            let taken: Vec<_> = vms.iter().map(|it| it.id.clone()).chain(others).collect();
            vms.push(vm.vm(&taken)?);
        }
        let mut templates: Vec<Template> = Vec::new();
        for it in &self.templates {
            let others = self.templates.iter().filter(|it| !it.id.is_empty()).map(|it| it.id.clone());
            let taken: Vec<_> = templates.iter().map(|it| it.id.clone()).chain(others).collect();
            templates.push(it.template(&taken)?);
        }
        let most = of(Field::MostCopies).map(|it| it.parse().map_err(|_| Wrong::Size)).transpose()?;
        let agents =
            AgentAccess { most_copies: most, most_memory: memory(own(Field::MostMemory))?, ..self.agents };
        let screen = ScreenWay {
            host: of(Field::ScreenHost),
            port: port(own(Field::ScreenPort))?,
            password: self.vnc.password(own(Field::ScreenPassword)),
        };
        let rdp = self.rdp.sign_in(own(Field::RdpUser), own(Field::RdpPort), own(Field::RdpPassword))?;
        let wake_port = port(own(Field::WakePort))?;
        let machine = Machine {
            id: if self.id.is_empty() { free_id(&name, taken, "machine") } else { self.id.clone() },
            name,
            ssh: SshWay { target, port: port(own(Field::Port))?, key: of(Field::Key), jump: of(Field::Jump) },
            wake: of(Field::Mac).map(|mac| WakeWay { mac, broadcast: of(Field::Broadcast), port: wake_port }),
            libvirt: of(Field::Libvirt),
            screen: (screen != ScreenWay::default()).then_some(screen),
            rdp,
            vms,
            templates,
            keeps: memory(own(Field::Keeps))?,
            agents,
        };
        machine.wrong().map_or(Ok(machine), Err)
    }

    /// The virtual machines that were found and are not in the draft yet.
    pub fn more_vms(&self) -> Vec<&str> {
        let Some(Tested::Seen(seen)) = self.result() else { return Vec::new() };
        let same = |it: &TextEdit, domain: &str| it.text.trim() == domain;
        let listed = |domain: &str| {
            self.vms.iter().any(|it| same(it.shows(VmField::Domain), domain))
                || self.templates.iter().any(|it| same(&it.fields[TemplateField::Domain as usize], domain))
        };
        seen.vms.iter().map(|it| it.domain.as_str()).filter(|it| !listed(it)).collect()
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::SecretReference;

    use super::*;

    fn typed(fields: &[(At, &str)]) -> Draft {
        let mut draft = Draft::new(None);
        for (at, said) in fields {
            *draft.field(*at).unwrap() = TextEdit::new(*said);
        }
        draft
    }

    #[test]
    fn a_machine_gets_a_readable_id_that_is_free() {
        let taken = ["home-server".to_owned(), "home-server-2".into()];
        assert_eq!(free_id("Home  Server!", &taken, "machine"), "home-server-3");
        assert_eq!(free_id("Größe", &[], "machine"), "groesse");
        assert_eq!(free_id("サーバー", &[], "machine"), "machine");
    }

    #[test]
    fn a_late_answer_to_a_test_is_not_that_of_saving() {
        let mut draft = typed(&[(At::Own(Field::Target), "anna@server")]);
        draft.found(Some(Tested::Running));
        // It is saved while the test still runs.
        draft.found(None);
        draft.saving = true;
        draft.answered(false, Tested::Seen(Box::default()));
        assert!(draft.saving && draft.result().is_none());
        draft.answered(true, Tested::Failed(crucible_proto::Reason::BadMachine.into()));
        assert!(!draft.saving && draft.result().is_some());
    }

    #[test]
    fn a_draft_says_what_is_wrong_until_it_makes_a_machine() {
        assert_eq!(Draft::new(None).machine(&[]).unwrap_err(), Wrong::Name);
        let target = At::Own(Field::Target);
        let draft = typed(&[(target, " anna@server "), (At::Own(Field::Port), "ssh")]);
        assert_eq!(draft.machine(&[]).unwrap_err(), Wrong::Port);
        let draft = typed(&[(target, " anna@server "), (At::Own(Field::Broadcast), "10.0.0.255")]);
        let machine = draft.machine(&[]).unwrap();
        // Without a name it is called by its address, and without a card it cannot be woken.
        assert_eq!((machine.name.as_str(), machine.id.as_str()), ("anna@server", "anna-server"));
        assert_eq!((machine.wake, machine.screen), (None, None));
    }

    #[test]
    fn a_machine_that_was_only_looked_at_stays_the_same() {
        let screen = ScreenWay { host: None, port: Some(5901), password: Password::Kept };
        let rdp = |user: Option<&str>, port| {
            Some(SignIn { user: user.map(str::to_owned), port, password: Password::Kept })
        };
        let machine = Machine {
            id: "atlas".into(),
            name: "Atlas".into(),
            ssh: SshWay { target: "anna@atlas".into(), port: Some(2222), ..SshWay::default() },
            wake: Some(WakeWay { mac: "00:00:5E:00:53:01".into(), ..WakeWay::default() }),
            screen: Some(screen.clone()),
            rdp: rdp(None, Some(3390)),
            vms: vec![MachineVm {
                id: "win".into(),
                name: "Windows".into(),
                domain: "win11".into(),
                guest: Some(Guest { windows: true, user: Some("anna".into()), ..Guest::default() }),
                screen: Some(VmScreen { inside: true, way: screen }),
                rdp: rdp(Some("DESK\\eve"), None),
                copy: Some(CopyOf {
                    template: "bob".into(),
                    made: 5,
                    memory: 1536,
                    cpus: 3,
                    ..Default::default()
                }),
            }],
            templates: vec![Template {
                id: "bob".into(),
                name: "Bob".into(),
                domain: "bob".into(),
                guest: Guest { windows: true, port: Some(23), ..Guest::default() },
                names: vec!["rob".into(), "robin".into()],
                memory: 6144,
                cpus: 6,
                least: Some(2048),
                renews: false,
                renewed: None,
            }],
            keeps: Some(4096),
            agents: crucible_proto::machine::AgentAccess {
                see: true,
                most_copies: Some(2),
                most_memory: Some(8192),
                ..Default::default()
            },
            ..Machine::default()
        };
        let mut draft = Draft::of(None, &machine);
        assert!(draft.options);
        assert_eq!(draft.machine(&["atlas".into()]), Ok(machine.clone()));
        // Without a password nobody signs in, and without anything there is nothing to say about it.
        let mut without = Draft::of(None, &machine);
        without.word(At::Vm(0, VmField::RdpPassword)).unwrap().kept = false;
        assert_eq!(without.machine(&[]).unwrap_err(), Wrong::RdpPassword);
        *without.field(At::Vm(0, VmField::RdpUser)).unwrap() = TextEdit::default();
        assert_eq!(without.machine(&[]).unwrap().vms[0].rdp, None);
        // Another password takes the place of the old one, and taking it away leaves none.
        *draft.field(At::Own(Field::ScreenPassword)).unwrap() = TextEdit::new("new");
        let password = |draft: &Draft| draft.machine(&[]).unwrap().screen.unwrap().password;
        assert_eq!(password(&draft), Password::Is("new".into()));
        draft.vnc.kept = false;
        *draft.field(At::Own(Field::ScreenPassword)).unwrap() = TextEdit::default();
        assert_eq!(password(&draft), Password::None);
        // One that lies in a password manager needs its whole place.
        let of = |path: &str| SecretReference { store: "work".into(), path: path.into() };
        draft.word(At::Own(Field::ScreenPassword)).unwrap().from = Source::of(Some(&of("op://a/b/vnc")));
        assert_eq!(password(&draft), Password::From(of("op://a/b/vnc")));
        assert_eq!(
            Draft::of(None, &draft.machine(&[]).unwrap()).vnc.from.reference(),
            Some(of("op://a/b/vnc"))
        );
        draft.vnc.from = Source::of(Some(&of("")));
        assert_eq!(draft.machine(&[]).unwrap_err(), Wrong::Password);
    }

    #[test]
    fn virtual_machines_that_were_found_can_be_added_once() {
        let mut draft = typed(&[(At::Own(Field::Target), "atlas")]);
        let vm =
            |domain: &str| crucible_proto::machine::VmSeen { domain: domain.into(), ..Default::default() };
        let seen = MachineSeen { vms: vec![vm("win11"), vm("builder")], ..MachineSeen::default() };
        draft.found(Some(Tested::Seen(Box::new(seen))));
        assert_eq!(draft.more_vms(), ["win11", "builder"]);
        draft.vms.push(VmDraft::found("win11"));
        assert_eq!(draft.more_vms(), ["builder"]);
        draft.vms.push(VmDraft::found("win11"));
        let ids: Vec<_> = draft.machine(&[]).unwrap().vms.into_iter().map(|it| it.id).collect();
        assert_eq!(ids, ["win11", "win11-2"]);
        // Of another server nothing is known.
        *draft.field(At::Own(Field::Target)).unwrap() = TextEdit::new("other");
        assert!(draft.result().is_none());
    }
}
