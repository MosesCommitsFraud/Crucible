//! Machines that a daemon looks after: one that sleeps, as in the pictures of the app this is modelled on, and one that
//! runs and tells everything there is to know.

use crucible_client::{Route, Update};
use crucible_proto::machine::*;
use crucible_proto::{
    Came, Failure, Gone, HandoverId, Onward, Overview, ProjectId, Reason, SecretReference, Terms, ThreadId,
    TurnState, WorkOn,
};
use rune::TextEdit;
use std::sync::Arc;

use super::{NOW, Scene};
use crate::app::App;
use crate::handing::fetch::{Fetching, Place, Stage};
use crate::hosts::{Asked, At, Draft, Field, Inside, Making, ScreenAt, Tested, VmDraft, VmField};
use crate::link::News;
use crate::others::Reach;
use crate::screen::{Screen, Shown};
use crate::secrets::Source;
use crate::settings::Page;
use crate::sidebar::Submenu;

const GB: u64 = 1024 * 1024 * 1024;

pub const SCENES: &[Scene] = &[
    ("hosts", |app| show(app, vec![asleep(), awake()])),
    ("hosts-asleep", |app| show(app, vec![asleep()])),
    ("hosts-none", |app| show(app, Vec::new())),
    ("hosts-menu", |app| {
        show(app, vec![asleep()]);
        app.hosts.open_menu(None, "home-server");
    }),
    ("hosts-desktop", |app| {
        show(app, vec![asleep(), awake()]);
        let shown =
            Shown::Host { machine: "atlas".into(), vm: Some("win11".into()), name: "Windows 11".into() };
        app.screen = Some(Screen::still_remote(None, shown, super::still_desktop(1216, 600)));
    }),
    ("hosts-desktop-files", |app| {
        show(app, vec![asleep(), awake()]);
        let shown =
            Shown::Host { machine: "atlas".into(), vm: Some("win11".into()), name: "Windows 11".into() };
        let screen = Screen::still_remote(None, shown, super::still_desktop(1216, 600));
        app.screen = Some(screen.with_files(3, 1_240_000_000));
    }),
    ("hosts-ends", |app| {
        show(app, vec![asleep(), awake()]);
        app.hosts.asking = Some((None, "atlas".into(), MachineAct::ShutDown));
    }),
    ("hosts-copies", |app| show(app, vec![with_copies()])),
    ("hosts-copy-new", |app| {
        let atlas = with_copies();
        app.hosts.making = Making::new(None, &atlas.machine, "bob");
        show(app, vec![atlas]);
    }),
    ("hosts-copy-left", |app| {
        show(app, vec![with_copies()]);
        let message =
            "there is work in it that was not pushed:\nC:\\Users\\bob\\crucible\nC:\\Users\\bob\\notes";
        let failure = Failure { message: message.into(), ..Reason::WorkLeft.into() };
        app.hosts_said(None, Asked::Act("atlas/rob".into()), Err(failure));
    }),
    ("hosts-memory", |app| {
        let mut atlas = with_copies();
        for (vm, reserved) in atlas.machine.vms.iter_mut().zip([false, false, true]) {
            if let Some(copy) = &mut vm.copy {
                (copy.memory, copy.reserved, copy.now) =
                    (24 * 1024, reserved, (!reserved).then_some(16 * 1024));
            }
        }
        let machine = atlas.machine.clone();
        show(app, vec![atlas]);
        let copy = machine.vms[0].copy.clone().expect("a copy");
        app.hosts.making = Some(Making::resize(None, &machine, "rob", &copy, true));
    }),
    ("hosts-share", |app| {
        show(app, vec![with_copies()]);
        let act = MachineAct::Vm { vm: "bobby".into(), act: VmPower::Start };
        app.hosts.pressed(None, "atlas/bobby", act);
        let failure = Failure::from(Reason::NeedsMemory);
        let message = format!("{}\nrob|16384|8448", failure.message);
        app.hosts_said(None, Asked::Act("atlas/bobby".into()), Err(Failure { message, ..failure }));
    }),
    ("hosts-updating", |app| {
        let mut atlas = with_copies();
        atlas.renewing.insert("bob".into(), RenewStep::System);
        let mut home = asleep();
        home.machine.templates = atlas.machine.templates.clone();
        home.machine.templates[0].renewed =
            Some(Renewed { at: NOW - 9 * 24 * 60 * 60 * 1000, ..Renewed::default() });
        let mut other = home.machine.templates[0].clone();
        (other.id, other.name) = ("eve".into(), "Eve".into());
        let why = Some("rustc.exe: it does not start".into());
        other.renewed = Some(Renewed { at: NOW - 2 * 60 * 60 * 1000, why, ..Renewed::default() });
        home.machine.templates.push(other);
        show(app, vec![atlas, home]);
    }),
    ("hosts-templates", |app| {
        let atlas = with_copies();
        app.hosts.editing = Some(Draft::of(None, &atlas.machine));
        show(app, vec![atlas]);
    }),
    ("hosts-aside", |app| {
        show(app, vec![asleep(), awake()]);
        app.page = None;
        app.hosts.shown = true;
    }),
    ("hosts-changing", |app| {
        let (mut home, mut atlas) = (asleep(), awake());
        home.doing = Some(Doing::Starting);
        atlas.vms_doing.insert("win11".into(), Doing::Stopping);
        show(app, vec![home, atlas]);
        app.page = None;
    }),
    ("continue-on", |app| {
        super::harbor::thread_menu(app, Some(Submenu::Goals));
        app.hosts.known.insert(None, vec![with_copies(), asleep()]);
    }),
    ("continue-on-dialog", |app| {
        let Some(thread) = goes_on(app) else { return };
        app.ask_to_hand_over(thread);
        if let Some(handing) = &mut app.handing {
            handing.fetch = Some(Place::Template("atlas".into(), "bob".into()));
        }
    }),
    ("continue-on-making", |app| {
        let Some(thread) = goes_on(app) else { return };
        let place = Place::Template("atlas".into(), "bob".into());
        let stage = Stage::Making { before: Vec::new() };
        app.fetching.push(Fetching::new(thread, place, stage));
        app.hosts.pressed(None, "atlas/+", MachineAct::Look);
    }),
    ("continue-on-failed", |app| {
        let Some(thread) = goes_on(app) else { return };
        let why = app.settings.texts(app.language.as_deref()).because_machine_full;
        let place = Place::Vm("atlas".into(), "bobby".into());
        app.fetching.push(Fetching::new(thread, place, Stage::Failed(why.into())));
    }),
    ("hand-over-sign-in", |app| {
        let Some(thread) = goes_on(app) else { return };
        let rob: Arc<str> = "@atlas/rob".into();
        app.join_by(&rob, Route::Through(Vec::new()));
        let overview = Update::Snapshot { seq: 1, overview: Overview::default() };
        app.hear(News::Other(rob.clone(), Box::new(overview)));
        let mut accounts = app.accounts.clone();
        accounts.iter_mut().for_each(|it| (it.signed_out, it.signs_in) = (true, true));
        app.hear(News::OtherAccounts(rob.clone(), accounts));
        app.hand_over_to(thread, Some(rob));
    }),
    ("continue-on-asked", |app| {
        let Some(thread) = goes_on(app) else { return };
        let to = Onward {
            machine: "atlas".into(),
            template: Some("bob".into()),
            why: "The installer can only be built and tried on Windows.".into(),
            first: "Build the installer and try it.".into(),
            ..Onward::default()
        };
        app.state.threads.get_mut(&thread).into_iter().for_each(|it| it.onward = Some(to.clone()));
    }),
    ("go-back-asked", |app| _ = wants_back(app)),
    ("go-back-dialog", |app| {
        let Some(thread) = wants_back(app) else { return };
        app.hand_over_to(thread, None);
    }),
    ("work-on", |app| {
        workable(app);
        app.new_thread(app.state.projects.keys().next().copied());
    }),
    ("work-on-thread", |app| {
        workable(app);
        super::conversation(app, TurnState::Running);
        let thread = app.open.expect("a thread is open");
        let on = WorkOn { machine: "atlas".into(), vm: Some("builder".into()) };
        if let Some(it) = app.state.threads.get_mut(&thread) {
            it.work_on = Some(on);
        }
    }),
    ("rules", |app| {
        super::brought(app);
        app.page = Some(Page::Threads);
        let connected = app.others.all.iter_mut().find(|it| it.reach == Reach::Connected);
        let there = Terms { resume: true, ..app.state.terms };
        connected.expect("a computer that is connected").terms = Some(there);
    }),
    ("hosts-new", |app| {
        show(app, Vec::new());
        app.hosts.editing = Some(Draft::new(None));
    }),
    ("hosts-filled", |app| {
        show(app, Vec::new());
        app.hosts.editing = Some(filled());
    }),
    ("hosts-secret", |app| {
        show(app, Vec::new());
        app.secrets.stores = Some(super::providers::two_stores());
        let mut draft = filled();
        let from = SecretReference { store: "work".into(), path: "op://Servers/Home server/vnc".into() };
        draft.vnc.from = Source::of(Some(&from));
        draft.vms[0].vnc.from = Source { store: Some("work".into()), ..Source::default() };
        app.hosts.editing = Some(draft);
    }),
    ("hosts-sign-in", |app| {
        show(app, vec![asleep(), awake()]);
        let mut windows = awake().machine;
        let password = Password::Kept;
        windows.rdp = Some(SignIn { user: Some("anna@example.com".into()), password, ..SignIn::default() });
        windows.vms.truncate(1);
        let mut draft = Draft::of(None, &windows);
        draft.vms[0].signs_in = true;
        app.hosts.editing = Some(draft);
    }),
    ("hosts-without-rdp", |app| {
        show(app, vec![asleep(), awake()]);
        let shown =
            Shown::Host { machine: "atlas".into(), vm: Some("win11".into()), name: "Windows 11".into() };
        let screen = Screen::still(None, shown, super::still_desktop(1216, 600));
        app.screen = Some(screen.without_rdp("CredSSP: STATUS_LOGON_FAILURE"));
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

/// Agents may run commands on one of two machines, and in one of its guests.
fn workable(app: &mut App) {
    let mut atlas = awake();
    atlas.machine.agents.run = true;
    atlas.machine.vms[1].guest = Some(Guest::default());
    show(app, vec![asleep(), atlas]);
    app.page = None;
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

/// A thread at rest, with machines that it could go on at.
fn goes_on(app: &mut App) -> Option<ThreadId> {
    super::machines(app);
    app.hosts.known.insert(None, vec![with_copies(), asleep()]);
    let thread = super::resting(app)?;
    app.open(thread);
    Some(thread)
}

/// A thread that went into a virtual machine, and whose agent is done there.
fn wants_back(app: &mut App) -> Option<ThreadId> {
    let home = goes_on(app)?;
    let mut thread = app.state.threads.get(&home)?.clone();
    let mut project = app.state.projects.get(&thread.project?)?.clone();
    let id = HandoverId::new();
    app.state.threads.get_mut(&home)?.gone = Some(Gone { id, to: Some("@atlas/rob".into()) });
    project.id = ProjectId::new();
    project.root = r"C:\Users\bob\crucible".into();
    (thread.id, thread.project, thread.created) = (ThreadId::new(), Some(project.id), NOW);
    thread.workdir = project.root.clone();
    thread.came = Some(Came { id, from: app.here.clone(), open: true, story: None });
    thread.onward = Some(Onward {
        back: true,
        why: "The installer is built and works on Windows.".into(),
        first: "Write down in the release notes how it is installed.".into(),
        ..Onward::default()
    });
    let there = thread.id;
    let rob: Arc<str> = "@atlas/rob".into();
    app.join_by(&rob, Route::Through(Vec::new()));
    let overview = Overview { projects: vec![project], threads: vec![thread], ..Overview::default() };
    app.hear(News::Other(rob.clone(), Box::new(Update::Snapshot { seq: 1, overview })));
    app.hear(News::OtherAccounts(rob, app.accounts.clone()));
    app.open(there);
    Some(there)
}

fn vm(id: &str, name: &str) -> MachineVm {
    MachineVm { id: id.into(), name: name.into(), domain: id.into(), ..MachineVm::default() }
}

/// A template with three copies: one that runs, one that an agent makes right now, and one that is off.
fn with_copies() -> MachineNow {
    let mut now = awake();
    let guest = Guest { windows: true, user: Some("bob".into()), ..Guest::default() };
    now.machine.templates = vec![Template {
        id: "bob".into(),
        name: "Bob".into(),
        domain: "bob".into(),
        guest: guest.clone(),
        names: ["rob", "robin", "bobby", "robert"].map(str::to_owned).to_vec(),
        memory: 8192,
        cpus: 4,
        least: None,
        renews: true,
        renewed: Some(Renewed {
            at: NOW - 3 * 24 * 60 * 60 * 1000,
            news: vec!["Git 2.55.0 → 2.56.1".into(), "Claude Code 2.1.350 → 2.1.358".into()],
            failed: vec!["CMake: could not load it".into()],
            ..Renewed::default()
        }),
    }];
    (now.machine.agents.see, now.machine.agents.copies) = (true, true);
    let copy = |id: &str, name: &str, by_agent, ready| MachineVm {
        guest: Some(guest.clone()),
        copy: Some(CopyOf {
            template: "bob".into(),
            made: NOW,
            memory: 8192,
            cpus: 4,
            by_agent,
            ready,
            ..CopyOf::default()
        }),
        ..vm(id, name)
    };
    now.machine.vms = vec![
        copy("rob", "Rob", false, true),
        copy("robin", "Robin", true, false),
        copy("bobby", "Bobby", true, true),
    ];
    now.vms_doing.insert("robin".into(), Doing::Creating);
    if let Some(seen) = &mut now.seen {
        for (vm, id) in seen.vms.iter_mut().zip(["rob", "bobby"]) {
            (vm.id, vm.domain, vm.let_in) = (Some(id.into()), id.into(), Some(true));
        }
    }
    now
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
