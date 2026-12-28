//! The desktop of a machine or of one of its virtual machines over RDP. The window signs in, since only it can draw what
//! comes. Mostly nobody has to know a password for that: a copy with Windows is given one, and a machine with Hyprland has it
//! in the settings of its server. For all others the user enters one.

use std::time::Duration;

use crucible_proto::machine::{Desktop, Password, RDP_PORT, SignIn, WayIn};
use crucible_proto::{Failure, Reason};
use tokio::process::Child;

use super::{LOOK_SIZE, Machines, SCREEN, Screen, no_ssh, seen, ssh, tell, unreachable, ways};

/// How long a copy may take to let somebody in for the first time.
const SETTING_UP: Duration = Duration::from_secs(60);
const ASKING: Duration = Duration::from_secs(15);

const FIND: &str = include_str!("desktop.sh");
const LET_IN: &str = include_str!("desktop.ps1");

impl Screen {
    /// The end of SSH that the desktop belongs to, and where that finds it. It only has to listen for itself, unless
    /// nobody gets into its virtual machine.
    fn end(&self) -> Result<(ways::Way, String), Failure> {
        let (here, machine) = (|| "127.0.0.1".to_owned(), ways::machine(&self.machine, 10));
        let Some(vm) = &self.vm else { return Ok((machine, here())) };
        let address = self.seen.as_ref().and_then(|it| it.address.as_deref());
        if vm.guest.is_none() && vm.rdp.is_some() {
            return Ok((machine, address.ok_or(Reason::NoMachineScreen)?.to_owned()));
        }
        let way = ways::guest(&self.machine, vm, address, 10).ok_or(Reason::NoMachineScreen)?;
        Ok((way, here()))
    }

    /// What the user entered for it. The daemon let them into a copy itself.
    fn sign_in(&self) -> Option<(&SignIn, Option<&str>)> {
        let Some(vm) = &self.vm else { return Some((self.machine.rdp.as_ref()?, self.machine.ssh.user())) };
        let user = vm.guest.as_ref().and_then(|it| it.user.as_deref());
        Some((vm.rdp.as_ref().filter(|_| vm.copy.is_none())?, user))
    }
}

impl Machines {
    /// How to sign in there. Lets the user of a copy in first, if that never happened.
    pub async fn open_desktop(&self, id: &str, vm: Option<&str>) -> Result<Desktop, Failure> {
        let screen = self.spot(id, vm)?;
        let (way, _) = screen.end()?;
        if let Some((entered, user)) = screen.sign_in() {
            let user = entered.user.as_deref().or(user).ok_or(Reason::NoMachineScreen)?.to_owned();
            let password = self.password(entered.password.clone()).await?.ok_or(Reason::NoMachineScreen)?;
            return Ok(Desktop { user, password, port: entered.port.unwrap_or(RDP_PORT) });
        }
        let windows = screen.vm.as_ref().is_some_and(|it| it.guest.as_ref().is_some_and(|it| it.windows));
        if !windows {
            let said = ask(&way, "sh -s", FIND, ASKING).await?;
            return read(&said).ok_or_else(|| Reason::NoMachineScreen.into());
        }
        let (Some(vm), Some(copy)) = (&screen.vm, screen.vm.as_ref().and_then(|it| it.copy.as_ref())) else {
            // The password of somebody's own Windows is theirs to enter.
            return Err(Reason::NoMachineScreen.into());
        };
        if !copy.ready {
            return Err(Reason::NoMachineScreen.into());
        }
        let user = vm.guest.as_ref().and_then(|it| it.user.clone()).ok_or(Reason::NoMachineScreen)?;
        if let Password::Is(password) = &copy.password {
            return Ok(Desktop { user, password: password.clone(), port: RDP_PORT });
        }
        // It says which one counts, for this may have been cut off once.
        let new = format!("{}-aA1\n", crate::signing::random());
        let said = ask(&way, &ways::powershell(LET_IN), &new, SETTING_UP).await?;
        let desktop = read(&said).ok_or(Reason::NoMachineScreen)?;
        self.keep_password(id, &vm.id, Password::Is(desktop.password.clone()))?;
        Ok(desktop)
    }

    fn keep_password(&self, id: &str, vm: &str, password: Password) -> Result<(), Failure> {
        let mut inner = self.lock();
        let mut all = inner.all.clone();
        let machine = all.iter_mut().find(|it| it.id == id).ok_or(Reason::NoMachine)?;
        let vm = machine.vms.iter_mut().find(|it| it.id == vm).ok_or(Reason::NoMachine)?;
        vm.copy.as_mut().ok_or(Reason::NoMachine)?.password = password;
        self.write(&all)?;
        inner.all = all;
        Ok(())
    }

    /// How a window on this computer gets in by itself. A copy that is still being set up has the key of its template, so
    /// nobody goes there yet.
    pub async fn way_in(&self, id: &str, vm: Option<&str>) -> Result<WayIn, Failure> {
        let Screen { machine, vm, .. } = self.spot(id, vm)?;
        let way = match &vm {
            None => ways::machine(&machine, 10),
            Some(vm) => {
                let guest = vm.guest.as_ref().filter(|_| vm.copy.as_ref().is_none_or(|it| it.ready));
                // It may have another address since the last start.
                let found = match guest.ok_or(Reason::NoAnswer)?.address {
                    Some(_) => None,
                    None => seen::address(&tell(&machine, &ways::address_of(&machine, vm), SCREEN).await?),
                };
                ways::guest(&machine, vm, found.as_deref(), 10).ok_or(Reason::NoAnswer)?
            }
        };
        Ok(WayIn { options: way.options, target: way.target })
    }

    /// A connection to the RDP server there, with nothing said yet.
    pub fn desktop(&self, id: &str, vm: Option<&str>, port: u16) -> Result<Child, Failure> {
        let (way, host) = self.spot(id, vm)?.end()?;
        ssh::through(&way, &host, port).map_err(|it| no_ssh(&it))
    }
}

async fn ask(way: &ways::Way, line: &str, input: &str, patience: Duration) -> Result<String, Failure> {
    let said = ssh::run(way, line, Some(input.as_bytes()), patience, LOOK_SIZE).await;
    let said = said.map_err(|it| no_ssh(&it))?;
    match said.code {
        Some(0) => Ok(said.text()),
        Some(_) => Err(unreachable(&said.complaint())),
        None => Err(Reason::NoAnswer.into()),
    }
}

fn read(said: &str) -> Option<Desktop> {
    let of = |what: &str| said.lines().find_map(|it| it.strip_prefix(what)?.strip_prefix('|'));
    Some(Desktop { user: of("user")?.into(), password: of("word")?.into(), port: of("port")?.parse().ok()? })
}

#[cfg(test)]
mod tests {
    use crucible_proto::machine::{CopyOf, Guest, Machine, MachineVm};

    use super::*;

    #[test]
    fn a_server_says_how_to_sign_in() {
        let desktop = read("port|3390\nuser|anna\nword|a|b c\n").unwrap();
        assert_eq!((desktop.port, desktop.user.as_str(), desktop.password.as_str()), (3390, "anna", "a|b c"));
        assert_eq!((read(""), read("port|x\nuser|a\nword|b")), (None, None));
    }

    #[tokio::test]
    async fn a_password_is_only_made_for_a_copy() {
        let folder = tempfile::tempdir().unwrap();
        let all = super::super::tests::machines(folder.path());
        let guest =
            Guest { windows: true, user: Some("bob".into()), address: Some("vm".into()), ..Guest::default() };
        let vm = |id: &str, copy| MachineVm {
            id: id.into(),
            name: id.into(),
            domain: id.into(),
            guest: Some(guest.clone()),
            copy,
            ..MachineVm::default()
        };
        let copy =
            |ready, password| Some(CopyOf { template: "t".into(), ready, password, ..CopyOf::default() });
        let machine = Machine {
            id: "atlas".into(),
            name: "Atlas".into(),
            ssh: crucible_proto::machine::SshWay { target: "atlas".into(), ..Default::default() },
            vms: vec![
                vm("own", None),
                vm("new", copy(false, Password::None)),
                vm("known", copy(true, Password::Is("word".into()))),
            ],
            ..Machine::default()
        };
        all.lock().all = vec![machine];
        for id in ["own", "new"] {
            let refused = all.open_desktop("atlas", Some(id)).await.unwrap_err();
            assert_eq!(refused.reason, Some(Reason::NoMachineScreen), "{id}");
        }
        let desktop = all.open_desktop("atlas", Some("known")).await.unwrap();
        assert_eq!(desktop, Desktop { user: "bob".into(), password: "word".into(), port: RDP_PORT });
        // No window gets it with the rest, and one that saves the machine changes nothing.
        let seen = all.get("atlas").unwrap().veiled();
        assert_eq!(seen.vms[2].copy.as_ref().unwrap().password, Password::Kept);
        all.save(seen).unwrap();
        assert_eq!(all.open_desktop("atlas", Some("known")).await.unwrap().password, "word");
    }

    #[tokio::test]
    async fn somebody_signs_in_to_their_own_windows_with_what_they_entered() {
        let folder = tempfile::tempdir().unwrap();
        let all = super::super::tests::machines(folder.path());
        let rdp = |user: Option<&str>, port| {
            let password = Password::Is("theirs".into());
            Some(SignIn { user: user.map(str::to_owned), port, password })
        };
        let guest = Guest { windows: true, user: Some("anna".into()), ..Guest::default() };
        let vm = |id: &str, guest, rdp| MachineVm {
            id: id.into(),
            name: id.into(),
            domain: id.into(),
            guest,
            rdp,
            ..MachineVm::default()
        };
        let inside = Guest { address: Some("win".into()), ..guest.clone() };
        let machine = Machine {
            id: "atlas".into(),
            name: "Atlas".into(),
            ssh: crucible_proto::machine::SshWay { target: "ben@atlas".into(), ..Default::default() },
            rdp: rdp(None, Some(3390)),
            vms: vec![
                vm("inside", Some(inside), rdp(None, None)),
                vm("closed", None, rdp(Some("DESK\\eve"), None)),
            ],
            ..Machine::default()
        };
        all.save(machine.clone()).unwrap();
        let said = |user: &str, port| Desktop { user: user.into(), password: "theirs".into(), port };
        assert_eq!(all.open_desktop("atlas", None).await.unwrap(), said("ben", 3390));
        assert_eq!(all.open_desktop("atlas", Some("inside")).await.unwrap(), said("anna", RDP_PORT));
        // Nobody gets into this one, so it is reached from its machine, once that knows where it is.
        let lost = all.open_desktop("atlas", Some("closed")).await.unwrap_err();
        assert_eq!(lost.reason, Some(Reason::NoMachineScreen));
        let seen = crucible_proto::machine::VmSeen { address: Some("10.0.0.8".into()), ..Default::default() };
        let mut screen = all.spot("atlas", Some("closed")).unwrap();
        screen.seen = Some(seen);
        let (way, host) = screen.end().unwrap();
        assert_eq!((way.target.as_str(), host.as_str()), ("ben@atlas", "10.0.0.8"));
        assert_eq!(screen.sign_in().unwrap().0.user.as_deref(), Some("DESK\\eve"));
        // It stays with the daemon, also when a window saves what it got.
        let seen = all.get("atlas").unwrap().veiled();
        let kept = |it: &Option<SignIn>| it.as_ref().unwrap().password.clone();
        assert_eq!((kept(&seen.rdp), kept(&seen.vms[1].rdp)), (Password::Kept, Password::Kept));
        all.save(seen).unwrap();
        assert_eq!(all.get("atlas").unwrap(), machine);
        for (user, password) in [(None, Password::Is("a".into())), (Some("eve"), Password::None)] {
            let rdp = SignIn { user: user.map(str::to_owned), password, ..SignIn::default() };
            let wrong = Machine { vms: vec![vm("closed", None, Some(rdp))], ..machine.clone() };
            assert_eq!(all.save(wrong).unwrap_err().reason, Some(Reason::BadMachine));
        }
    }
}
