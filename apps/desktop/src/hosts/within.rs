//! A machine that is looked after here, or one of its virtual machines, as an environment that threads run in. Its
//! address is `@machine/vm`, and the daemon knows the way there.

use crucible_client::ssh::Host;
use crucible_kit::Texts;
use crucible_proto::machine::MachineVm;
use rune::Tx;
use rune_kit::MenuItem;

use super::overview::This;
use crate::app::App;
use crate::environments::balance::Liking;
use crate::settings::Page;

impl App {
    /// The ids of the machine and the virtual machine that an environment is, if it is one.
    fn within(&self, address: &str) -> Option<(String, Option<String>)> {
        let host = Host::parse(address)?;
        host.place().map(|(machine, vm)| (machine.to_owned(), vm.map(str::to_owned)))
    }

    /// What the user calls the machine that an environment is.
    pub(crate) fn name_within(&self, address: &str) -> Option<String> {
        let (id, vm) = self.within(address)?;
        let machine = self.host(&None, &id).map(|it| &it.machine);
        Some(match &vm {
            Some(vm) => machine
                .and_then(|it| it.vms.iter().find(|it| it.id == *vm))
                .map_or_else(|| vm.clone(), |it| it.name.clone()),
            None => machine.map_or(id, |it| it.name.clone()),
        })
    }

    /// Shows the environment that a virtual machine is, or makes it one.
    pub fn join_within(&mut self, machine: &str, vm: Option<&str>, tx: &mut Tx) {
        let address = Host::machine(machine, vm).to_string();
        if self.others.get(&address).is_some() {
            self.page = Some(Page::Environments);
            return self.reconnect(&address);
        }
        self.join_written(address, tx);
        self.look_at_machine();
    }

    /// A virtual machine was made for something. No thread goes there unless the user says so.
    pub(crate) fn first_within(&mut self, host: &Host) {
        let home = Some(host.to_string().into());
        if host.place().is_some() && self.own_of(&home).is_none() {
            self.choose_share(&home, Liking::Never);
        }
    }

    /// An environment goes with its machine. Another one may get the same name later.
    pub(super) fn leave_gone(&mut self) {
        let gone = |address: &str| {
            let Some((id, vm)) = self.within(address) else { return false };
            let machine = self.host(&None, &id).map(|it| &it.machine);
            machine.is_none_or(|it| vm.is_some_and(|vm| it.vms.iter().all(|it| it.id != vm)))
        };
        let gone: Vec<_> =
            self.others.all.iter().filter(|it| gone(&it.address)).map(|it| it.address.clone()).collect();
        for address in gone {
            self.leave_environment(&address);
        }
    }
}

/// Only what this computer looks after can be reached from its window. A copy without its own keys is not ready.
pub(super) fn item(this: &This, vm: &MachineVm, running: bool, texts: &Texts) -> Option<MenuItem> {
    vm.guest.as_ref().filter(|_| this.home.is_none())?;
    let ready = vm.copy.as_ref().is_none_or(|it| it.ready);
    let address = Host::machine(this.id(), Some(&vm.id)).to_string();
    let there = this.app.others.get(&address).is_some();
    let (machine, id) = (this.id().to_owned(), vm.id.clone());
    let words = if there { texts.vm_joined } else { texts.vm_join };
    let item = MenuItem::new(words).key("environment").disabled(!there && !(running && ready));
    Some(item.on_select_tx(move |app: &mut App, tx| app.join_within(&machine, Some(&id), tx)))
}
