//! Machines that a daemon looks after: one that sleeps, as in the pictures of the app this is modelled on, and one that
//! runs and tells everything there is to know.

use crucible_proto::machine::*;
use rune::TextEdit;

use super::{NOW, Scene};
use crate::app::App;
use crate::hosts::{Asked, At, Draft, Field, Inside, ScreenAt, Tested, VmDraft, VmField};
use crate::settings::Page;

const GB: u64 = 1024 * 1024 * 1024;

pub const SCENES: &[Scene] = &[
    ("hosts", |app| show(app, vec![asleep(), awake()])),
    ("hosts-asleep", |app| show(app, vec![asleep()])),
    ("hosts-none", |app| show(app, Vec::new())),
    ("hosts-menu", |app| {
        show(app, vec![asleep()]);
        app.hosts.open_menu(None, "home-server");
    }),
    ("hosts-ends", |app| {
        show(app, vec![asleep(), awake()]);
        app.hosts.asking = Some((None, "atlas".into(), MachineAct::ShutDown));
    }),
    ("hosts-new", |app| {
        show(app, Vec::new());
        app.hosts.editing = Some(Draft::new(None));
    }),
    ("hosts-filled", |app| {
        show(app, Vec::new());
        app.hosts.editing = Some(filled());
    }),
    ("hosts-tested", |app| {
        show(app, vec![asleep(), awake()]);
        let now = awake();
        let mut draft = Draft::of(None, &now.machine);
        draft.vms.pop();
        draft.found(now.seen.map(|it| Tested::Seen(Box::new(it))));
        app.hosts.editing = Some(draft);
    }),
];

fn show(app: &mut App, machines: Vec<MachineNow>) {
    super::brought(app);
    app.page = Some(Page::Machines);
    app.hosts_said(None, Asked::Look, Ok(crucible_proto::Reply::Machines { machines }));
}

fn filled() -> Draft {
    let mut draft = Draft::new(None);
    draft.options = true;
    let mut vm = VmDraft::default();
    (vm.inside, vm.screen) = (Inside::Windows, ScreenAt::Guest);
    draft.vms.push(vm);
    (draft.agents.see, draft.agents.run) = (true, true);
    for (at, said) in [
        (At::Own(Field::Name), "Home server"),
        (At::Own(Field::Target), "anna@127.0.0.1"),
        (At::Own(Field::Port), "1"),
        (At::Own(Field::Mac), "00:00:5E:00:53:01"),
        (At::Vm(0, VmField::Name), "Windows 11"),
        (At::Vm(0, VmField::Domain), "win11"),
    ] {
        if let Some(field) = draft.field(at) {
            *field = TextEdit::new(said);
        }
    }
    draft
}

fn vm(id: &str, name: &str) -> MachineVm {
    MachineVm { id: id.into(), name: name.into(), domain: id.into(), ..MachineVm::default() }
}

fn asleep() -> MachineNow {
    let machine = Machine {
        id: "home-server".into(),
        name: "Home server".into(),
        ssh: SshWay { target: "anna@127.0.0.1".into(), port: Some(1), ..SshWay::default() },
        wake: Some(WakeWay { mac: "00:00:5E:00:53:01".into(), ..WakeWay::default() }),
        vms: vec![vm("win11", "Windows 11")],
        ..Machine::default()
    };
    let seen = MachineSeen { at: NOW, answers: Answers::No, ..MachineSeen::default() };
    MachineNow { machine, seen: Some(seen), ..MachineNow::default() }
}

fn awake() -> MachineNow {
    let machine = Machine {
        id: "atlas".into(),
        name: "Atlas".into(),
        ssh: SshWay { target: "anna@atlas".into(), ..SshWay::default() },
        vms: vec![vm("win11", "Windows 11"), vm("builder", "Builder")],
        ..Machine::default()
    };
    let card = CardUsed {
        name: "RTX 4090".into(),
        busy: Some(37.0),
        memory: Some(24 * GB),
        memory_used: Some(9 * GB),
        warm: Some(61.0),
    };
    let used = Used {
        cpus: Some(24),
        cpu: Some(12.0),
        memory: Some(64 * GB),
        memory_free: Some(7 * GB),
        disk: Some(2000 * GB),
        disk_free: Some(640 * GB),
        cards: vec![card],
    };
    let guest = Used {
        cpus: Some(8),
        cpu: Some(4.0),
        memory: Some(16 * GB),
        memory_free: Some(9 * GB),
        ..Used::default()
    };
    let host = HostSeen {
        name: "atlas".into(),
        system: "Ubuntu 24.04.1 LTS".into(),
        up: 3 * 24 * 3600 + 5 * 3600,
        screen: Some(5900),
        used,
    };
    let seen = |id: &str, runs, address: Option<&str>, used| VmSeen {
        id: Some(id.into()),
        domain: id.into(),
        runs,
        address: address.map(str::to_owned),
        screen: FoundScreen::Libvirt,
        used,
        let_in: None,
    };
    let seen = MachineSeen {
        at: NOW,
        answers: Answers::Yes,
        host: Some(host),
        vms: vec![
            seen("win11", VmRuns::Running, Some("192.168.122.40"), guest),
            seen("builder", VmRuns::Off, None, Used::default()),
        ],
        ..MachineSeen::default()
    };
    MachineNow { machine, seen: Some(seen), ..MachineNow::default() }
}
