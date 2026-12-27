//! A thread may leave a virtual machine that was made from a template. Nobody may need that any more, so it can be
//! deleted once the thread has arrived. What else is in it is looked for first, and then the user is asked.

use crucible_client::ssh::Host;
use crucible_kit::Look;
use crucible_proto::ThreadId;
use crucible_proto::machine::{MachineAct, Moved};
use crucible_theme::{font, size};
use rune::{El, col, row, text};
use rune_kit::{ControlSize, Switch};

use super::{Handing, Home};
use crate::app::App;
use crate::others::Thing;

/// How long after it was made a thread may arrive that it was made for, in milliseconds.
const MADE_FOR: u64 = 60 * 60 * 1000;

/// The virtual machine that a thread leaves.
pub struct Left {
    pub machine: String,
    pub vm: String,
    pub delete: bool,
    /// The last commit that went along.
    pub head: Option<String>,
}

impl App {
    /// What `thread` leaves at `from`, if that is a copy of this computer's machines. It is to be deleted if it was
    /// evidently made for the thread.
    pub(super) fn left_at(&self, from: &Home, thread: ThreadId) -> Option<Left> {
        let host = Host::parse(from.as_deref()?)?;
        let (machine, vm) = host.place()?;
        let vm = self.host(&None, machine)?.machine.vms.iter().find(|it| Some(it.id.as_str()) == vm)?;
        let copy = vm.copy.as_ref().filter(|it| it.ready)?;
        let others = self.state.threads.keys().filter(|it| **it != thread);
        let alone = !others.into_iter().any(|it| self.home_of(Thing::Thread(*it)) == *from);
        let created = self.state.threads.get(&thread)?.created;
        let delete = alone && created.abs_diff(copy.made) < MADE_FOR;
        Some(Left { machine: machine.to_owned(), vm: vm.id.clone(), delete, head: None })
    }

    /// Deletes what the thread left, if the user wants that.
    pub(super) fn delete_left(&mut self, handing: &Handing) {
        if let Some((machine, act)) = self.given_back(handing) {
            self.act_on_host(None, &machine, act);
        }
    }

    pub(crate) fn given_back(&self, handing: &Handing) -> Option<(String, MachineAct)> {
        let left = handing.left.as_ref().filter(|it| it.delete)?;
        let folder = self.state.threads.get(&handing.thread).map(|it| it.workdir.clone());
        let moved = folder.zip(left.head.clone()).map(|(folder, head)| Moved { folder, head });
        Some((left.machine.clone(), MachineAct::Delete { vm: left.vm.clone(), unsaved: false, moved }))
    }
}

fn turn(app: &mut App) {
    if let Some(left) = app.handing.as_mut().and_then(|it| it.left.as_mut()) {
        left.delete = !left.delete;
    }
}

/// The switch for that.
pub(super) fn choice(app: &App, handing: &Handing, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let left = handing.left.as_ref().filter(|_| handing.fetch.is_none())?;
    let vm = app.host(&None, &left.machine)?.machine.vms.iter().find(|it| it.id == left.vm)?;
    let said = texts.hand_over_delete.replacen("{}", &vm.name, 1);
    let switch = Switch::new(left.delete)
        .key("switch")
        .label(&said)
        .hide_label()
        .control_size(ControlSize::Regular)
        .on_toggle(turn)
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .my(-3.0);
    let name = text(said).key("name").font(font::UI).color(t.foreground).wrap();
    let why =
        text(texts.hand_over_delete_why).key("why").w_full().font(font::SMALL).color(t.muted_foreground);
    let words = col().key("words").w(0.0).grow(1.0).child(name).child(why.wrap());
    Some(row().key("left").w_full().items_start().gap(16.0).child(words).child(switch))
}
